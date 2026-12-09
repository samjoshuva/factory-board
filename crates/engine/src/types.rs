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
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct BoardState {
    pub cards: Vec<Card>,
    /// The local mirror of GitHub: connected repo, sync cursor, pending writes, per-issue fields.
    #[serde(default)]
    pub github: GithubSync,
    /// Project files drafted by the connect wizard and waiting for approval.
    #[serde(default)]
    pub pending_configs: Vec<ConfigDraft>,
    /// Agent runs by card: worktree, stored session, spend, progress.
    #[serde(default)]
    pub runs: std::collections::BTreeMap<CardId, RunRecord>,
}

/// Where a card's agent run stands.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RunState {
    #[default]
    Running,
    Completed,
    /// Stopped by the founder; resumes from the stored session.
    Stopped,
    /// Stopped by a cost or turn cap; raise the cap in the project file, then resume.
    CapReached,
    Failed,
    /// The worktree and its private database are gone.
    TornDown,
}

/// Everything the board keeps about a card's agent run.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct RunRecord {
    pub state: RunState,
    /// The card's worktree folder; `None` once torn down.
    pub worktree: Option<String>,
    pub branch: Option<String>,
    /// The card's private test database, named after the card.
    pub database: Option<String>,
    /// Stored so a stopped run resumes where it left off.
    pub session_id: Option<String>,
    pub cost_usd: f64,
    pub turns: u32,
    /// Plain words saying why the run ended, when it did not complete.
    pub reason: Option<String>,
    /// The latest progress lines, oldest first (bounded).
    pub progress: Vec<String>,
}

/// Whether an issue is open or closed. GitHub always decides this.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum IssueState {
    #[default]
    Open,
    Closed,
}

/// The GitHub-side fields of one card, mirrored locally.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct IssueMirror {
    pub state: IssueState,
    /// Labels on the issue, never including the `inbox` transport label.
    pub labels: Vec<String>,
    /// The body as the board shows it (may hold local edits not yet on GitHub).
    pub body: String,
    /// The body as last seen on GitHub; tells us who changed it since.
    pub synced_body: String,
    /// Set when GitHub's body and the board's body both changed. Holds GitHub's version;
    /// the board's body is kept. Never merged automatically.
    pub body_conflict: Option<String>,
}

/// A local write waiting to be sent to GitHub. Sent serially, oldest first.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum Write {
    AddLabel { issue: CardId, label: String },
    RemoveLabel { issue: CardId, label: String },
    SetBody { issue: CardId, body: String },
}

#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct GithubSync {
    /// The connected repo as `owner/name`.
    pub repo: Option<String>,
    /// ETag of the last full issue list, sent back as a conditional request.
    pub etag: Option<String>,
    pub outbox: Vec<Write>,
    pub issues: std::collections::BTreeMap<CardId, IssueMirror>,
}

/// Which body wins when a body conflict is resolved.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum BodyChoice {
    Board,
    GitHub,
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
    /// Connect a repo (`owner/name`) through the existing `gh` login.
    ConnectRepo { repo: String },
    /// One pull: send pending writes, fetch issues if changed, import `inbox` issues, merge.
    Sync,
    /// Edit a card's issue body on the board (sent to GitHub on the next sync).
    SetBody { card: CardId, body: String },
    /// Add a label to a card's issue (sent to GitHub on the next sync).
    AddLabel { card: CardId, label: String },
    /// Settle a flagged body conflict.
    ResolveBodyConflict { card: CardId, keep: BodyChoice },
    /// Connect wizard: draft a project file for a repo. Writes nothing.
    ProposeConfig { repo: String },
    /// Approve the pending draft for a repo: writes the project file into it.
    ApproveConfig { repo: String },
    /// Run a card's agent in its own worktree. `repo` is the local checkout. Blocks until the
    /// run ends; progress arrives as events while it runs (see `Engine::dispatch_with`).
    StartRun { card: CardId, repo: String, prompt: Option<String> },
    /// Continue a stopped run from its stored session, in the same worktree.
    ResumeRun { card: CardId, repo: String },
    /// Remove the card's worktree and its private database.
    TeardownRun { card: CardId, repo: String },
}

/// Everything that happened because of a command.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum Event {
    CardCaptured { card: Card },
    RepoConnected { repo: String },
    /// A card was created from an `inbox` issue.
    IdeaImported { card: Card },
    /// The body changed on both sides; the board's body was kept and GitHub's is held aside.
    BodyConflictFlagged { card: CardId },
    /// A sync finished. `error` is set if sending writes stopped early; the rest stay queued.
    Synced { imported: usize, pending_writes: usize, error: Option<String> },
    ConfigProposed { draft: ConfigDraft },
    ConfigApproved { repo: String, path: String },
    RunStarted { card: CardId, worktree: String, database: String, resumed: bool },
    /// One live line of the agent's progress.
    RunProgress { card: CardId, text: String },
    /// The run ended. `reason` is set unless it completed.
    RunEnded { card: CardId, state: RunState, reason: Option<String> },
    RunTornDown { card: CardId },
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
