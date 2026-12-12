//! Where a person must act, chosen by Step type and the phase's wait setting, not by phase name.
//! A card leaving a phase that waits (an agent step with `wait = true`, an approval, a delivery)
//! needs the founder; so does entering an approval step or leaving the Workflow for Done. No
//! Workflow can switch this off: validation refuses `wait = false` on an approval or a delivery,
//! and refuses a delivery that does not come right after an approval.

use crate::placement::{Dest, Stage};
use crate::workflow::{PathKind, PathTo, StepType};
use crate::{BoardState, Card, Engine, MoveOption, Mover, Phase, PlanState, Status};

/// What a move needs a person for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Hold {
    /// Leaving the plan phase: the plan is approved first.
    PlanApproval,
    /// Leaving any other agent phase that waits: a person says the work is good.
    Approval,
    /// Entering an approval step: someone sends the work to review.
    SendToReview,
    /// Leaving the Workflow: work is delivered, for example by merging a pull request.
    Delivery,
}

impl Engine {
    /// The person this move needs, or None when an agent may make it.
    pub(crate) fn hold_between(&self, state: &BoardState, card: &Card, to: &Dest) -> Option<Hold> {
        let from = state.stage_of(card);
        let to_step = state.flow_of(card).and_then(|f| f.phase(to.phase.as_str())).map(|p| p.step);
        if to.phase == card.phase.as_str() {
            return None;
        }
        if to.phase.is_done() && matches!(from, Stage::Review) {
            Some(Hold::Delivery)
        } else if to_step == Some(StepType::Approval) && matches!(from, Stage::Prove | Stage::Build) {
            Some(Hold::SendToReview)
        } else if from == Stage::Plan && state.next_paths(card).iter().any(|(d, _)| d.phase == to.phase) {
            Some(Hold::PlanApproval)
        } else if matches!(from, Stage::Queued | Stage::Build) && state.leaves_waiting(card) && !to.phase.is_inbox() {
            Some(Hold::Approval)
        } else {
            None
        }
    }

    /// Why this move is refused, or None when the board makes it. A delivery's own commands are
    /// run by the move itself and may still refuse it.
    pub(crate) fn move_refusal(&self, state: &BoardState, card: &Card, dest: &Dest, by: Mover) -> Option<String> {
        if card.status == Status::Running {
            return Some(crate::engine::running_refusal(card.id));
        }
        if by == Mover::Agent {
            return self.agent_refusal(state, card, dest);
        }
        let hold = self.hold_between(state, card, dest);
        let has_pr = crate::pr::pull_request_of(state, card.id).is_some();
        // A test Card delivers nothing, so there is nothing to protect.
        if hold == Some(Hold::Delivery) && state.test_cards.contains_key(&card.id) {
            return None;
        }
        // Any approval can be the one a card is delivered from, so the delivery itself is held to
        // the checks, not only the way into the approval written last.
        let delivers = state.flow_of(card).is_some_and(|f| f.phases.iter().any(|p| p.step == StepType::Deliver));
        if hold == Some(Hold::Delivery) && delivers {
            if let Some(reason) = self.not_checked_refusal(state, card) {
                return Some(reason);
            }
        }
        if hold == Some(Hold::Delivery) && self.saves_to_folder(state, card) {
            return Some("This delivery saves to a folder. Fix: use Save to folder on the card, so you choose where.".to_string());
        }
        if hold == Some(Hold::Delivery) && has_pr {
            return Some("Merging the pull request is what finishes this card. Fix: use Merge on the Review card.".to_string());
        }
        if hold == Some(Hold::PlanApproval) && !state.plans.get(&card.id).is_some_and(|p| p.state == PlanState::Approved) {
            return Some(format!(
                "{} to {} is the plan approval gate: approve the plan on the card (or plan it first)",
                self.phase_label(&card.phase),
                self.phase_label(&dest.phase)
            ));
        }
        if let Some(reason) = self.unchecked_refusal(state, card, dest) {
            return Some(reason);
        }
        let unproved = crate::proving::unproved_criteria(state, card.id);
        if hold == Some(Hold::SendToReview) && !unproved.is_empty() {
            return Some(format!(
                "Criteria {} are not proved. Fix: prove them with evidence, mark them not applicable, or use Send to review with explicit approval of the unproved criteria.",
                unproved.iter().map(u32::to_string).collect::<Vec<_>>().join(", ")
            ));
        }
        None
    }

    /// Why the founder may not put the card in the approval before delivery: the Workflow has a
    /// checks phase and they have not passed since an agent last worked on the card.
    pub(crate) fn unchecked_refusal(&self, state: &BoardState, card: &Card, to: &Dest) -> Option<String> {
        if to.phase == card.phase.as_str() {
            return None;
        }
        let flow = state.flow_of(card)?;
        let at = flow.index_of(to.phase.as_str())?;
        if flow.phases[at].step != StepType::Approval || flow.path_of(at, PathKind::Next)?.to != PathTo::Done {
            return None;
        }
        self.not_checked_refusal(state, card)
    }

    /// [`Engine::not_checked_refusal`] for the first of these tickets that has one.
    pub(crate) fn not_checked_any(&self, state: &BoardState, tickets: &[crate::CardId]) -> Option<String> {
        state.cards.iter().filter(|c| tickets.contains(&c.id)).find_map(|c| self.not_checked_refusal(state, c))
    }

    /// Why the card's work may not go towards delivery: the Workflow has a checks phase and they
    /// have not passed since an agent last worked on it, or a reviewing phase on its way has not
    /// cleared it since then. A test Card delivers nothing, so there
    /// is nothing to protect.
    pub(crate) fn not_checked_refusal(&self, state: &BoardState, card: &Card) -> Option<String> {
        if state.test_cards.contains_key(&card.id) {
            return None;
        }
        if state.unchecked.contains(&card.id) {
            let checks = state.flow_of(card)?.checks_phase()?;
            return Some(format!(
                "The checks have not passed since an agent last worked on this card. Fix: move it to {} and let the checks pass first.",
                checks.name
            ));
        }
        let owed = state.owed_reviews(card);
        if owed.is_empty() {
            return None;
        }
        let phase = owed.join(" or ");
        Some(format!(
            "The checks in {phase}, with their review, have not passed since an agent last worked on this card. Fix: move it to {phase} and let them pass first."
        ))
    }

    /// The phases you can move this card to now, each with the phases the move would pass over.
    pub(crate) fn move_options(&self, card: &Card) -> Vec<MoveOption> {
        let defs = self.column_defs_for(&self.flow_name_of(card.id));
        let here = defs.iter().position(|d| d.name == card.phase.as_str());
        let held = self.label_conflict(card.id).is_some();
        let passed = |d: &crate::placement::ColumnDef| d.step != Some(StepType::Deliver);
        defs.iter()
            .enumerate()
            .filter(|(i, d)| Some(*i) != here && passed(d))
            .filter_map(|(i, d)| {
                let to = Phase::new(d.name.clone());
                if held && !to.is_inbox() {
                    return None;
                }
                let dest = self.state.dest_named(card, &to)?;
                if self.move_refusal(&self.state, card, &dest, Mover::Founder).is_some() {
                    return None;
                }
                let skips = match here {
                    Some(from) if from + 1 < i => defs[from + 1..i].iter().filter(|d| passed(d)).map(|d| d.name.clone()).collect(),
                    _ => vec![],
                };
                Some(MoveOption { phase: to, skips })
            })
            .collect()
    }

    /// Why an agent may not make this move, or None if it may. An agent moves a card to the next
    /// phase, or back to the phase a failed check names, and starts a card that is waiting. It
    /// never leaves a phase that asks for a person, enters an approval or delivers.
    pub(crate) fn agent_refusal(&self, state: &BoardState, card: &Card, to: &Dest) -> Option<String> {
        let from = state.stage_of(card);
        let starts = to.phase == card.phase.as_str() && card.waiting;
        let to_step = state.flow_of(card).and_then(|f| f.phase(to.phase.as_str())).map(|p| p.step);
        let along = if to.phase.is_done() {
            // Only a path that delivers nothing, and never past a pull request still open.
            state.may_finish(card) && crate::pr::pull_request_of(state, card.id).is_none()
        } else {
            state.path_dests(card).iter().any(|(_, d)| d.phase == to.phase)
        };
        // A planned card whose plan phase leaves a choice has passed the founder's gate already:
        // what is left is routing.
        let routing = from == Stage::Plan && state.has_choice(card) && state.plans.get(&card.id).is_some_and(|p| p.state == PlanState::Approved);
        let waits = !routing && (matches!(from, Stage::Review | Stage::Task | Stage::Wait) || state.leaves_waiting(card) || from == Stage::Plan);
        let allowed = starts || (along && !card.waiting && !waits && to_step != Some(StepType::Approval));
        if allowed && !(to.phase != card.phase.as_str() && state.question_pending(card)) {
            return None;
        }
        if allowed {
            return Some(format!("{} has a question for the founder that is not settled, so the card stays in it", card.phase));
        }
        let (a, b) = (self.phase_label(&card.phase), self.phase_label(&to.phase));
        if (!routing && self.hold_between(state, card, to).is_some()) || waits || to_step == Some(StepType::Approval) || to.phase.is_done() {
            return Some(format!("{a} to {b} is a gate: only the founder can approve it"));
        }
        Some(format!(
            "agents move cards forward along allowed edges only (and back from checks to the build phase); {a} to {b} is not one"
        ))
    }
}
