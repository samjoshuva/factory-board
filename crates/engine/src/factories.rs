//! Factories: the seam above one [`Engine`]. It lists the Factories, says which is open, and
//! holds the open Factory's `Engine`. Each Factory keeps its own board, saved on its own through
//! the [`FactoryStore`] port (`docs/adr/0016`).

use std::sync::Arc;

use serde::{Deserialize, Serialize};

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

/// One Factory as listed.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FactorySummary {
    pub id: String,
    pub name: String,
    #[serde(default)]
    pub description: String,
    #[serde(default)]
    pub codebases: Vec<Codebase>,
}

/// What `Factories` saves apart from each Factory's board: which ones exist and which is open.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct FactoryIndex {
    pub factories: Vec<FactorySummary>,
    pub open: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum FactoryCommand {
    /// Make another Factory the open one.
    OpenFactory { id: String },
    /// Add a Codebase to the open Factory. Refused when its folder is already one.
    AddCodebase { codebase: Codebase },
    /// A command for the open Factory's board.
    Board(Command),
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum FactoryEvent {
    FactoryOpened { id: String },
    CodebaseAdded { folder: String },
    Board(Vec<Event>),
}

pub struct Factories {
    ports: Ports,
    store: Arc<dyn FactoryStore>,
    index: FactoryIndex,
    engine: Engine,
}

/// The id the first Factory gets, whether it is new or made from an old board.
const FIRST: &str = "factory-1";

impl Factories {
    /// Load the index, or make it. With none saved, a board saved before Factories (read once,
    /// never changed) becomes one Factory with one Codebase; with no board either, one empty Factory.
    pub fn new(ports: Ports, store: Arc<dyn FactoryStore>) -> Result<Self, EngineError> {
        let (index, fresh) = match store.load_index()? {
            Some(index) => (index, None),
            None => {
                let old = store.load_legacy()?.unwrap_or_default();
                (index_for(&old), Some(old))
            }
        };
        let open = index.open.clone();
        let mut engine_ports = ports.clone();
        engine_ports.store = store.board(&open);
        if let Some(old) = fresh {
            // The Factory's own board starts as the old one; the old file stays as it was.
            engine_ports.store.save(&old)?;
            store.save_index(&index)?;
        }
        let engine = Engine::new(engine_ports)?;
        let mut this = Self { ports, store, index, engine };
        this.tell_the_board_its_codebases()?;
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

    pub fn list(&self) -> &[FactorySummary] {
        &self.index.factories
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
            FactoryCommand::Board(command) => Ok(vec![FactoryEvent::Board(self.engine.dispatch(command)?)]),
            FactoryCommand::OpenFactory { id } => {
                if !self.index.factories.iter().any(|f| f.id == id) {
                    return Err(EngineError::Invalid(format!("There is no Factory {id}. Fix: pick one from the list.")));
                }
                if id != self.index.open {
                    let mut ports = self.ports.clone();
                    ports.store = self.store.board(&id);
                    self.engine = Engine::new(ports)?;
                    self.index.open = id.clone();
                    self.store.save_index(&self.index)?;
                    self.tell_the_board_its_codebases()?;
                }
                Ok(vec![FactoryEvent::FactoryOpened { id }])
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

fn index_for(old: &BoardState) -> FactoryIndex {
    let codebases: Vec<Codebase> = old
        .project
        .iter()
        .map(|p| Codebase { name: folder_name(&p.folder), folder: p.folder.clone(), git: p.git, owns: String::new() })
        .collect();
    let name = codebases.first().map(|c| c.name.clone()).unwrap_or_else(|| "Factory".to_string());
    FactoryIndex {
        factories: vec![FactorySummary { id: FIRST.into(), name, description: String::new(), codebases }],
        open: FIRST.into(),
    }
}

fn folder_name(folder: &str) -> String {
    folder.trim_end_matches('/').rsplit('/').next().filter(|n| !n.is_empty()).unwrap_or(folder).to_string()
}
