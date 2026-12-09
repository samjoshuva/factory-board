//! Adapter traits the engine depends on. Real implementations live in the shell
//! (or later crates); `fakes` holds the in-memory ones used by tests.

use crate::gates::{Gate, GatePolicy};
use crate::{BoardState, CardId, EngineError, IssueState};

/// Starts the local agent command for one card and reports how it ended. Synchronous, but
/// streaming: the runner calls `sink` for every message as it happens. The sink answers
/// `true` to carry on and `false` to stop the run (a cap was reached); the runner then ends
/// the child cleanly and returns. Cost and turn caps are also handed to the real command.
pub trait AgentRunner: Send + Sync {
    fn run(
        &self,
        request: &RunRequest,
        sink: &mut dyn FnMut(AgentMessage) -> bool,
    ) -> Result<RunResult, EngineError>;

    /// The pre-run canary: put the harmless test action through the same guard the run will
    /// use, with the same policy. Returns true when it was denied. Anything else (allowed,
    /// guard missing or broken) is an error or false, and the run must not start.
    fn gate_canary(&self, request: &RunRequest) -> Result<bool, EngineError>;
}

#[derive(Debug, Clone, PartialEq)]
pub struct RunRequest {
    pub card: CardId,
    pub prompt: String,
    /// The card's worktree. The agent works only here.
    pub cwd: String,
    /// Session to continue, when resuming a stopped run.
    pub resume_session: Option<String>,
    pub model: Option<String>,
    /// Turns this call may still use (cap minus turns already used).
    pub max_turns: Option<u32>,
    /// Dollars this call may still spend (cap minus spend so far).
    pub max_budget_usd: Option<f64>,
    /// Use an API key instead of the local login (the project's fallback switch).
    pub use_api_key: bool,
    /// Names of the environment variables the agent may see.
    pub allowed_env: Vec<String>,
    /// Extra variables for this card, such as its private database name.
    pub env: Vec<(String, String)>,
    /// What the guard enforces for this run: gates, the card's database and branch, and the
    /// founder's decisions so far.
    pub gate: GatePolicy,
}

/// Something the agent did, as it happens.
#[derive(Debug, Clone, PartialEq)]
pub enum AgentMessage {
    /// The session id, to store so the run can resume.
    Session { id: String },
    /// A plain-language line of progress.
    Progress { text: String },
    /// Running totals. `cost_usd` is the whole session's spend; `turns` counts this call.
    Usage { cost_usd: f64, turns: u32 },
    /// The guard blocked an action. `gate` is `None` when the guard itself failed or the
    /// agent's own settings were involved. When `approvable` is true the sink should answer
    /// stop: the run waits for the founder.
    GateBlocked { gate: Option<Gate>, action: String, reason: String, approvable: bool },
    /// A planning run's plan: Proof kinds and PR grouping, as the planning agent wrote it.
    Plan(crate::PlanDraft),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RunOutcome {
    Completed,
    Failed { reason: String },
    /// Ended early: by the founder, or because the sink said stop.
    Stopped,
    /// The command itself hit the turn or budget limit it was given.
    HitTurnCap,
    HitCostCap,
}

#[derive(Debug, Clone, PartialEq)]
pub struct RunResult {
    pub outcome: RunOutcome,
    pub session_id: Option<String>,
    pub cost_usd: f64,
    pub turns: u32,
}

/// A card's own git worktree, with setup and teardown commands run inside it. Real
/// implementation shells out to `git` and `sh`; the fake simulates both.
pub trait Worktrees: Send + Sync {
    /// Create a worktree on a new branch off `base_branch` for the card.
    fn create(&self, repo: &str, card: CardId, base_branch: &str) -> Result<WorktreeInfo, EngineError>;
    /// Run a shell command inside the worktree. Fails with a plain message naming the output.
    fn run_command(&self, worktree: &str, command: &str, env: &[(String, String)]) -> Result<(), EngineError>;
    /// Remove the worktree folder (not the branch).
    fn remove(&self, repo: &str, worktree: &str) -> Result<(), EngineError>;
    /// Files changed on the card's branch since it left `base_branch` (committed or not),
    /// relative to the worktree root.
    fn changed_files(&self, worktree: &str, base_branch: &str) -> Result<Vec<String>, EngineError>;
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WorktreeInfo {
    pub path: String,
    pub branch: String,
}

/// Shown when `gh` has no login. Both the real adapter and the fake use it.
pub const NOT_SIGNED_IN: &str =
    "GitHub CLI is not signed in. Run `gh auth login` in a terminal, then connect again.";

/// One issue as GitHub reports it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RemoteIssue {
    pub number: CardId,
    /// GitHub's database id (not the issue number).
    pub id: u64,
    /// Parent issue number, if this is a sub-issue.
    pub parent: Option<CardId>,
    /// Issue numbers of the issues blocking this one (open or closed).
    pub blocked_by: Vec<CardId>,
    pub title: String,
    pub body: String,
    pub labels: Vec<String>,
    pub state: IssueState,
}

/// Answer to a conditional list request.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum IssueList {
    /// The ETag still matches; nothing changed.
    NotModified,
    Modified { etag: Option<String>, issues: Vec<RemoteIssue> },
}

/// The GitHub client. Issues are the source of truth for cards. It uses the existing `gh`
/// login, so there is no token to hold. After `connect`, calls act on that repo.
pub trait GitHub: Send + Sync {
    /// Check `gh` is signed in and the repo is reachable, then target it.
    /// Fails with a plain message (see [`NOT_SIGNED_IN`]) when there is no login.
    fn connect(&self, repo: &str) -> Result<(), EngineError>;
    /// Create an issue and return its number.
    fn create_issue(&self, title: &str) -> Result<CardId, EngineError>;
    /// List issues (open and closed, no pull requests). Sends `etag` as a conditional request.
    fn list_issues(&self, etag: Option<&str>) -> Result<IssueList, EngineError>;
    fn add_label(&self, issue: CardId, label: &str) -> Result<(), EngineError>;
    fn remove_label(&self, issue: CardId, label: &str) -> Result<(), EngineError>;
    fn set_body(&self, issue: CardId, body: &str) -> Result<(), EngineError>;
    /// Add a sub-issue to `parent`. GitHub takes the child's database id, not its number.
    fn add_sub_issue(&self, parent: CardId, child_id: u64) -> Result<(), EngineError>;
    /// Mark `issue` as blocked by another issue, given by database id.
    fn add_blocked_by(&self, issue: CardId, blocker_id: u64) -> Result<(), EngineError>;
}

/// Read and write files in a connected repo (the project file, scripts, CI config, rules
/// files). Paths are relative to the repo root.
pub trait RepoFiles: Send + Sync {
    fn exists(&self, repo: &str, path: &str) -> Result<bool, EngineError>;
    fn read(&self, repo: &str, path: &str) -> Result<Option<String>, EngineError>;
    /// File names directly inside a folder; empty when the folder is missing.
    fn list(&self, repo: &str, dir: &str) -> Result<Vec<String>, EngineError>;
    fn write(&self, repo: &str, path: &str, text: &str) -> Result<(), EngineError>;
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
