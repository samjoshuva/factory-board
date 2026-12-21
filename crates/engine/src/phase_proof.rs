//! The finished files of a Card that works in a folder of its own, shown to the person who approves
//! them. A Git project shows its diff instead.

use crate::types::{Card, PhaseProofFile};
use crate::Engine;

/// Largest file shown whole; a longer one is cut here and says so.
const SHOWN_BYTES: usize = 64 * 1024;
/// How many files are shown.
const SHOWN_FILES: usize = 10;

impl Engine {
    /// The text files in the Card's folder, while the Card waits for a person to approve them.
    pub(crate) fn phase_proof_files(&self, card: &Card) -> Vec<PhaseProofFile> {
        let done = self.state.runs.get(&card.id).is_some_and(|r| r.state == crate::RunState::Completed);
        let waits = card.phase == crate::blueprint::REVIEW || (self.state.leaves_waiting(card) && done);
        if !waits || self.state.project.as_ref().is_none_or(|p| p.git) {
            return vec![];
        }
        let Some(folder) = self.state.runs.get(&card.id).and_then(|r| r.worktree.clone()) else { return vec![] };
        let names = self.ports.folders.list_files(&folder).unwrap_or_default();
        names
            .into_iter()
            .filter(|n| !n.split('/').any(|part| part.starts_with('.')))
            .filter_map(|name| {
                let bytes = self.ports.folders.read_file(&folder, &name).ok().flatten()?;
                let truncated = bytes.len() > SHOWN_BYTES;
                let shown = &bytes[..bytes.len().min(SHOWN_BYTES)];
                if shown.contains(&0) {
                    return None;
                }
                let text = Some(String::from_utf8_lossy(shown).into_owned());
                Some(PhaseProofFile { phase: card.phase.clone(), name, missing: false, text, truncated })
            })
            .take(SHOWN_FILES)
            .collect()
    }
}
