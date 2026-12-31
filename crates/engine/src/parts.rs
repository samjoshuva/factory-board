//! A parent and its parts. A card with sub-issues or subtasks is not built itself
//! (`CardKind::Spec`): each part is a Card of its own, and the parent finishes with the last one.

use crate::placement::Dest;
use crate::{BoardState, CardId, CardKind, Engine, IssueState, Phase, TimelineKind};

impl BoardState {
    pub(crate) fn parts_of(&self, parent: CardId) -> Vec<CardId> {
        self.cards.iter().filter(|c| self.github.issues.get(&c.id).is_some_and(|m| m.parent == Some(parent))).map(|c| c.id).collect()
    }

    /// Whether a part that came in with its parent is somebody else's to do, or another
    /// program's: it is on the board to be followed, not built.
    pub(crate) fn someone_elses(&self, card: CardId) -> bool {
        self.github.issues.get(&card).is_some_and(|m| m.parent.is_some())
            && self.github.items.get(&card).is_some_and(|m| m.others || m.automated)
    }
}

impl Engine {
    /// Why nothing starts on a card that is somebody else's to do.
    pub(crate) const SOMEONE_ELSES: &'static str =
        "this is assigned to someone else, so it is left to them. Fix: assign it to yourself or to nobody where it came from, then sync.";

    /// Run on every save: a parent is finished by the save that finishes its last part. Only one
    /// with a part Factory worked on: closing somebody's own list is not the board's to do.
    pub(crate) fn finish_parents(&self, next: &mut BoardState) {
        let done = |state: &BoardState, id: CardId| state.cards.iter().any(|c| c.id == id && c.phase.is_done());
        let open: Vec<CardId> = next.cards.iter().filter(|c| c.kind == CardKind::Spec && !c.phase.is_done()).map(|c| c.id).collect();
        for parent in open {
            let parts = next.parts_of(parent);
            let finished = |id: &CardId| done(next, *id) || next.github.issues.get(id).is_some_and(|m| m.state == IssueState::Closed);
            let just_now = parts.iter().any(|id| done(next, *id) && !done(&self.state, *id));
            let ours = parts.iter().any(|id| next.runs.contains_key(id));
            if just_now && ours && parts.iter().all(finished) {
                next.put_card(parent, &Dest { phase: Phase::done(), waiting: false });
                self.record(next, parent, TimelineKind::Decision, "Every part is done, so this is done.");
            }
        }
    }
}
