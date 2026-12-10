//! Where a person must act, chosen by Step type and the phase's wait setting, not by phase name.
//! A card leaving a phase that waits (an agent step with `wait = true`, an approval, a delivery)
//! needs the founder; so does entering an approval step or leaving the Workflow for Done. No
//! Workflow can switch this off: validation refuses `wait = false` on an approval or a delivery,
//! and refuses a delivery that does not come right after an approval.

use crate::placement::{Dest, Stage};
use crate::workflow::StepType;
use crate::{BoardState, Card, Engine};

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
        } else if from == Stage::Plan && to.phase == state.next_dest(card).phase {
            Some(Hold::PlanApproval)
        } else if matches!(from, Stage::Queued | Stage::Build) && state.leaves_waiting(card) && !to.phase.is_inbox() {
            Some(Hold::Approval)
        } else {
            None
        }
    }

    /// Why an agent may not make this move, or None if it may. An agent moves a card to the next
    /// phase, or back to the phase a failed check names, and starts a card that is waiting. It
    /// never leaves a phase that asks for a person, enters an approval or delivers.
    pub(crate) fn agent_refusal(&self, state: &BoardState, card: &Card, to: &Dest) -> Option<String> {
        let from = state.stage_of(card);
        let starts = to.phase == card.phase.as_str() && card.waiting;
        let to_step = state.flow_of(card).and_then(|f| f.phase(to.phase.as_str())).map(|p| p.step);
        let next = state.next_dest(card);
        let back = state.back_dest(card);
        let along = (to.phase == next.phase && !to.phase.is_done()) || back.as_ref().is_some_and(|b| b.phase == to.phase);
        let waits = matches!(from, Stage::Review | Stage::Task | Stage::Wait) || state.leaves_waiting(card) || from == Stage::Plan;
        let allowed = starts || (along && !card.waiting && !waits && to_step != Some(StepType::Approval));
        if allowed {
            return None;
        }
        let (a, b) = (self.phase_label(&card.phase), self.phase_label(&to.phase));
        if self.hold_between(state, card, to).is_some() || waits || to_step == Some(StepType::Approval) || to.phase.is_done() {
            return Some(format!("{a} to {b} is a gate: only the founder can approve it"));
        }
        Some(format!(
            "agents move cards forward along allowed edges only (and back from checks to the build phase); {a} to {b} is not one"
        ))
    }
}
