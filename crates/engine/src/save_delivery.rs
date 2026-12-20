//! Delivery by saving to a folder (`save_to_folder = true` on a deliver phase). The first delivery
//! outside software: no account, no password. It is the board's own act, after a person approved,
//! and only a person's `SaveToFolder` command does it; an agent has no way to. The destination is
//! chosen by a person and kept on the board (`BoardState.delivery_folders`), never in the file.
//! An existing file is replaced only with a clear yes, and the files saved are recorded on the Card.

use std::path::{Component, Path};

use crate::engine::Engine;
use crate::placement::{Dest, Stage};
use crate::types::SaveDelivery;
use crate::blueprint::StepType;
use crate::{BoardState, Card, CardId, EngineError, Event, Mover, Phase, Status, TimelineKind};

impl BoardState {
    /// The save-to-folder delivery phase right after the card's approval phase, if it has one.
    fn save_phase_after(&self, card: &Card) -> Option<Phase> {
        let flow = self.flow_of(card)?;
        let at = flow.index_of(card.phase.as_str())?;
        let next = flow.phases.get(at + 1)?;
        (next.step == StepType::Deliver && next.save_to_folder).then(|| Phase::new(next.name.clone()))
    }
}

impl Engine {
    /// Whether the card's coming delivery is a save to a folder.
    pub(crate) fn saves_to_folder(&self, state: &BoardState, card: &Card) -> bool {
        state.stage_of(card) == Stage::Review && state.save_phase_after(card).is_some()
    }

    pub(crate) fn save_delivery_of(&self, card: &Card) -> Option<SaveDelivery> {
        if self.state.stage_of(card) != Stage::Review {
            return None;
        }
        let phase = self.state.save_phase_after(card)?;
        let folder = self.state.delivery_folders.get(phase.as_str()).cloned();
        Some(SaveDelivery { phase, folder })
    }

    pub(crate) fn choose_destination(&self, next: &mut BoardState, phase: &str, folder: &str) -> Result<Vec<Event>, EngineError> {
        let saves = next.blueprints.values().flat_map(|w| w.phases.iter()).any(|p| p.name == phase && p.step == StepType::Deliver && p.save_to_folder);
        if !saves {
            return Err(EngineError::Invalid(format!("phase \"{phase}\" does not save to a folder, so it has no destination to choose.")));
        }
        let project = next.project.as_ref().map(|p| p.folder.clone()).unwrap_or_default();
        let folder = check_destination(folder, &project)?;
        next.delivery_folders.insert(phase.to_string(), folder.clone());
        Ok(vec![Event::DestinationChosen { phase: phase.to_string(), folder }])
    }

    pub(crate) fn save_to_folder(
        &self,
        next: &mut BoardState,
        card: CardId,
        repo: &str,
        folder: Option<String>,
        overwrite: bool,
    ) -> Result<Vec<Event>, EngineError> {
        let Some(c) = next.cards.iter().find(|c| c.id == card).cloned() else {
            return Err(Self::no_card(card));
        };
        let Some(phase) = next.save_phase_after(&c).filter(|_| next.stage_of(&c) == Stage::Review) else {
            return Err(EngineError::Invalid(format!(
                "card #{card} is not waiting to be saved to a folder. Fix: move it to the approval phase of a Blueprint that saves to a folder."
            )));
        };
        // A child of a running Spec is delivered with the whole, once.
        Self::ships_on_its_own(next, card)?;
        if let Some(reason) = self.not_checked_refusal(next, &c) {
            return Err(EngineError::Invalid(reason));
        }
        let unapproved = crate::merge::unapproved_gated_paths(next, card);
        if !unapproved.is_empty() {
            return Err(EngineError::Invalid(crate::merge::gated_delivery_refusal(&unapproved)));
        }
        let chosen = match folder.filter(|f| !f.trim().is_empty()).or_else(|| next.delivery_folders.get(phase.as_str()).cloned()) {
            Some(f) => f,
            None => {
                return Err(EngineError::Invalid(
                    "no folder is chosen to save to. Fix: choose the folder you want the work saved in.".into(),
                ))
            }
        };
        let project = next.project.as_ref().map(|p| p.folder.clone()).unwrap_or_else(|| repo.to_string());
        let destination = check_destination(&chosen, &project)?;
        let Some(source) = next.runs.get(&card).and_then(|r| r.worktree.clone()) else {
            return Err(EngineError::Invalid(format!("card #{card} has no folder of its own yet, so there is nothing to save.")));
        };
        let folders = &self.ports.folders;
        let files = folders.list_files(&source)?;
        if files.is_empty() {
            return Err(EngineError::Invalid(format!("card #{card} has no files to save. Fix: let the agent finish its work first.")));
        }
        let mut existing = vec![];
        for f in &files {
            if folders.has_file(&destination, f)? {
                existing.push(f.clone());
            }
        }
        if !existing.is_empty() && !overwrite {
            self.record(
                next,
                card,
                TimelineKind::SaveHeld,
                format!("Nothing was saved to {destination}: {} would be replaced. Say yes to replace them.", existing.join(", ")),
            );
            return Ok(vec![Event::SaveNeedsYes { card, existing }]);
        }
        folders.create(&destination)?;
        for f in &files {
            folders.copy_file(&source, &destination, f)?;
        }
        next.delivery_folders.insert(phase.as_str().to_string(), destination.clone());
        let replaced = if existing.is_empty() { String::new() } else { format!(" (replaced: {})", existing.join(", ")) };
        self.record(
            next,
            card,
            TimelineKind::SavedToFolder,
            format!("Saved {} file(s) to {destination}{replaced}: {}", files.len(), files.join(", ")),
        );
        let from = c.phase.clone();
        next.put_card(card, &Dest { phase: Phase::done(), waiting: false });
        if let Some(c) = next.cards.iter_mut().find(|c| c.id == card) {
            c.status = Status::Idle;
        }
        self.record(
            next,
            card,
            TimelineKind::Moved { from: from.clone(), to: Phase::done(), by: Mover::Founder },
            format!("Moved from {from} to Done"),
        );
        let mut events = vec![
            Event::SavedToFolder { card, folder: destination, files },
            Event::CardMoved { card, from, to: Phase::done(), by: Mover::Founder },
        ];
        // A Spec's children were delivered inside its one folder: they finish with the whole.
        for child in Self::group_of(next, card).into_iter().filter(|t| *t != card) {
            let Some(from) = next.cards.iter().find(|c| c.id == child && !c.phase.is_done()).map(|c| c.phase.clone()) else { continue };
            next.put_card(child, &Dest { phase: Phase::done(), waiting: false });
            if let Some(c) = next.cards.iter_mut().find(|c| c.id == child) {
                c.status = Status::Idle;
            }
            self.record(next, child, TimelineKind::Moved { from: from.clone(), to: Phase::done(), by: Mover::Founder }, format!("Moved from {from} to Done"));
            events.push(Event::CardMoved { card: child, from, to: Phase::done(), by: Mover::Founder });
        }
        Ok(events)
    }
}

/// A destination must be a whole path, never climb with `..`, and never be one of the Cards' own
/// folders (a delivery goes out of the work, not into another piece of it).
fn check_destination(folder: &str, project: &str) -> Result<String, EngineError> {
    let folder = folder.trim();
    let bad = |why: &str| EngineError::Invalid(format!("{folder} cannot be the destination: {why}. Fix: choose another folder."));
    let path = Path::new(folder);
    if !path.is_absolute() {
        return Err(bad("it is not a full folder path"));
    }
    if path.components().any(|c| c == Component::ParentDir) {
        return Err(bad("it climbs out with .."));
    }
    let root = crate::ports::cards_root(project);
    let trimmed = folder.trim_end_matches('/');
    if !project.is_empty() && (trimmed == root || trimmed.starts_with(&format!("{root}/"))) {
        return Err(bad("it is where Cards do their work"));
    }
    Ok(trimmed.to_string())
}
