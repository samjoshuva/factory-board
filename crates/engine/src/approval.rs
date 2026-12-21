//! Where a person must act, chosen by the kind of place a card is at, never by a step's name. A
//! card leaving the plan, a step you approve or Review needs the founder; so does entering Review
//! and leaving the Blueprint for Done. No Blueprint can switch this off: Review is added by the
//! board, after every step and before any delivery, and a file has no way to say otherwise.

use crate::placement::{Dest, Stage};
use crate::blueprint::REVIEW;
use crate::{BoardState, Card, Engine, MoveOption, Mover, Phase, PlanState, Status};

/// What a move needs a person for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Hold {
    /// Leaving the plan step: the plan is approved first.
    PlanApproval,
    /// Leaving any other step you approve: a person says the work is good.
    Approval,
    /// Entering Review: someone sends the work there.
    SendToReview,
    /// Leaving the Blueprint: work is delivered, for example by merging a pull request.
    Delivery,
}

impl Engine {
    /// The person this move needs, or None when an agent may make it.
    pub(crate) fn hold_between(&self, state: &BoardState, card: &Card, to: &Dest) -> Option<Hold> {
        let from = state.stage_of(card);
        if to.phase == card.phase.as_str() {
            return None;
        }
        if to.phase.is_done() && matches!(from, Stage::Review) {
            Some(Hold::Delivery)
        } else if to.phase == REVIEW && matches!(from, Stage::Prove | Stage::Build) {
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
        if by != Mover::Founder {
            return self.agent_refusal(state, card, dest);
        }
        let hold = self.hold_between(state, card, dest);
        let has_pr = crate::pr::pull_request_of(state, card.id).is_some();
        // The delivery itself is held to the checks, not only the way into Review.
        let delivers = state.flow_of(card).is_some_and(|f| f.deliver.is_some());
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

    /// Why the founder may not put the card in Review: its Blueprint has Checks and they have not
    /// passed since an agent last worked on the card.
    pub(crate) fn unchecked_refusal(&self, state: &BoardState, card: &Card, to: &Dest) -> Option<String> {
        if to.phase == card.phase.as_str() || to.phase != REVIEW {
            return None;
        }
        self.not_checked_refusal(state, card)
    }

    /// [`Engine::not_checked_refusal`] for the first of these tickets that has one.
    pub(crate) fn not_checked_any(&self, state: &BoardState, tickets: &[crate::CardId]) -> Option<String> {
        state.cards.iter().filter(|c| tickets.contains(&c.id)).find_map(|c| self.not_checked_refusal(state, c))
    }

    /// Why the card's work may not go towards delivery: its Blueprint has Checks and they have not
    /// passed since an agent last worked on it.
    pub(crate) fn not_checked_refusal(&self, state: &BoardState, card: &Card) -> Option<String> {
        let unchecked = state.unchecked.contains(&card.id) && state.flow_of(card)?.has_checks();
        unchecked.then(|| {
            format!(
                "The checks have not passed since an agent last worked on this card. Fix: move it to {} and let them pass first.",
                crate::blueprint::CHECKS
            )
        })
    }

    /// The places you can move this card to now, each with the places the move would pass over.
    pub(crate) fn move_options(&self, card: &Card) -> Vec<MoveOption> {
        let defs = self.column_defs_for(&self.flow_name_of(card.id));
        let here = defs.iter().position(|d| d.name == card.phase.as_str());
        let held = self.label_conflict(card.id).is_some();
        defs.iter()
            .enumerate()
            .filter(|(i, _)| Some(*i) != here)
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
                    Some(from) if from + 1 < i => defs[from + 1..i].iter().map(|d| d.name.clone()).collect(),
                    _ => vec![],
                };
                Some(MoveOption { phase: to, skips })
            })
            .collect()
    }

    /// Why an agent may not make this move, or None if it may. An agent moves a card on along its
    /// Blueprint, back to an earlier step an agent works in, and starts a card that is waiting. It
    /// never leaves a place that asks for a person, enters Review or delivers.
    pub(crate) fn agent_refusal(&self, state: &BoardState, card: &Card, to: &Dest) -> Option<String> {
        let from = state.stage_of(card);
        let starts = to.phase == card.phase.as_str() && card.waiting;
        let along = if to.phase.is_done() {
            // Only where the step says a card may end, and never past a pull request still open.
            state.end_when(card).is_some() && crate::pr::pull_request_of(state, card.id).is_none()
        } else {
            state.next_paths(card).iter().any(|(d, _)| d.phase == to.phase) || state.earlier_dest(card, to.phase.as_str()).is_some()
        };
        // A planned card whose next step is the Orchestrator's to judge has passed the founder's gate already:
        // what is left is routing.
        let routing = from == Stage::Plan && state.has_choice(card) && state.plans.get(&card.id).is_some_and(|p| p.state == PlanState::Approved);
        let waits = !routing && (matches!(from, Stage::Review | Stage::Task) || state.leaves_waiting(card) || from == Stage::Plan);
        if starts || (along && !card.waiting && !waits && to.phase != REVIEW) {
            return None;
        }
        let (a, b) = (self.phase_label(&card.phase), self.phase_label(&to.phase));
        if (!routing && self.hold_between(state, card, to).is_some()) || waits || to.phase == REVIEW || to.phase.is_done() {
            return Some(format!("{a} to {b} is a gate: only the founder can approve it"));
        }
        Some(format!(
            "agents move cards forward along allowed edges only (and back to an earlier step); {a} to {b} is not one"
        ))
    }
}
