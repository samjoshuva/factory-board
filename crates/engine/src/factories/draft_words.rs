//! The new-factory flow's Blueprint step in words (`docs/adr/0016`): the drafting agent reads
//! every Codebase and drafts the Factory's files. The agent's run is a job: [`Factories::start_draft_setup`] records it and
//! hands it out, [`FactorySetupJob::execute`] runs it with nothing held, and
//! [`Factories::finish_draft_setup`] records how it ended. See `setup/` for the drafting.

use super::new_factory::FactoryDraft;
use super::{Factories, FactoryEvent};
use crate::setup::{Place, PreparedSetup, SetupDraft, SetupReport, SetupState};
use crate::{Codebase, EngineError, Event};

/// One drafting run, ready to execute without the board.
pub struct FactorySetupJob {
    prepared: PreparedSetup,
}

impl FactorySetupJob {
    /// Run the agent. Reads only. Never fails: problems are in the report.
    pub fn execute(&self, emit: &mut dyn FnMut(Event)) -> SetupReport {
        self.prepared.execute(emit)
    }
}

impl Factories {
    /// The Factory being made, as a draft of its files sees it.
    pub(super) fn draft_place(&self, draft: &FactoryDraft) -> Result<Place, EngineError> {
        if draft.codebases.is_empty() {
            return Err(EngineError::Invalid("the Factory has no Codebase to read yet. Fix: add the folders it builds in first.".into()));
        }
        if draft.home_folder().is_empty() {
            return Err(EngineError::Invalid("the Factory has no home yet. Fix: choose where its files live first.".into()));
        }
        let git = |folder: &str| self.ports.folders.is_git_repo(folder).unwrap_or(false);
        Ok(Place {
            home: draft.home_folder().to_string(),
            codebases: draft.codebases.iter().map(|c| Codebase { name: c.name.clone(), folder: c.folder.clone(), git: git(&c.folder), owns: c.owns.clone() }).collect(),
            disk: self.ports.repo.clone(),
            worktrees: self.ports.worktrees.clone(),
            new: true,
            may_change: draft.setup.as_ref().is_some_and(|s| !s.words.is_empty()),
        })
    }

    /// Record that a draft is under way and get the agent's run ready. Refused while one is.
    pub fn start_draft_setup(&mut self, words: &str) -> Result<FactorySetupJob, EngineError> {
        let draft = self.draft_mut()?.clone();
        let place = self.draft_place(&draft)?;
        let earlier = draft.setup.clone().unwrap_or_else(|| SetupDraft { repo: place.home.clone(), ..Default::default() });
        if earlier.state == SetupState::Drafting && earlier.asked.is_some() {
            return Err(EngineError::Invalid("a setup is being drafted. Fix: wait for it, or stop it first.".into()));
        }
        let (prepared, next) = self.engine.prepare_draft(place, earlier, words, &[])?;
        self.edit(|d| {
            d.setup = Some(next);
            d.template = None;
            Ok(())
        })?;
        Ok(FactorySetupJob { prepared })
    }

    /// Record how a run ended. Nothing happens when the draft moved on meanwhile (discarded,
    /// or the Codebases changed so the run's answer is about others).
    pub fn finish_draft_setup(&mut self, job: &FactorySetupJob, report: SetupReport) -> Result<Vec<FactoryEvent>, EngineError> {
        let Some(draft) = self.index.draft.as_mut() else { return Ok(vec![]) };
        let Some(setup) = draft.setup.as_mut() else { return Ok(vec![]) };
        let Some(event) = job.prepared.record(report, setup) else { return Ok(vec![]) };
        draft.reviewed = None;
        let step = draft.step;
        self.store.save_index(&self.index)?;
        Ok(vec![FactoryEvent::Board(vec![event]), FactoryEvent::DraftChanged { step }])
    }

    /// A run that was under way when the app closed did not finish.
    pub(super) fn recover_draft_setup(&mut self) -> Result<(), EngineError> {
        if !self.index.draft.as_mut().and_then(|d| d.setup.as_mut()).is_some_and(SetupDraft::recover) {
            return Ok(());
        }
        self.store.save_index(&self.index)
    }
}
