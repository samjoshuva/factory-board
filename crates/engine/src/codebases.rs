//! A Factory's Codebases as the board uses them: each Card is built in the one it carries, and
//! its worktree, guard, Checks, Services, Proof and Readiness all come from that one folder
//! (`docs/adr/0016`). A board with a single Codebase, or none, behaves as it always did.

use crate::{BoardState, CardId, Codebase, Command, Engine, EngineError, Event};

impl BoardState {
    /// The Codebase folder a Card is built in: the one it carries, else the Factory's first.
    /// `None` when the Factory has fewer than two Codebases, so a lone folder stays the shell's to name.
    pub(crate) fn codebase_folder_of(&self, card: CardId) -> Option<&str> {
        if self.codebases.len() < 2 {
            return None;
        }
        let own = self.card_codebase.get(&card).filter(|f| self.codebases.iter().any(|c| &c.folder == *f));
        Some(own.map(String::as_str).unwrap_or(self.codebases[0].folder.as_str()))
    }

    /// The Readiness result kept for this folder, whichever Codebase tried last.
    pub(crate) fn readiness_of(&self, repo: &str) -> Option<&crate::readiness::Readiness> {
        self.readiness.iter().chain(&self.readiness_others).find(|r| r.repo == repo)
    }

    pub(crate) fn readiness_of_mut(&mut self, repo: &str) -> Option<&mut crate::readiness::Readiness> {
        self.readiness.iter_mut().chain(self.readiness_others.iter_mut()).find(|r| r.repo == repo)
    }

    /// Keep a try's result; the result of another Codebase is kept beside it.
    pub(crate) fn keep_readiness(&mut self, result: crate::readiness::Readiness) {
        if let Some(old) = self.readiness.take() {
            if old.repo != result.repo {
                self.readiness_others.retain(|r| r.repo != old.repo);
                self.readiness_others.push(old);
            }
        }
        self.readiness_others.retain(|r| r.repo != result.repo);
        self.readiness = Some(result);
    }
}

impl Engine {
    /// The folder to work in for this Card: its Codebase's, or `repo` as the client named it.
    pub(crate) fn card_folder(&self, card: CardId, repo: &str) -> String {
        self.state.codebase_folder_of(card).unwrap_or(repo).to_string()
    }

    /// The Codebase a Card is built in, when the Factory has several.
    pub fn card_codebase(&self, card: CardId) -> Option<Codebase> {
        let folder = self.state.codebase_folder_of(card)?;
        self.state.codebases.iter().find(|c| c.folder == folder).cloned()
    }

    /// A command that names a Card and a folder works in the Card's Codebase.
    pub(crate) fn in_cards_codebase(&self, mut command: Command) -> Command {
        match &mut command {
            Command::StartSpec { card, repo }
            | Command::StartRun { card, repo, .. }
            | Command::RunChain { card, repo, .. }
            | Command::ResumeRun { card, repo }
            | Command::TeardownRun { card, repo }
            | Command::RestoreVersion { card, repo, .. }
            | Command::PlanCard { card, repo }
            | Command::RunProving { card, repo }
            | Command::OpenPullRequest { card, repo }
            | Command::UpdatePullRequest { card, repo }
            | Command::MergePullRequest { card, repo }
            | Command::FixConflicts { card, repo }
            | Command::MergeLocally { card, repo }
            | Command::SaveToFolder { card, repo, .. } => *repo = self.card_folder(*card, repo),
            _ => {}
        }
        command
    }

    /// `Command::SetCodebases`: the Factory's Codebases, as `Factories` keeps them.
    pub(crate) fn set_codebases(&self, next: &mut BoardState, codebases: Vec<Codebase>) -> Result<Vec<Event>, EngineError> {
        next.card_codebase.retain(|_, f| codebases.iter().any(|c| &c.folder == f));
        next.codebases = codebases;
        Ok(vec![])
    }

    /// `Command::SetCardCodebase`: until the first run starts, a person may say where a Card is built.
    pub(crate) fn set_card_codebase(&self, next: &mut BoardState, card: CardId, folder: &str) -> Result<Vec<Event>, EngineError> {
        if !next.cards.iter().any(|c| c.id == card) {
            return Err(Self::no_card(card));
        }
        if !next.codebases.iter().any(|c| c.folder == folder) {
            return Err(EngineError::Invalid(format!("{folder} is not a Codebase of this Factory. Fix: pick one from the list.")));
        }
        if next.runs.contains_key(&card) {
            return Err(EngineError::Invalid(format!(
                "card #{card} has had its first run, so its Codebase is fixed. Fix: make a new Card for work in the other Codebase."
            )));
        }
        next.card_codebase.insert(card, folder.to_string());
        self.plan_follows_pick(next, card, folder);
        Ok(vec![Event::CardCodebaseSet { card, folder: folder.to_string() }])
    }
}
