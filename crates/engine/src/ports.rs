//! Adapter traits the engine depends on. Real implementations live in the shell
//! (or later crates); `fakes` holds the in-memory ones used by tests.

use crate::{BoardState, CardId, EngineError};

/// Starts the local agent command for one card and reports how it ended.
pub trait AgentRunner: Send + Sync {
    fn run(&self, request: &RunRequest) -> Result<RunOutcome, EngineError>;
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RunRequest {
    pub card: CardId,
    pub skill: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RunOutcome {
    Completed,
    Failed { reason: String },
}

/// The GitHub client. Issues are the source of truth for cards.
pub trait GitHub: Send + Sync {
    /// Create an issue and return its number.
    fn create_issue(&self, title: &str) -> Result<CardId, EngineError>;
}

/// Durable board state.
pub trait Store: Send + Sync {
    fn load(&self) -> Result<BoardState, EngineError>;
    fn save(&self, state: &BoardState) -> Result<(), EngineError>;
}

/// Time source, so tests are deterministic.
pub trait Clock: Send + Sync {
    fn now_unix(&self) -> u64;
}

/// Where proof artefacts (screenshots, metrics) for a card are kept.
pub trait ProofFolder: Send + Sync {
    fn write(&self, card: CardId, name: &str, bytes: &[u8]) -> Result<(), EngineError>;
    fn list(&self, card: CardId) -> Result<Vec<String>, EngineError>;
}
