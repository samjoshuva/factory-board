//! Where a card stands in its Workflow: the Workflow's name and the phase's name and step type,
//! recorded beside the fixed phase. The fixed phase still drives behaviour; this is the data
//! the engine will move to. The built-in software Workflow names the fixed phases.

use serde::{Deserialize, Serialize};

use crate::workflow::{self, StepType};
use crate::{BoardState, Engine, Phase};

/// The version of the saved board. 0 (no field) is a board saved before placements existed.
pub const BOARD_VERSION: u32 = 1;

/// A card's Workflow and phase in it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Placement {
    /// The Workflow the card follows.
    pub workflow: String,
    /// The phase's name in that Workflow; "Inbox" before the first phase, "Done" after the last.
    pub phase: String,
    /// What the phase does; none for Inbox and Done.
    pub step: Option<StepType>,
    /// The card is queued at the start of this phase, not yet started (today's Ready).
    #[serde(default)]
    pub waiting: bool,
}

/// The built-in software Workflow's name for a fixed phase: (phase name, step, waiting).
pub(crate) fn software_phase(phase: Phase) -> (&'static str, Option<StepType>, bool) {
    match phase {
        Phase::Inbox => ("Inbox", None, false),
        Phase::Planning => ("Planning", Some(StepType::Agent), false),
        Phase::Ready => ("Building", Some(StepType::Agent), true),
        Phase::Building => ("Building", Some(StepType::Agent), false),
        Phase::Proving => ("Proving", Some(StepType::Checks), false),
        Phase::Review => ("Review", Some(StepType::Approval), false),
        Phase::Shipped => ("Done", None, false),
    }
}

/// The Workflow's own name for the agent or checks phase a card is in, found by step type.
fn agent_or_checks_name(workflow: &workflow::Workflow, step: Option<StepType>, phase: Phase) -> Option<String> {
    let found = match (step?, phase) {
        (StepType::Agent, Phase::Planning) => workflow.plan_phase(),
        (StepType::Agent, _) => workflow.build_phase(),
        (StepType::Checks, _) => workflow.checks_phase(),
        _ => None,
    };
    found.map(|p| p.name.clone())
}

/// The fixed phase each of a runnable Workflow's phases stands for, in order.
const PHASE_OF_STEP: [Phase; 5] = [Phase::Planning, Phase::Building, Phase::Proving, Phase::Review, Phase::Shipped];

/// One Kanban column: its name, its step type and the fixed phase it stands for.
pub(crate) struct ColumnDef {
    pub name: String,
    pub step: Option<StepType>,
    pub phase: Phase,
}

impl Engine {
    /// The Kanban columns: Inbox, the project's default Workflow's phases, then Done.
    pub(crate) fn column_defs(&self) -> Vec<ColumnDef> {
        let file = self
            .project_workflows(self.project_folder.as_deref().unwrap_or(""))
            .ok()
            .or_else(|| workflow::parse(workflow::DEFAULT_WORKFLOW).ok());
        let phases = file
            .as_ref()
            .and_then(|f| f.workflows.get(&f.default))
            .map(|w| w.phases.clone())
            .unwrap_or_default();
        let mut out = vec![ColumnDef { name: "Inbox".into(), step: None, phase: Phase::Inbox }];
        out.extend(phases.iter().enumerate().map(|(i, p)| ColumnDef {
            name: p.name.clone(),
            step: Some(p.step),
            phase: PHASE_OF_STEP[i.min(PHASE_OF_STEP.len() - 1)],
        }));
        out.push(ColumnDef { name: "Done".into(), step: None, phase: Phase::Shipped });
        out
    }

    /// The Workflow's name for a fixed phase, as a column shows it. A waiting card is in the
    /// build column, so Ready reads as Building. Shipped is Done.
    pub(crate) fn phase_label(&self, phase: Phase) -> String {
        let phase = if phase == Phase::Ready { Phase::Building } else { phase };
        let cols = self.column_defs();
        cols.iter().rev().find(|c| c.phase == phase).map(|c| c.name.clone()).unwrap_or_else(|| format!("{phase:?}"))
    }

    /// Where a card stands in its Workflow, once the board has seen it.
    pub fn placement(&self, card: crate::CardId) -> Option<Placement> {
        self.state.placements.get(&card).cloned()
    }

    /// Bring every card's placement in step with its phase, and stamp the board version. A card
    /// takes its Workflow from its labels while it is still in the Inbox, then keeps it. Cheap
    /// and idempotent, so it runs on load and before every save.
    pub(crate) fn place_cards(&self, state: &mut BoardState) {
        state.version = BOARD_VERSION;
        let file = self.project_workflows(self.project_folder.as_deref().unwrap_or("")).ok();
        let live: std::collections::BTreeSet<_> = state.cards.iter().map(|c| c.id).collect();
        state.placements.retain(|id, _| live.contains(id));
        for card in &state.cards {
            let (phase, step, waiting) = software_phase(card.phase);
            let kept = state.placements.get(&card.id).map(|p| p.workflow.clone());
            let workflow = match kept {
                Some(w) if card.phase != Phase::Inbox => w,
                _ => {
                    let labels = state.github.issues.get(&card.id).map(|m| m.labels.as_slice()).unwrap_or_default();
                    file.as_ref()
                        .and_then(|f| f.for_labels(labels).ok().map(|(name, _)| name.to_string()))
                        .unwrap_or_else(|| workflow::DEFAULT_WORKFLOW_NAME.to_string())
                }
            };
            let phase = file
                .as_ref()
                .and_then(|f| f.workflows.get(&workflow))
                .and_then(|w| agent_or_checks_name(w, step, card.phase))
                .unwrap_or_else(|| phase.to_string());
            state.placements.insert(card.id, Placement { workflow, phase, step, waiting });
        }
    }
}
