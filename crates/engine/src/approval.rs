//! Where a person must act, chosen by Step type and the phase's wait setting, not by phase name.
//! A card leaving a phase that waits (an agent step with `wait = true`, an approval, a delivery)
//! needs the founder; so does entering an approval step or leaving the Workflow for Done. No
//! Workflow can switch this off: validation refuses `wait = false` on an approval or a delivery,
//! and the shape check refuses an agent step that skips the plan approval.

use crate::placement::software_phase;
use crate::workflow::{self, StepType};
use crate::{Engine, Phase};

/// What a move needs a person for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Hold {
    /// Leaving an agent step that waits: the plan is approved first.
    PlanApproval,
    /// Entering an approval step: someone sends the work to review.
    SendToReview,
    /// Leaving the Workflow: work is delivered, for example by merging a pull request.
    Delivery,
}

impl Engine {
    /// Whether the phase the card leaves waits for a person, by its step type and wait setting.
    fn leaves_waiting(&self, from: Phase) -> bool {
        let (name, step, queued) = software_phase(from);
        let Some(step) = step else { return false };
        if queued {
            return false;
        }
        if matches!(step, StepType::Approval | StepType::Deliver) {
            return true;
        }
        let folder = self.project_folder.as_deref().unwrap_or("");
        let file = self
            .project_workflows(folder)
            .ok()
            .or_else(|| workflow::parse(workflow::DEFAULT_WORKFLOW).ok());
        file.and_then(|f| f.workflows.values().find_map(|w| w.phase(name).map(|p| p.waits()))).unwrap_or(false)
    }

    /// The person this move needs, or None when an agent may make it.
    pub(crate) fn hold_between(&self, from: Phase, to: Phase) -> Option<Hold> {
        let (_, to_step, _) = software_phase(to);
        let (_, from_step, _) = software_phase(from);
        if from_step == Some(StepType::Approval) && to == Phase::Shipped {
            Some(Hold::Delivery)
        } else if to_step == Some(StepType::Approval) && from_step == Some(StepType::Checks) {
            Some(Hold::SendToReview)
        } else if from_step == Some(StepType::Agent) && self.leaves_waiting(from) && to == Phase::Ready {
            Some(Hold::PlanApproval)
        } else {
            None
        }
    }
}
