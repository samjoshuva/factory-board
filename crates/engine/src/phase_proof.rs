//! The files a phase names as its evidence, read from the Card's own folder for the person who
//! approves. Phases are told apart by step type, never by name.

use crate::types::{Card, PhaseProofFile};
use crate::blueprint::{proof_path_problem, StepType};
use crate::Engine;

/// Largest file shown whole; a longer one is cut here and says so.
const SHOWN_BYTES: usize = 64 * 1024;

impl Engine {
    /// The proof files to show on a Card that waits for a person: those of every phase since the
    /// last approval (or delivery) up to and including the Card's own. Empty when the Card is not
    /// waiting on a person.
    pub(crate) fn phase_proof_files(&self, card: &Card) -> Vec<PhaseProofFile> {
        let Some(flow) = self.state.flow_of(card) else { return vec![] };
        let Some(at) = flow.index_of(card.phase.as_str()) else { return vec![] };
        let here = &flow.phases[at];
        if !(here.step == StepType::Approval || (here.waits() && card.waiting)) {
            return vec![];
        }
        let boundary = |s: StepType| matches!(s, StepType::Approval | StepType::Deliver);
        let from = flow.phases[..at].iter().rposition(|p| boundary(p.step)).map_or(0, |i| i + 1);
        let folder = self.state.runs.get(&card.id).and_then(|r| r.worktree.clone());
        let mut out = vec![];
        for phase in &flow.phases[from..=at] {
            for name in &phase.proof {
                let read = match (&folder, proof_path_problem(name)) {
                    (Some(folder), None) => self.ports.folders.read_file(folder, name).ok().flatten(),
                    _ => None,
                };
                let (text, truncated) = match &read {
                    Some(bytes) => (
                        Some(String::from_utf8_lossy(&bytes[..bytes.len().min(SHOWN_BYTES)]).into_owned()),
                        bytes.len() > SHOWN_BYTES,
                    ),
                    None => (None, false),
                };
                out.push(PhaseProofFile {
                    phase: crate::Phase::new(&phase.name),
                    name: name.clone(),
                    missing: read.is_none(),
                    text,
                    truncated,
                });
            }
        }
        out
    }
}
