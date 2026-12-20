//! The new-factory flow's Blueprint step in words (`docs/adr/0016`): the drafting agent reads
//! every Codebase and drafts the Factory's files, and what it drafted is turned into the files
//! Create would write. The agent's run is a job: [`Factories::start_draft_setup`] records it and
//! hands it out, [`FactorySetupJob::execute`] runs it with nothing held, and
//! [`Factories::finish_draft_setup`] records how it ended. See `setup/factory.rs` for the drafting.

use super::new_factory::FactoryDraft;
use super::{Factories, FactoryEvent};
use crate::setup::{ContextCodebase, FactoryContext, PreparedSetup, SetupDraft, SetupReport, SetupState, Target};
use crate::{skills, EngineError, Event};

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

fn context(draft: &FactoryDraft) -> Result<FactoryContext, EngineError> {
    if draft.codebases.is_empty() {
        return Err(EngineError::Invalid("the Factory has no Codebase to read yet. Fix: add the folders it builds in first.".into()));
    }
    if draft.home_folder().is_empty() {
        return Err(EngineError::Invalid("the Factory has no home yet. Fix: choose where its files live first.".into()));
    }
    Ok(FactoryContext {
        home: draft.home_folder().to_string(),
        codebases: draft.codebases.iter().map(|c| ContextCodebase { name: c.name.clone(), folder: c.folder.clone(), owns: c.owns.clone() }).collect(),
    })
}

impl Factories {
    /// Record that a draft is under way and get the agent's run ready. Refused while one is.
    pub fn start_draft_setup(&mut self, words: &str) -> Result<FactorySetupJob, EngineError> {
        let draft = self.draft_mut()?.clone();
        let ctx = context(&draft)?;
        let (prepared, next) = self.engine.prepare_factory_setup(&ctx, draft.setup.clone(), words)?;
        self.edit(|d| {
            d.setup = Some(next);
            d.template = None;
            d.bundle = None;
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
        let Some(setup) = self.index.draft.as_mut().and_then(|d| d.setup.as_mut()).filter(|s| s.state == SetupState::Drafting) else { return Ok(()) };
        setup.state = SetupState::Failed;
        setup.failure = Some("The app closed while your setup was being drafted. Fix: try again. What you wrote is kept.".into());
        self.store.save_index(&self.index)
    }

    /// What stops the words' draft being used.
    pub(super) fn setup_problems(&self, draft: &FactoryDraft) -> Vec<String> {
        let Some(setup) = &draft.setup else { return vec![] };
        let Ok(ctx) = context(draft) else { return vec![] };
        let mut out = vec![];
        match setup.state {
            SetupState::Drafting => out.push("The Blueprint is still being drafted. Fix: wait for it to finish.".into()),
            SetupState::Failed if setup.files.is_empty() => out.push("The Blueprint could not be drafted. Fix: say how you work again.".into()),
            _ => {}
        }
        out.extend(self.engine.factory_problems(&ctx, &setup.files));
        let has_one = setup.files.contains_key(crate::blueprint::BLUEPRINT_FILE)
            || self.ports.repo.exists(&ctx.home, crate::factory_file::FACTORY_BLUEPRINT_FILE).unwrap_or(false);
        if !setup.files.is_empty() && !has_one {
            out.push("The draft has no Blueprint. Fix: say how you work again.".into());
        }
        out
    }

    /// The files a words draft would write besides the Factory file: the Blueprint and the
    /// Orchestrator's instructions in the home, a Codebase file for each Codebase it drafted one
    /// for, and each skill in every Codebase that has not got it. `put(folder, path, text)`.
    pub(super) fn words_files(
        &self,
        draft: &FactoryDraft,
        setup: &SetupDraft,
        put: &mut dyn FnMut(&str, String, String) -> Result<(), EngineError>,
    ) -> Result<(), EngineError> {
        let home = draft.home_folder().to_string();
        for (key, text) in &setup.files {
            match crate::setup::target(key) {
                Target::Home(path) => put(&home, path, text.clone())?,
                Target::Codebase(name, path) => {
                    if let Some(c) = draft.codebases.iter().find(|c| c.name == name) {
                        put(&c.folder, path, text.clone())?;
                    }
                }
                Target::EveryCodebase(path) => {
                    let skill_dir = path.rsplit_once('/').map(|(d, _)| d.to_string()).filter(|_| path.starts_with(skills::SKILLS_DIR));
                    for c in &draft.codebases {
                        // A skill that is already there is the person's.
                        if skill_dir.as_ref().is_some_and(|d| self.ports.repo.exists(&c.folder, d).unwrap_or(false)) {
                            continue;
                        }
                        put(&c.folder, path.clone(), text.clone())?;
                    }
                }
            }
        }
        Ok(())
    }
}
