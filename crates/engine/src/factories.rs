//! Factories: the seam above one [`Engine`]. It lists the Factories, says which is open, and
//! holds the open Factory's `Engine`. Each Factory keeps its own board, saved on its own through
//! the [`FactoryStore`] port (`docs/adr/0016`).

use std::sync::Arc;

use serde::{Deserialize, Serialize};

use crate::factory_file::{self, FactoryFile};

mod bundle;
mod draft_words;
mod new_factory;
mod owns;
pub use bundle::BundleImportView;
pub use draft_words::FactorySetupJob;
pub use new_factory::{DraftCodebase, DraftFile, DraftHome, DraftSetupView, DraftStart, DraftStep, DraftView, FactoryDraft};
use crate::ports::FactoryStore;
use crate::{BoardState, Command, Engine, EngineError, Event, Ports};

/// A folder a Factory builds in. Git or not.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Codebase {
    /// Shown name; for a board that loaded from before Factories, the folder's name.
    pub name: String,
    pub folder: String,
    pub git: bool,
    /// One sentence on what it owns. Empty until a person or a draft says.
    #[serde(default)]
    pub owns: String,
}

/// Where a Factory's files were published on GitHub, when its home is a repo. The Factory works
/// from the local files whether or not this went through.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct HomeRepo {
    /// `owner/name`.
    pub repo: String,
    /// The pull request that carries the Factory's files, for an existing repo.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pull_request: Option<String>,
    /// Why publishing did not finish, in plain words.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub problem: Option<String>,
}

/// One Factory as listed.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FactorySummary {
    pub id: String,
    pub name: String,
    #[serde(default)]
    pub description: String,
    #[serde(default)]
    pub codebases: Vec<Codebase>,
    /// The folder holding `.factory/`. Unset: the first Codebase's folder, so a board made
    /// before Factories keeps its files where they are.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub home: Option<String>,
    /// The GitHub repo the home was published to, when it is one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub home_repo: Option<HomeRepo>,
}

/// What `Factories` saves apart from each Factory's board: which ones exist and which is open.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct FactoryIndex {
    pub factories: Vec<FactorySummary>,
    pub open: String,
    /// The new Factory being made, kept until Create or Discard. Nothing of it is written elsewhere.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub draft: Option<FactoryDraft>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum FactoryCommand {
    /// Make another Factory the open one.
    OpenFactory { id: String },
    /// Take a Factory off the app: its board, its cards and its proof stored by the app. Its
    /// folders, repos, branches, pull requests and the Tasks or issues it was reading are not
    /// touched. The last Factory cannot be removed. Removing the open one opens the first left.
    RemoveFactory { id: String },
    /// Add a Codebase to the open Factory. Refused when its folder is already one.
    AddCodebase { codebase: Codebase },
    /// Say where the open Factory's files live. Writes nothing.
    SetFactoryHome { folder: String },
    /// Write the open Factory's `.factory/factory.toml`, and take its name, description and
    /// Codebases from it.
    SaveFactoryFile { file: FactoryFile },
    /// A command for the open Factory's board.
    Board(Command),
    /// Begin a new Factory. Replaces any draft. Writes nothing.
    StartDraft { start: DraftStart },
    /// Go to a step of the new-factory flow. A step needs every step before it done.
    GoToStep { step: DraftStep },
    SetDraftHome { home: DraftHome },
    SetDraftFactory { name: String, description: String },
    /// The draft's Codebases, all of them. Each has a folder and a sentence on what it owns.
    SetDraftCodebases { codebases: Vec<DraftCodebase> },
    ChooseDraftTemplate { template: String },
    /// Say how you work in your own words, or what is wrong with the draft: the drafting agent
    /// reads every Codebase and drafts the Blueprint, the Orchestrator's instructions and a
    /// Codebase file for each Codebase that has none. Runs the agent inside the call; the shell
    /// uses [`Factories::start_draft_setup`] and [`Factories::finish_draft_setup`] instead, so
    /// that nothing is held while it works.
    DraftFactorySetup { words: String },
    ChooseDraftSource { source: crate::SourceChoice },
    /// Have an agent read these Codebases (every one without a sentence when none are named) and
    /// draft what each owns. Waits for it; the shell runs it as a job instead
    /// ([`Factories::prepare_owns`]).
    DraftOwns { names: Vec<String> },
    /// The GitHub repo of each Codebase (by name) and an optional repo that holds only issues:
    /// what the GitHub issues Source reads. Writes nothing.
    SetDraftGithubRepos { codebase_repos: std::collections::BTreeMap<String, String>, issues_repo: Option<String> },
    /// Choose one dpaperwork Project as the Source. The token is checked now and kept in memory
    /// until Create, which stores it in the keychain; it is never saved with the draft.
    ConnectDraftDpaperwork { address: String, token: crate::Secret, project_id: String, project_name: String },
    /// Read every file and command the draft would write, and note what each file holds now.
    ReviewDraft,
    /// The only command that writes: the files, then the Factory, opened.
    CreateFactory,
    DiscardDraft,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum FactoryEvent {
    FactoryOpened { id: String },
    FactoryRemoved { id: String },
    CodebaseAdded { folder: String },
    FactoryHomeSet { folder: String },
    FactoryFileSaved { id: String },
    Board(Vec<Event>),
    DraftChanged { step: DraftStep },
    DraftDiscarded,
    /// Sentences were drafted for these Codebases; these could not be, each with why.
    OwnsDrafted { drafted: Vec<String>, failed: Vec<(String, String)> },
    FactoryCreated { id: String },
    /// The home's files are on GitHub: the first commit of a new repo, or a pull request.
    HomePublished { repo: String, pull_request: Option<String> },
    /// Publishing to GitHub did not finish. The Factory exists and works from the local files.
    HomePublishFailed { reason: String },
}

pub struct Factories {
    ports: Ports,
    store: Arc<dyn FactoryStore>,
    index: FactoryIndex,
    engine: Engine,
    /// The dpaperwork token typed into the draft. Not saved: a reload asks for it again.
    draft_token: Option<crate::Secret>,
}

/// The id the first Factory gets, whether it is new or made from an old board.
pub const FIRST_FACTORY_ID: &str = "factory-1";

impl Factories {
    /// Load the index, or make it. With none saved, a board saved before Factories (read once,
    /// never changed) becomes one Factory with one Codebase; with no board either, one empty Factory.
    pub fn new(mut ports: Ports, store: Arc<dyn FactoryStore>) -> Result<Self, EngineError> {
        ports.repo = Arc::new(crate::old_names::OldNames(ports.repo.clone()));
        let (index, fresh) = match store.load_index()? {
            Some(index) => (index, None),
            None => {
                let old = store.load_legacy()?.unwrap_or_default();
                (index_for(&old), Some(old))
            }
        };
        let open = index.open.clone();
        let engine_ports = ports_for(&ports, store.as_ref(), &open);
        if let Some(old) = fresh {
            // The Factory's own board starts as the old one; the old file stays as it was.
            engine_ports.store.save(&old)?;
            store.save_index(&index)?;
        }
        let mut engine = Engine::new(engine_ports)?;
        engine.set_factory_home(index.factories.iter().find(|f| f.id == open).and_then(|f| f.home.clone()));
        let mut this = Self { ports, store, index, engine, draft_token: None };
        this.tell_the_board_its_codebases()?;
        this.recover_draft_setup()?;
        Ok(this)
    }

    /// The board is told the open Factory's Codebases whenever they are not the ones it holds.
    fn tell_the_board_its_codebases(&mut self) -> Result<(), EngineError> {
        let codebases = self.index.factories.iter().find(|f| f.id == self.index.open).map(|f| f.codebases.clone()).unwrap_or_default();
        if self.engine.state().codebases != codebases {
            self.engine.dispatch(Command::SetCodebases { codebases })?;
        }
        Ok(())
    }

    /// The repos that could be the new Factory's home, each marked usable or not with the reason.
    /// Read-only: nothing is made on GitHub. Fails when signed out, in the existing words.
    pub fn home_repo_choices(&self, query: Option<&str>) -> Result<Vec<crate::RepoChoice>, EngineError> {
        crate::repos::repo_choices(self.ports.github.as_ref(), query)
    }

    pub fn list(&self) -> &[FactorySummary] {
        &self.index.factories
    }

    /// Where the open Factory's files live: its home, else its first Codebase's folder.
    pub fn home(&self) -> Option<String> {
        let open = self.summary(&self.index.open)?;
        open.home.clone().or_else(|| open.codebases.first().map(|c| c.folder.clone()))
    }

    /// The open Factory's file, or none when it has not got one. A file that cannot be read is
    /// an error that names the line and the fix.
    pub fn factory_file(&self) -> Result<Option<FactoryFile>, EngineError> {
        let Some(home) = self.home() else { return Ok(None) };
        match self.ports.repo.read(&home, factory_file::FACTORY_FILE)? {
            Some(text) => factory_file::parse(&text).map(Some).map_err(EngineError::Invalid),
            None => Ok(None),
        }
    }

    /// The ports one Factory's engine uses: the shared adapters, with its own saved board and
    /// its own proof folder, so Card numbers that repeat in another Factory do not meet.
    fn ports_of(&self, id: &str) -> Ports {
        ports_for(&self.ports, self.store.as_ref(), id)
    }

    fn summary(&self, id: &str) -> Option<&FactorySummary> {
        self.index.factories.iter().find(|f| f.id == id)
    }

    fn summary_mut(&mut self, id: &str) -> &mut FactorySummary {
        self.index.factories.iter_mut().find(|f| f.id == id).expect("the open Factory is listed")
    }

    fn take_from_file(&mut self, file: &FactoryFile) {
        let codebases: Vec<Codebase> = file
            .codebases
            .iter()
            .map(|c| Codebase {
                name: c.name.clone(),
                folder: c.folder.clone(),
                git: self.ports.folders.is_git_repo(&c.folder).unwrap_or(false),
                owns: c.owns.clone(),
            })
            .collect();
        let open = self.index.open.clone();
        let s = self.summary_mut(&open);
        s.name = file.name.clone();
        s.description = file.description.clone();
        s.codebases = codebases;
    }

    pub fn open_id(&self) -> &str {
        &self.index.open
    }

    /// The open Factory's engine, for reads.
    pub fn engine(&self) -> &Engine {
        &self.engine
    }

    /// The open Factory's engine. The shell reaches it as it reached the one engine before.
    pub fn engine_mut(&mut self) -> &mut Engine {
        &mut self.engine
    }

    pub fn dispatch(&mut self, command: FactoryCommand) -> Result<Vec<FactoryEvent>, EngineError> {
        match command {
            command @ (FactoryCommand::StartDraft { .. }
            | FactoryCommand::GoToStep { .. }
            | FactoryCommand::SetDraftHome { .. }
            | FactoryCommand::SetDraftFactory { .. }
            | FactoryCommand::SetDraftCodebases { .. }
            | FactoryCommand::ChooseDraftTemplate { .. }
            | FactoryCommand::DraftFactorySetup { .. }
            | FactoryCommand::ChooseDraftSource { .. }
            | FactoryCommand::DraftOwns { .. }
            | FactoryCommand::SetDraftGithubRepos { .. }
            | FactoryCommand::ConnectDraftDpaperwork { .. }
            | FactoryCommand::ReviewDraft
            | FactoryCommand::CreateFactory
            | FactoryCommand::DiscardDraft) => self.dispatch_draft(command),
            FactoryCommand::Board(command) => Ok(vec![FactoryEvent::Board(self.engine.dispatch(command)?)]),
            FactoryCommand::SetFactoryHome { folder } => {
                if folder.trim().is_empty() {
                    return Err(EngineError::Invalid("the home folder is empty. Fix: pick the folder that holds the Factory's files.".into()));
                }
                let open = self.index.open.clone();
                self.summary_mut(&open).home = Some(folder.clone());
                self.store.save_index(&self.index)?;
                self.engine.set_factory_home(Some(folder.clone()));
                Ok(vec![FactoryEvent::FactoryHomeSet { folder }])
            }
            FactoryCommand::SaveFactoryFile { file } => {
                let text = factory_file::render(&file).map_err(EngineError::Invalid)?;
                let home = self.home().ok_or_else(|| {
                    EngineError::Invalid("this Factory has no home folder yet. Fix: set one before saving its file.".into())
                })?;
                self.ports.repo.write(&home, factory_file::FACTORY_FILE, &text)?;
                self.take_from_file(&file);
                self.store.save_index(&self.index)?;
                self.tell_the_board_its_codebases()?;
                Ok(vec![FactoryEvent::FactoryFileSaved { id: self.index.open.clone() }])
            }
            FactoryCommand::OpenFactory { id } => {
                if !self.index.factories.iter().any(|f| f.id == id) {
                    return Err(EngineError::Invalid(format!("There is no Factory {id}. Fix: pick one from the list.")));
                }
                if id != self.index.open {
                    self.engine = Engine::new(self.ports_of(&id))?;
                    self.engine.set_factory_home(self.summary(&id).and_then(|f| f.home.clone()));
                    self.index.open = id.clone();
                    self.store.save_index(&self.index)?;
                    self.tell_the_board_its_codebases()?;
                }
                Ok(vec![FactoryEvent::FactoryOpened { id }])
            }
            FactoryCommand::RemoveFactory { id } => {
                let Some(at) = self.index.factories.iter().position(|f| f.id == id) else {
                    return Err(EngineError::Invalid(format!("There is no Factory {id}. Fix: pick one from the list.")));
                };
                if self.index.factories.len() == 1 {
                    return Err(EngineError::Invalid("This is the only Factory. Fix: make another one first, then remove this one.".into()));
                }
                let was_open = id == self.index.open;
                let mut next = self.index.clone();
                next.factories.remove(at);
                if was_open {
                    next.open = next.factories[0].id.clone();
                }
                // Open the next board before anything is deleted, so a board that will not open
                // leaves everything as it was.
                let engine = if was_open { Some(Engine::new(self.ports_of(&next.open))?) } else { None };
                self.store.save_index(&next)?;
                self.index = next;
                if let Some(mut engine) = engine {
                    engine.set_factory_home(self.summary(&self.index.open).and_then(|f| f.home.clone()));
                    self.engine = engine;
                    self.tell_the_board_its_codebases()?;
                }
                // The index no longer names it, so a failure here leaves only a folder nothing reads.
                let _ = self.store.remove(&id);
                Ok(vec![FactoryEvent::FactoryRemoved { id }])
            }
            FactoryCommand::AddCodebase { codebase } => {
                let open = self.index.open.clone();
                let Some(factory) = self.index.factories.iter_mut().find(|f| f.id == open) else {
                    return Err(EngineError::Invalid("there is no open Factory. Fix: open one first.".into()));
                };
                if factory.codebases.iter().any(|c| c.folder == codebase.folder) {
                    return Err(EngineError::Invalid(format!("{} is already a Codebase of this Factory.", codebase.folder)));
                }
                let folder = codebase.folder.clone();
                factory.codebases.push(codebase);
                self.store.save_index(&self.index)?;
                self.tell_the_board_its_codebases()?;
                Ok(vec![FactoryEvent::CodebaseAdded { folder }])
            }
        }
    }
}

fn ports_for(ports: &Ports, store: &dyn FactoryStore, id: &str) -> Ports {
    let mut out = ports.clone();
    out.store = store.board(id);
    if let Some(proof) = store.proof(id) {
        out.proof = proof;
    }
    out
}

fn index_for(old: &BoardState) -> FactoryIndex {
    let codebases: Vec<Codebase> = old
        .project
        .iter()
        .map(|p| Codebase { name: folder_name(&p.folder), folder: p.folder.clone(), git: p.git, owns: String::new() })
        .collect();
    let name = codebases.first().map(|c| c.name.clone()).unwrap_or_else(|| "Factory".to_string());
    FactoryIndex {
        factories: vec![FactorySummary { id: FIRST_FACTORY_ID.into(), name, description: String::new(), codebases, home: None, home_repo: None }],
        open: FIRST_FACTORY_ID.into(),
        draft: None,
    }
}

fn folder_name(folder: &str) -> String {
    folder.trim_end_matches('/').rsplit('/').next().filter(|n| !n.is_empty()).unwrap_or(folder).to_string()
}
