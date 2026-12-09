use serde::{Deserialize, Serialize};

/// A card is the board's view of one GitHub issue; its id is the issue number.
pub type CardId = u64;

/// The column a card is in. Resting: Inbox, Ready, Review. Working: Planning, Building,
/// Proving. Terminal: Shipped.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Phase {
    Inbox,
    Planning,
    Ready,
    Building,
    Proving,
    Review,
    Shipped,
}

/// A card's condition inside its phase.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Status {
    #[default]
    Idle,
    Running,
    NeedsYou,
    Failed,
    Blocked,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Card {
    pub id: CardId,
    pub title: String,
    pub phase: Phase,
    #[serde(default)]
    pub status: Status,
    /// Unix seconds, from the injected clock.
    pub created_at: u64,
}

/// The whole board as the UI sees it. Serialisable so the shell can pass it through unchanged.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct BoardState {
    pub cards: Vec<Card>,
    /// Project files drafted by the connect wizard and waiting for approval.
    #[serde(default)]
    pub pending_configs: Vec<ConfigDraft>,
}

/// A drafted project file. Nothing is written to the repo until it is approved.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ConfigDraft {
    pub repo: String,
    pub text: String,
    /// Plain-language remarks on what was assumed, added or skipped.
    pub notes: Vec<String>,
}

/// The queue on the Morning review screen. Each card is in at most one group; blocked
/// cards and cards that are idle outside Inbox and Ready are not in the queue.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct MorningReview {
    pub needs_you: Vec<Card>,
    pub failed: Vec<Card>,
    pub inbox_ideas: Vec<Card>,
    pub ready: Vec<Card>,
    pub running: Vec<Card>,
}

/// Everything a client can ask the engine to do.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum Command {
    /// Capture a thought as an Idea card (creates the GitHub issue).
    CaptureIdea { title: String },
    /// Connect wizard: draft a project file for a repo. Writes nothing.
    ProposeConfig { repo: String },
    /// Approve the pending draft for a repo: writes the project file into it.
    ApproveConfig { repo: String },
}

/// Everything that happened because of a command.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum Event {
    CardCaptured { card: Card },
    ConfigProposed { draft: ConfigDraft },
    ConfigApproved { repo: String, path: String },
}

#[derive(Debug, thiserror::Error, PartialEq, Eq)]
pub enum EngineError {
    #[error("{0}")]
    Invalid(String),
    #[error("github: {0}")]
    GitHub(String),
    #[error("store: {0}")]
    Store(String),
    #[error("agent: {0}")]
    Agent(String),
    #[error("proof folder: {0}")]
    Proof(String),
}
