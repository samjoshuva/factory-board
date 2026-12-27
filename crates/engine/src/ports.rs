//! Adapter traits the engine depends on. Real implementations live in the shell
//! (or later crates); `fakes` holds the in-memory ones used by tests.

use serde::{Deserialize, Serialize};

use crate::config::MergeMethod;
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

    /// Whether the agent can open an image file with its read tool under the read-only guard. The
    /// criteria judge answers `cannot_tell` for an image it cannot open.
    fn can_read_images(&self) -> bool {
        true
    }

    /// A card's build run is about to begin: from here to [`Self::finished`] a Stop for it has to
    /// be honoured, also while there is no agent process yet.
    fn starting(&self, _card: CardId) {}

    /// The card's build run is over, however it ended.
    fn finished(&self, _card: CardId) {}

    /// Free what was kept for a card between runs, such as its sandbox. Called when the card is
    /// torn down.
    fn release(&self, _card: CardId) {}

    /// The agents this runner can start, with the models it suggests for each. Cheap.
    fn agents(&self) -> Vec<AgentInfo>;

    /// Whether `agent` is installed and signed in here. May ask the agent's command.
    fn agent_status(&self, agent: &str) -> AgentStatus;

    /// Names of coding agents that are on this computer but have no adapter yet (ADR 0017), so
    /// setup can say they were found. Cheap: looks for the program, starts nothing.
    fn found_without_adapter(&self) -> Vec<String> {
        vec![]
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AgentInfo {
    pub id: String,
    pub name: String,
    pub models: Vec<String>,
    /// Effort levels it takes, lowest first. Empty: it has no such setting.
    pub efforts: Vec<crate::Effort>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct AgentStatus {
    pub installed: bool,
    pub signed_in: bool,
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
    /// `None`: the agent's own default.
    pub effort: Option<crate::Effort>,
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
    /// The board tools this run is offered. Empty: none, and the runner starts no server for them.
    pub tools: Vec<crate::Tool>,
    /// Run the agent in a Docker Sandbox (ADR 0012). The runner works on a copy of `cwd` and
    /// brings the commits back; if it cannot sandbox the run, the run does not start.
    pub sandbox: bool,
    /// A sandboxed run's copy of the repo has nothing installed: the project's setup commands, to
    /// run in there once before the agent. Empty for a run on the host.
    pub setup: Vec<String>,
    /// A run that only reads and answers (the judge, scorer, reviewer and the Orchestrator): the
    /// agent is started without skills, slash commands or the parts of its prompt that change
    /// from run to run, so each run starts from a small, cacheable prompt.
    pub lean: bool,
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
    /// A Retro run's report and proposals, as the Retro agent wrote them.
    Retro(crate::RetroDraft),
    /// A setup run's drafted files and its words on them.
    Setup(crate::SetupAnswer),
    /// A checklist scoring run's verdict on each item.
    Scores(Vec<crate::ItemScore>),
    /// A criteria judge run's verdict on each criterion it was given.
    Verdicts(Vec<crate::CriterionJudgement>),
    /// A done check's answer.
    Done(crate::done_check::DoneAnswer),
    /// A reviewer's `factory-review` block, or why the block it wrote cannot be read. The last
    /// one wins, so a broken answer after a pass cancels it.
    Review(Result<crate::ReviewAnswer, String>),
    /// The agent called a board tool. The sink leaves the answer in `reply` before returning.
    ToolCall { tool: String, input: String, reply: crate::ReplySlot },
    /// The agent would not run the model the request asked for (or its default). The run fails
    /// as usual; this only says why.
    ModelRejected,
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
    /// The account's usage limit stopped it. Nothing is wrong with the work: it goes on once the
    /// limit resets.
    UsageLimit(UsageLimit),
}

impl RunOutcome {
    pub(crate) fn usage_limit(&self) -> Option<UsageLimit> {
        match self {
            Self::UsageLimit(limit) => Some(*limit),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct UsageLimit {
    /// When it resets (Unix seconds), if the agent said.
    pub resets_at: Option<u64>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct RunResult {
    pub outcome: RunOutcome,
    pub session_id: Option<String>,
    pub cost_usd: f64,
    pub turns: u32,
    /// The agent's closing words, in full, when it ended with any.
    pub said: Option<String>,
}

/// The environment of one project command. The adapter starts from an empty environment, copies
/// the `inherit` names from the board's own, then sets `vars`. Nothing else reaches the command.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct CommandEnv {
    pub inherit: Vec<String>,
    pub vars: Vec<(String, String)>,
    /// What the command may touch; `None` runs it unsandboxed. Ask [`CommandEnv::sandbox_for`].
    pub sandbox: Option<Sandbox>,
    /// How long the command may run before it and everything it started is stopped, answered
    /// with [`EngineError::TimedOut`]. `None`: no limit.
    pub time_limit: Option<std::time::Duration>,
}

impl CommandEnv {
    /// The sandbox `command` runs in, unless the project file names it as one that cannot.
    pub fn sandbox_for(&self, command: &str) -> Option<&Sandbox> {
        self.sandbox.as_ref().filter(|s| !s.unsandboxed.iter().any(|c| c == command))
    }
}

/// The limits of one sandboxed command. It may write its own folder, a temporary folder of its
/// own and `write`; it reaches localhost and `domains`; it reads anything but `deny_read`. A
/// leading `~` is the user's home. If the adapter cannot enforce this, the command does not run.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Sandbox {
    pub domains: Vec<String>,
    pub write: Vec<String>,
    pub unix_sockets: Vec<String>,
    pub deny_read: Vec<String>,
    pub unsandboxed: Vec<String>,
}

/// A card's own git worktree, with setup and teardown commands run inside it. Real
/// implementation shells out to `git` and `sh`; the fake simulates both.
pub trait Worktrees: Send + Sync {
    /// Create a worktree on a new branch off `base_branch` for the card.
    /// `name` is the card's number as people see it (`12`, `L-3`): the branch is `factory/card-{name}`.
    fn create(&self, repo: &str, card: CardId, name: &str, base_branch: &str) -> Result<WorktreeInfo, EngineError>;
    /// Run a shell command inside the worktree. Fails with a plain message naming the output.
    fn run_command(&self, worktree: &str, command: &str, env: &CommandEnv) -> Result<(), EngineError>;
    /// Remove the worktree folder (not the branch).
    fn remove(&self, repo: &str, worktree: &str) -> Result<(), EngineError>;
    /// Files changed on the card's branch since it left `base_branch` (committed or not),
    /// relative to the worktree root.
    fn changed_files(&self, worktree: &str, base_branch: &str) -> Result<Vec<String>, EngineError>;
    /// The patch of what the card's branch commits since it left `base_branch`: the change the
    /// reviewer reads. Every file is shown as text, whatever the branch's own git settings say.
    fn diff(&self, worktree: &str, base_branch: &str) -> Result<String, EngineError>;
    /// Run a Check or proof command inside the worktree and capture what it printed. Unlike
    /// [`Worktrees::run_command`], a non-zero exit is an answer, not an error: `Err` means the
    /// command could not be started at all.
    fn run_check(&self, worktree: &str, command: &str, env: &CommandEnv) -> Result<CommandOutput, EngineError>;
    /// Run a command against the base branch's code with `overlay` (files of the card's
    /// worktree, relative paths) copied on top. This is how a failing-first test is proved: the
    /// card's new test, run without the card's change. Never changes the card's worktree.
    /// Run `command` in a throwaway checkout of `base_branch` with nothing carried over from the
    /// card's worktree (no overlaid files, no installed dependencies), so the command can install
    /// its own. The card's worktree is never touched.
    fn run_on_clean_base(
        &self,
        worktree: &str,
        base_branch: &str,
        command: &str,
        env: &CommandEnv,
    ) -> Result<CommandOutput, EngineError>;
    fn run_on_base(
        &self,
        worktree: &str,
        base_branch: &str,
        overlay: &[String],
        command: &str,
        env: &CommandEnv,
    ) -> Result<CommandOutput, EngineError>;
    /// In one throwaway checkout of the base branch: run `build`, then `measure` `count` times.
    /// Used by performance proof for the "before" numbers. Never changes the card's worktree.
    fn run_series_on_base(
        &self,
        worktree: &str,
        base_branch: &str,
        build: &str,
        measure: &str,
        count: u32,
        env: &CommandEnv,
    ) -> Result<SeriesOutput, EngineError>;
    /// What the card's branch holds: files not committed, and commits since the base branch.
    fn branch_state(&self, worktree: &str, base_branch: &str) -> Result<BranchState, EngineError>;
    /// The full id of the commit the worktree is at.
    fn head(&self, worktree: &str) -> Result<String, EngineError>;
    /// Merge another card's branch into this worktree's branch (a grouped pull request). On a
    /// conflict nothing changes and the error says so.
    fn merge_branch(&self, worktree: &str, branch: &str) -> Result<(), EngineError>;
    /// Bring the base branch up to date from the remote, best effort, and give the ref that now
    /// stands for it. An agent has no network, so the board does this before it merges.
    fn update_base(&self, worktree: &str, base_branch: &str) -> Result<String, EngineError>;
    /// Merge each `(branch, commit message)` into the local `base_branch` of `repo` by `method`,
    /// all or nothing: on a conflict, or a base that cannot move, nothing changes. Never pushes.
    fn merge_into_base(
        &self,
        repo: &str,
        base_branch: &str,
        branches: &[(String, String)],
        method: crate::config::MergeMethod,
    ) -> Result<(), EngineError>;
    /// The branch the repo's work starts from: its remote's default, else the one checked out.
    /// None when it cannot be told.
    fn main_branch(&self, repo: &str) -> Result<Option<String>, EngineError>;
    /// Every branch work could start from, here or on the remote. Empty when it cannot be told.
    fn branches(&self, repo: &str) -> Result<Vec<String>, EngineError>;
    /// A throwaway checkout of `base_branch` outside the repo, for a run that only reads.
    /// Returns its folder; remove it with [`Worktrees::remove_checkout`].
    fn checkout_base(&self, repo: &str, base_branch: &str) -> Result<String, EngineError>;
    fn remove_checkout(&self, repo: &str, path: &str);
    /// The commits a proof compares: (base branch tip, card branch head), as short ids.
    fn commit_ids(&self, worktree: &str, base_branch: &str) -> Result<(String, String), EngineError>;
    /// Take one screenshot of the app (UI proof). With `base_branch` set, of a throwaway
    /// checkout of that branch (the "before"); otherwise of the card's worktree. Returns PNG
    /// bytes. `Err` carries the reason it could not be captured (recipe command missing or
    /// failing, app would not start). Separate from [`Worktrees::run_check`].
    fn capture_screenshot(
        &self,
        worktree: &str,
        base_branch: Option<&str>,
        shot: &ScreenshotRequest,
        env: &CommandEnv,
    ) -> Result<Vec<u8>, EngineError>;
    /// Run `service.ready` in `dir`; when it fails, run `service.start` and wait until `ready`
    /// succeeds. The service is left running. One that does not come up is
    /// `EngineError::Environment` with what it printed.
    fn ensure_service(&self, dir: &str, service: &crate::config::Service, env: &CommandEnv) -> Result<(), EngineError>;
    /// Start `serve` (sandboxed like any project command) in the card's worktree, or in a
    /// throwaway checkout of `base_branch`, wait until `ready_url` answers, call `run` with the
    /// folder it runs in, then stop it, on every path. A server that never answers within
    /// `timeout_secs`, or that cannot start, is `EngineError::Environment`. `run`'s own error is
    /// returned as it is.
    #[allow(clippy::too_many_arguments)]
    fn with_served_app(
        &self,
        worktree: &str,
        base_branch: Option<&str>,
        serve: &str,
        ready_url: &str,
        timeout_secs: u64,
        env: &CommandEnv,
        run: &mut dyn FnMut(&str) -> Result<(), EngineError>,
    ) -> Result<(), EngineError>;
}

/// The board's own headless browser. It runs outside the sandbox and opens only the pages on
/// this machine that a recipe names.
pub trait Browser: Send + Sync {
    fn status(&self) -> BrowserStatus;
    /// Sign in (the requests, in order, cookies kept), open `url` at the viewport and theme and
    /// return a PNG. A browser that is not installed is `EngineError::Environment`.
    fn capture(&self, shot: &BrowserShot) -> Result<Vec<u8>, EngineError>;
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct BrowserStatus {
    pub installed: bool,
    pub version: Option<String>,
    pub path: Option<String>,
}

/// One page for the browser to open.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BrowserShot {
    pub url: String,
    /// Width x height, such as `390x844`.
    pub viewport: String,
    pub theme: String,
    pub login: Vec<LoginRequest>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LoginRequest {
    pub method: String,
    pub url: String,
    /// JSON text.
    pub body: Option<String>,
}

/// The folders a Project without Git gives its Cards. Each Card works in a folder of its own,
/// beside the project (`<project>-cards/card-<n>`), so pieces of work cannot overwrite each
/// other. The real adapter uses the file system; the fake keeps a list.
pub trait CardFolders: Send + Sync {
    /// Whether the project folder is a Git repository. Fails when the folder does not exist.
    fn is_git_repo(&self, project: &str) -> Result<bool, EngineError>;
    /// Make the Card's folder (nothing happens when it exists). Never deletes anything.
    fn create(&self, folder: &str) -> Result<(), EngineError>;
    /// Every file under `folder`, as paths relative to it with `/` separators, sorted. A missing
    /// folder has none. `.git` is left out.
    fn list_files(&self, folder: &str) -> Result<Vec<String>, EngineError>;
    /// Whether `file` (relative) exists in `folder`.
    fn has_file(&self, folder: &str, file: &str) -> Result<bool, EngineError>;
    /// Copy one file from a folder to another, making the folders it needs. Replaces a file that
    /// is there: the engine decides first whether that is allowed.
    fn copy_file(&self, from: &str, to: &str, file: &str) -> Result<(), EngineError>;
    /// Read one file inside a Card's folder; `None` when it is not there. `name` is relative to
    /// the folder and the adapter refuses anything that resolves outside it.
    fn read_file(&self, folder: &str, name: &str) -> Result<Option<Vec<u8>>, EngineError>;
    /// Keep the folder as it is now as a version, unless it holds the same as the newest version
    /// (then `None`). `label` says why. Never changes the folder.
    fn snapshot(&self, folder: &str, at: u64, label: &str) -> Result<Option<crate::FolderVersion>, EngineError>;
    /// The kept versions of a folder, newest first. Empty when none were kept.
    fn versions(&self, folder: &str) -> Result<Vec<crate::FolderVersion>, EngineError>;
    /// Make the folder hold what version `id` held. Deletes no version.
    fn restore(&self, folder: &str, id: &str) -> Result<(), EngineError>;
}

/// The folder a Card works in for a project without Git: `<project>-cards/card-<n>`.
pub fn card_folder(project: &str, card: CardId) -> String {
    format!("{}-cards/card-{card}", project.trim_end_matches('/'))
}

/// The folder holding every Card folder of a project (what one Card may never reach into).
pub fn cards_root(project: &str) -> String {
    format!("{}-cards", project.trim_end_matches('/'))
}

/// What [`Worktrees::branch_state`] found.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BranchState {
    /// Changed or new files that are not committed.
    pub uncommitted: Vec<String>,
    /// Commits on the branch that the base branch does not have.
    pub commits_ahead: u32,
}

/// One review comment on a pull request.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PrComment {
    /// Stable id, so a comment is handed to the agent once.
    pub id: String,
    pub author: String,
    /// Whether the author can write to the repo (owner, member or collaborator).
    pub trusted: bool,
    /// The file it is on, for inline comments.
    pub path: Option<String>,
    pub text: String,
}

/// A build and then the same measuring command run several times, as [`Worktrees::run_series_on_base`]
/// returns them. `runs` is empty when the build failed, and stops at the first failing run.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SeriesOutput {
    pub build: CommandOutput,
    pub runs: Vec<CommandOutput>,
}

/// One screenshot to take, from the project's fixed `[[proof.screenshot]]` recipe.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ScreenshotRequest {
    /// The recipe's name.
    pub scenario: String,
    pub url: String,
    pub serve: Option<String>,
    pub seed: Option<String>,
    /// The recipe's capture command. It must write a PNG to `$FACTORY_SHOT_OUT`.
    pub command: String,
    /// Width x height, such as `390x844`.
    pub viewport: String,
    pub theme: String,
    pub role: String,
}

/// What a Check or proof command did: its exit result and everything it printed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CommandOutput {
    pub success: bool,
    /// Standard output then standard error, as text.
    pub output: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WorktreeInfo {
    pub path: String,
    pub branch: String,
}

/// Shown when GitHub has no login for the board. Both the real adapter and the fake use it.
pub const NOT_SIGNED_IN: &str =
    "Not signed in to GitHub. Use Sign in with GitHub in the connect dialog, or run `gh auth login` in a terminal, then connect again.";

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
    /// It was closed without being done: GitHub's "not planned".
    pub not_planned: bool,
}

/// What the signed-in founder may do in a repo.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum RepoPermission {
    Admin,
    Push,
    Pull,
}

/// One repo the founder can see on GitHub.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct RepoSummary {
    /// `owner/name`.
    pub full_name: String,
    pub description: Option<String>,
    pub private: bool,
    pub default_branch: String,
    /// ISO 8601, when the repo last changed.
    pub updated_at: String,
    pub permission: RepoPermission,
    pub archived: bool,
}

/// Keep the repos whose name or description contains `query` (case-insensitive). No query, or
/// a blank one, keeps all. Shared by the real adapter and the fake so they filter alike.
pub fn filter_repos(repos: Vec<RepoSummary>, query: Option<&str>) -> Vec<RepoSummary> {
    let q = query.map(|q| q.trim().to_lowercase()).filter(|q| !q.is_empty());
    let Some(q) = q else { return repos };
    repos
        .into_iter()
        .filter(|r| {
            r.full_name.to_lowercase().contains(&q)
                || r.description.as_deref().is_some_and(|d| d.to_lowercase().contains(&q))
        })
        .collect()
}

/// Answer to a conditional list request.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum IssueList {
    /// The ETag still matches; nothing changed.
    NotModified,
    Modified { etag: Option<String>, issues: Vec<RemoteIssue>, pulls: Vec<RemotePull> },
}

/// How a pull request stands on GitHub.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum PullState {
    #[default]
    Open,
    Merged,
    /// Closed without merging.
    Closed,
}

/// A pull request as the issue list shows it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RemotePull {
    pub number: u64,
    pub title: String,
    pub draft: bool,
    pub state: PullState,
}

/// The GitHub client. Issues are the source of truth for cards. It acts as the founder: with
/// the OAuth token from the [`TokenStore`] when there is one (handed to `gh` and `git` in the
/// child's environment only), otherwise with the existing `gh` login. After `connect`, calls
/// act on that repo.
pub trait GitHub: Send + Sync {
    /// Who the `gh` CLI is signed in as, ignoring any OAuth token the board holds. `None` when
    /// `gh` is missing or signed out.
    fn cli_login(&self) -> Option<String> {
        None
    }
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
    /// Push a card's branch from its worktree. The board does this with the founder's login;
    /// the agent never pushes in v1.
    fn push_branch(&self, worktree: &str, branch: &str) -> Result<(), EngineError>;
    /// Open a draft pull request. Images in `spec.attachments` are uploaded through the GitHub
    /// CLI's attachment support and the body's `./name` references are rewritten to the hosted
    /// assets. A rejected upload is reported in the outcome and does not fail the call.
    fn create_draft_pr(&self, spec: &PrSpec) -> Result<PrOutcome, EngineError>;
    /// Replace the body of an open pull request (and upload its images the same way).
    fn update_pr(&self, number: u64, spec: &PrSpec) -> Result<PrOutcome, EngineError>;
    /// Merge a pull request with the given method, as the founder (their `gh` login). An
    /// `Err` carries GitHub's own words, such as a branch protection message; the engine shows
    /// it on the card and changes nothing.
    fn merge_pr(&self, number: u64, method: MergeMethod) -> Result<(), EngineError>;
    /// The same, refused by GitHub unless the branch is still at commit `head`. Never marks a
    /// draft ready: the board asks for that first ([`GitHub::mark_ready`]).
    fn merge_pr_at(&self, _number: u64, _method: MergeMethod, _head: &str) -> Result<(), EngineError> {
        Err(EngineError::GitHub("this code host cannot merge one exact commit.".into()))
    }
    /// How a pull request stands now, for a merge nobody clicked.
    fn pr_look(&self, _number: u64) -> Result<PrLook, EngineError> {
        Err(EngineError::GitHub("this code host cannot say how a pull request stands.".into()))
    }
    /// Take a draft pull request out of draft.
    fn mark_ready(&self, _number: u64) -> Result<(), EngineError> {
        Err(EngineError::GitHub("this code host has no drafts.".into()))
    }
    /// Review comments on a pull request: review bodies, inline comments and conversation.
    fn pr_comments(&self, number: u64) -> Result<Vec<PrComment>, EngineError>;
    /// Close an issue (a Ticket that shipped).
    fn reopen_issue(&self, issue: CardId) -> Result<(), EngineError>;
    fn close_issue(&self, issue: CardId) -> Result<(), EngineError>;
    /// The repos the founder can see (owned, collaborated on, or through an organization), most
    /// recently pushed first, filtered by `query` on name and description. Read-only. Fails
    /// with [`NOT_SIGNED_IN`] when there is no login, and with a plain message when GitHub
    /// refuses (a rate limit, no answer).
    fn list_repos(&self, query: Option<&str>) -> Result<Vec<RepoSummary>, EngineError>;
    /// Make a repo on the founder's own account. Only a Factory's Create calls it, and only
    /// for a home that is a new repo. Fails in plain words when the name is taken.
    fn create_repo(&self, _name: &str, _private: bool) -> Result<RepoSummary, EngineError> {
        Err(EngineError::GitHub("this build cannot make a repo on GitHub.".into()))
    }
    /// Make `folder` a Git repo (when it is not one), commit `paths` (relative to `folder`) as
    /// the first commit and push it to the new, empty `repo`'s default branch.
    fn publish_first_commit(&self, _repo: &str, _folder: &str, _paths: &[String], _message: &str) -> Result<(), EngineError> {
        Err(EngineError::GitHub("this build cannot push to GitHub.".into()))
    }
    /// In the local copy `folder` of `repo`: branch off `spec.base`, commit `paths`, push that
    /// branch (never `spec.base`) and open a pull request into `spec.base`. The working files
    /// stay in place, so the Factory runs from them while the pull request is open.
    fn open_files_pull_request(&self, _repo: &str, _folder: &str, _paths: &[String], _spec: &PrSpec) -> Result<PrOutcome, EngineError> {
        Err(EngineError::GitHub("this build cannot open a pull request.".into()))
    }
    /// The same login, aimed at another repo, for reading and writing its issues. Nothing is
    /// sent until it is used. A Factory whose Source reads several repos asks for one per repo.
    fn for_repo(&self, repo: &str) -> Result<std::sync::Arc<dyn GitHub>, EngineError> {
        Err(EngineError::GitHub(format!("this code host cannot read issues of {repo} beside another repo")))
    }
}

/// What [`GitHub::pr_look`] found.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PrLook {
    pub state: PullState,
    /// The full id of the commit its branch is at.
    pub head: String,
    pub draft: bool,
    pub ci: CiState,
    pub review: ReviewState,
}

/// The checks GitHub runs on a pull request, taken together.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CiState {
    /// None, or every one passed, was skipped or is neutral.
    Clear,
    Running,
    /// The names of those that failed.
    Failed(Vec<String>),
}

/// What people's reviews on GitHub say.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ReviewState {
    Clear,
    /// The repo wants an approval it does not have.
    Required,
    ChangesRequested,
}

/// One image to attach to a pull request. The body references it as `./<name>`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PrAttachment {
    pub name: String,
    pub alt: String,
    pub bytes: Vec<u8>,
}

/// What the board asks GitHub to show as a pull request.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PrSpec {
    pub title: String,
    pub body: String,
    /// The card's branch.
    pub head: String,
    /// The branch the pull request merges into.
    pub base: String,
    pub attachments: Vec<PrAttachment>,
}

/// A pull request GitHub accepted. `rejected` names the attachments GitHub refused.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PrOutcome {
    pub number: u64,
    pub url: String,
    pub rejected: Vec<String>,
}

/// Read and write files in a connected repo (the project file, scripts, CI config, rules
/// files). Paths are relative to the repo root.
pub trait RepoFiles: Send + Sync {
    fn exists(&self, repo: &str, path: &str) -> Result<bool, EngineError>;
    fn read(&self, repo: &str, path: &str) -> Result<Option<String>, EngineError>;
    /// File names directly inside a folder; empty when the folder is missing.
    fn list(&self, repo: &str, dir: &str) -> Result<Vec<String>, EngineError>;
    fn write(&self, repo: &str, path: &str, text: &str) -> Result<(), EngineError>;
    /// Folder names directly inside a folder; empty when the folder is missing.
    fn list_dirs(&self, repo: &str, dir: &str) -> Result<Vec<String>, EngineError>;
    /// Delete a folder and everything in it. Nothing there is fine.
    fn remove_dir(&self, repo: &str, path: &str) -> Result<(), EngineError>;
}

/// One skill installed on this machine (outside any Project), as a place found it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InstalledEntry {
    /// Opaque; names this entry for `files` and `read`.
    pub id: String,
    /// Where it was found, in words for a person, for example `~/.claude/skills` or
    /// `plugin mattpocock-skills`.
    pub source: String,
    /// The skill's folder name.
    pub name: String,
    /// How Claude Code invokes it: the name, or `plugin:name` for a plugin's.
    pub invoked_as: String,
}

/// The skills installed on this machine: the user folder Claude Code reads, its plugins and the
/// other places it installs to. Read only.
pub trait InstalledSkills: Send + Sync {
    /// Every skill found, in a stable order. Nothing found is fine.
    fn list(&self) -> Result<Vec<InstalledEntry>, EngineError>;
    /// Paths relative to the skill's folder of every file in it, nested ones included, `SKILL.md` among them.
    fn files(&self, id: &str) -> Result<Vec<String>, EngineError>;
    /// A file's text; `None` when it is missing or not text.
    fn read(&self, id: &str, path: &str) -> Result<Option<String>, EngineError>;
}

/// Durable board state.
pub trait Store: Send + Sync {
    fn load(&self) -> Result<BoardState, EngineError>;
    fn save(&self, state: &BoardState) -> Result<(), EngineError>;
}

/// Where Factories keep what is above one board: which exist, which is open, and each one's own
/// board. A board saved before Factories (one file) is read once as the first Factory's start.
pub trait FactoryStore: Send + Sync {
    fn load_index(&self) -> Result<Option<crate::FactoryIndex>, EngineError>;
    fn save_index(&self, index: &crate::FactoryIndex) -> Result<(), EngineError>;
    /// The saved board of one Factory.
    fn board(&self, id: &str) -> std::sync::Arc<dyn Store>;
    /// The board saved before Factories, if any. Never written.
    fn load_legacy(&self) -> Result<Option<BoardState>, EngineError>;
    /// The proof folder of one Factory, when it has one of its own. None: the shared one, which
    /// is where the first Factory (a board from before Factories) keeps its proof.
    fn proof(&self, _id: &str) -> Option<std::sync::Arc<dyn ProofFolder>> {
        None
    }
    /// Delete what one Factory saved apart from the shared files: its board and its own proof.
    /// The first Factory's proof is the shared folder and stays.
    fn remove(&self, _id: &str) -> Result<(), EngineError> {
        Ok(())
    }
}

/// Time source, so tests are deterministic.
pub trait Clock: Send + Sync {
    fn now_unix(&self) -> u64;
    /// Seconds the founder's clock is ahead of UTC, so a day is their day.
    fn utc_offset_secs(&self) -> i64 {
        0
    }
}

/// Where proof is kept: locally, per card and per run (a Proving attempt), outside the project
/// repo. Names are relative paths inside the run's folder such as `checks/01-build.log`.
/// Proof is never committed to the project repo; real adapters keep it in the app data folder.
pub trait ProofFolder: Send + Sync {
    fn write(&self, card: CardId, run: u32, name: &str, bytes: &[u8]) -> Result<(), EngineError>;
    fn read(&self, card: CardId, run: u32, name: &str) -> Result<Option<Vec<u8>>, EngineError>;
    /// Every name stored for the run, sorted.
    fn list(&self, card: CardId, run: u32) -> Result<Vec<String>, EngineError>;
    /// The runs that have proof for this card, ascending.
    fn runs(&self, card: CardId) -> Result<Vec<u32>, EngineError>;
    /// Where a stored file is on disk, so an agent can open one that is not text (a screenshot).
    /// `None` when the store has no files on disk.
    fn local_path(&self, _card: CardId, _run: u32, _name: &str) -> Option<String> {
        None
    }
    /// The folder every stored file is under on disk, so the guard can keep a run that is given
    /// some proof files from reading the rest. `None` when the store has no files on disk.
    fn local_root(&self) -> Option<String> {
        None
    }
}

/// One run's slice of the [`ProofFolder`]: what a proof runner is handed. `write` returns the
/// link to store as evidence.
#[derive(Clone)]
pub struct RunFolder {
    folder: std::sync::Arc<dyn ProofFolder>,
    pub card: CardId,
    pub run: u32,
}

impl RunFolder {
    pub fn new(folder: std::sync::Arc<dyn ProofFolder>, card: CardId, run: u32) -> Self {
        Self { folder, card, run }
    }
    /// Store a file and return its evidence link.
    pub fn write(&self, name: &str, bytes: &[u8]) -> Result<String, EngineError> {
        self.folder.write(self.card, self.run, name, bytes)?;
        Ok(self.link(name))
    }
    pub fn read(&self, name: &str) -> Result<Option<Vec<u8>>, EngineError> {
        self.folder.read(self.card, self.run, name)
    }
    pub fn list(&self) -> Result<Vec<String>, EngineError> {
        self.folder.list(self.card, self.run)
    }
    /// The evidence link for a name in this run's folder.
    pub fn link(&self, name: &str) -> String {
        proof_link(self.card, self.run, name)
    }
}

/// The evidence link for a stored proof file. Not a URL: the board resolves it through
/// [`crate::Engine::proof_file`].
pub fn proof_link(card: CardId, run: u32, name: &str) -> String {
    format!("proof/card-{card}/run-{run}/{name}")
}

/// What the sign-in service returns when the board asks to sign a founder in (OAuth Device
/// Flow, RFC 8628).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DeviceCode {
    /// The one-time code the founder types on the verification page.
    pub user_code: String,
    /// Where they type it (`https://github.com/login/device`).
    pub verification_uri: String,
    /// Secret half of the pair: only the engine holds it; it never reaches the UI.
    pub device_code: String,
    /// Seconds to wait between polls.
    pub interval: u64,
    /// Seconds until the code stops working.
    pub expires_in: u64,
}

/// One poll of the token endpoint.
#[derive(Clone, PartialEq, Eq)]
pub enum TokenPoll {
    /// `authorization_pending`: the founder has not approved yet.
    Pending,
    /// `slow_down`: poll less often. `interval` is the new interval when the server gave one.
    SlowDown { interval: Option<u64> },
    /// Approved: the access token, with its refresh token when it expires.
    Token(TokenGrant),
    /// `access_denied`: the founder said no.
    Denied,
    /// `expired_token`: the code ran out.
    Expired,
}

impl std::fmt::Debug for TokenPoll {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Pending => write!(f, "Pending"),
            Self::SlowDown { interval } => write!(f, "SlowDown({interval:?})"),
            Self::Token(_) => write!(f, "Token(..)"),
            Self::Denied => write!(f, "Denied"),
            Self::Expired => write!(f, "Expired"),
        }
    }
}

/// What GitHub hands out on approval or refresh. The last three are set only for expiring
/// tokens. Times are seconds from now.
#[derive(Clone, Default, PartialEq, Eq)]
pub struct TokenGrant {
    pub token: String,
    pub expires_in: Option<u64>,
    pub refresh_token: Option<String>,
}

/// A grant that never expires.
impl From<&str> for TokenGrant {
    fn from(token: &str) -> Self {
        Self { token: token.to_string(), ..Self::default() }
    }
}

/// The OAuth Device Flow of the founder's own OAuth App. A desktop app cannot keep a client
/// secret, and this flow needs none: only the public client id. Errors carry plain text and
/// never a token.
pub trait GitHubAuth: Send + Sync {
    fn request_device_code(&self, client_id: &str, scope: &str) -> Result<DeviceCode, EngineError>;
    fn poll_token(&self, client_id: &str, device_code: &str) -> Result<TokenPoll, EngineError>;
    /// Swap a refresh token for a new grant. A device flow token needs no client secret.
    /// `None` means GitHub refused the refresh token, so only a new sign-in will help; an
    /// error means the question could not be asked, so it is worth trying again.
    fn refresh_token(&self, client_id: &str, refresh_token: &str) -> Result<Option<TokenGrant>, EngineError>;
    /// The login (`octocat`) the token belongs to.
    fn user_login(&self, token: &str) -> Result<String, EngineError>;
}

/// The founder's OAuth credential: the token and the login it belongs to.
#[derive(Clone, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct StoredToken {
    pub token: String,
    pub login: String,
    /// Unix time the token stops working; `None` for a token that does not expire.
    #[serde(default)]
    pub expires_at: Option<u64>,
    #[serde(default)]
    pub refresh_token: Option<String>,
    /// The client id that issued the token; a refresh must use the same one.
    #[serde(default)]
    pub client_id: Option<String>,
}

impl std::fmt::Debug for StoredToken {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "StoredToken {{ login: {:?}, token: .. }}", self.login)
    }
}

/// The only place the OAuth token lives (the macOS Keychain in the app). It is never put in
/// the board state, an event, a timeline entry, a log or an error.
pub trait TokenStore: Send + Sync {
    fn get(&self) -> Result<Option<StoredToken>, EngineError>;
    fn set(&self, token: &StoredToken) -> Result<(), EngineError>;
    fn clear(&self) -> Result<(), EngineError>;
}

/// Where the secrets a Blueprint's delivery commands need are kept: the operating system's
/// keychain, by name. A value goes in through `set`, is read back only to be handed to the
/// approved delivery command, and is never copied anywhere else.
pub trait SecretStore: Send + Sync {
    fn get(&self, name: &str) -> Result<Option<String>, EngineError>;
    fn set(&self, name: &str, value: &str) -> Result<(), EngineError>;
    fn remove(&self, name: &str) -> Result<(), EngineError>;
}

/// One piece of work as a Source holds it.
/// A card as its item's owner sees it in the Source.
#[derive(Debug, Clone, PartialEq, serde::Serialize)]
pub struct CardReport {
    pub key: String,
    pub state: ReportState,
    pub stage: String,
    pub summary: String,
    pub ask: Option<CardAsk>,
    pub proof: Vec<ProofLine>,
    pub link: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, serde::Serialize)]
#[serde(rename_all = "snake_case")]
pub enum ReportState {
    Queued,
    Working,
    NeedsYou,
    Done,
    Stopped,
}

/// The one thing a card needs from the person.
#[derive(Debug, Clone, PartialEq, serde::Serialize)]
pub struct CardAsk {
    /// Names this ask and no later one, so an answer cannot land on something else.
    pub key: String,
    pub kind: AskKind,
    pub title: String,
    pub body: String,
    pub choices: Vec<AskChoice>,
}

#[derive(Debug, Clone, Copy, PartialEq, serde::Serialize)]
#[serde(rename_all = "snake_case")]
pub enum AskKind {
    Plan,
    Question,
    Review,
}

#[derive(Debug, Clone, PartialEq, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AskChoice {
    pub id: String,
    pub label: String,
    pub primary: bool,
    pub needs_note: bool,
}

#[derive(Debug, Clone, PartialEq, serde::Serialize)]
pub struct ProofLine {
    pub criterion: String,
    pub verdict: ProofVerdict,
    pub note: String,
}

#[derive(Debug, Clone, Copy, PartialEq, serde::Serialize)]
#[serde(rename_all = "snake_case")]
pub enum ProofVerdict {
    Proved,
    NotProved,
    Unsure,
}

/// Something the person did in the Source for the board to act on.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SourceReply {
    pub id: String,
    pub key: String,
    pub kind: ReplyKind,
    pub ask_key: Option<String>,
    pub choice: Option<String>,
    pub note: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ReplyKind {
    Answer,
    Send,
    Rework,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct SourceContext {
    pub version: String,
    pub project: String,
    pub client: Option<String>,
    pub description: String,
    pub facts: Vec<SourceFact>,
    pub pages: Vec<SourcePage>,
    pub skills: Vec<SourceSkill>,
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct SourceFact {
    pub kind: String,
    pub statement: String,
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct SourcePage {
    pub title: String,
    pub summary: String,
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct SourceSkill {
    pub id: String,
    pub name: String,
    pub description: String,
    pub body: String,
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct SourceNote {
    pub by: String,
    pub text: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct SourceItem {
    /// The project it was read from, for a Source that reads by project.
    pub project: String,
    /// The Source's own id for it, stable across renames.
    pub key: String,
    /// The number people see: `#12`, `ACME-12`.
    pub label: String,
    /// Its page at the Source.
    pub url: Option<String>,
    /// A second handle some Sources need for writes (GitHub's database id); 0 when there is none.
    pub reference: u64,
    pub title: String,
    pub body: String,
    pub labels: Vec<String>,
    pub state: crate::IssueState,
    /// The key of the item this is part of.
    pub parent: Option<String>,
    /// The keys of the items that must be done first.
    pub blocked_by: Vec<String>,
    /// Assigned to the connected person.
    pub mine: bool,
    /// Another program is already doing it.
    pub automated: bool,
    /// Assigned to a person other than the one connected.
    pub others: bool,
    /// Higher goes first; 0 for a Source without priorities.
    pub priority: u8,
    /// Position among its siblings, lowest first.
    pub order: i64,
    pub status: Option<crate::WorkStatus>,
    /// Used as criteria when the text has no list of them.
    pub checklist: Vec<String>,
    /// It was closed without being done.
    pub not_planned: bool,
}

/// An item to be made at a Source.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct NewItem {
    pub title: String,
    pub text: String,
    pub label: Option<String>,
    /// The key of the item this is part of, for a Source that takes it at creation.
    pub parent: Option<String>,
    /// Sent twice, it makes one item.
    pub once: String,
    /// Make it although an open item of this name exists.
    pub even_if_same_name: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Created {
    Made(SourceItem),
    /// Nothing was made: this open item has the same name.
    SameName(SourceItem),
}

/// What a Source did with a write.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Sent {
    Done,
    /// A person changed the status since it was read; this is theirs, and it was left.
    Kept(crate::WorkStatus),
}

/// What a Source answered.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SourceList {
    /// Nothing changed since the cursor that was sent.
    Unchanged,
    Modified {
        /// Sent back next time.
        cursor: Option<String>,
        /// Every item there is, not only the changed ones.
        items: Vec<SourceItem>,
        /// Pull requests read in the same call, when the Source is also the code host.
        pulls: Vec<RemotePull>,
    },
}

/// One change to send to a Source.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SourceWrite {
    AddLabel { key: String, label: String },
    RemoveLabel { key: String, label: String },
    SetText { key: String, text: String },
    AddChild { parent: String, child: String, child_reference: u64 },
    AddBlocker { key: String, blocker: String, blocker_reference: u64 },
    Close { key: String },
    Reopen { key: String },
    SetStatus { key: String, status: crate::WorkStatus, expected: Option<crate::WorkStatus> },
    PostResult { key: String, text: String, link: Option<String>, once: String },
}

/// Who a Source token belongs to and what it can be pointed at.
#[derive(Debug, Clone, PartialEq, Eq, Default, serde::Serialize, serde::Deserialize)]
pub struct SourceAccount {
    pub workspace: String,
    pub you: String,
    pub projects: Vec<SourceProject>,
}

#[derive(Debug, Clone, PartialEq, Eq, Default, serde::Serialize, serde::Deserialize, schemars::JsonSchema)]
pub struct SourceProject {
    pub id: String,
    pub name: String,
}

/// Where work is read from and written back to. Errors are plain sentences and never carry a
/// token.
pub trait Source: Send + Sync {
    fn info(&self) -> crate::SourceInfo;
    /// The projects this Source reads, for one that reads by project.
    fn projects(&self) -> Vec<String> {
        vec![]
    }
    /// Publish the cards that changed, forget those gone, and read what the person replied.
    fn exchange(&self, _cards: &[CardReport], _removed: &[String]) -> Result<Vec<SourceReply>, EngineError> {
        Ok(vec![])
    }
    fn reply_outcome(&self, _id: &str, _done: bool, _note: Option<&str>) -> Result<(), EngineError> {
        Ok(())
    }
    /// What the Source knows about a project's work. `None` when it is what `known` named.
    fn context(&self, _project: &str, _known: Option<&str>) -> Result<Option<SourceContext>, EngineError> {
        Ok(None)
    }
    /// Keep a screenshot of the work with the item's card.
    fn attach_image(&self, _key: &str, _name: &str, _bytes: &[u8]) -> Result<(), EngineError> {
        Ok(())
    }
    /// Keep a written result as a document of its owner. The same `once` makes one document.
    fn save_document(&self, _key: &str, _title: &str, _markdown: &str, _once: &str) -> Result<(), EngineError> {
        Ok(())
    }
    /// Propose a rule learnt on the item. It guides no one until a person accepts it there.
    fn suggest_rule(&self, _key: &str, _statement: &str) -> Result<(), EngineError> {
        Ok(())
    }
    /// What people wrote on an item.
    fn notes(&self, _key: &str) -> Result<Vec<SourceNote>, EngineError> {
        Ok(vec![])
    }
    fn list(&self, cursor: Option<&str>) -> Result<SourceList, EngineError>;
    fn create(&self, new: &NewItem) -> Result<Created, EngineError>;
    fn send(&self, write: &SourceWrite) -> Result<Sent, EngineError>;
}

/// Opens a Source that is not the code host: one dpaperwork Project, with the token for its
/// address. Nothing is sent until the Source is used.
pub trait SourceConnector: Send + Sync {
    /// What the token opens at this address. Fails with how to fix a token that does not work.
    fn account(&self, address: &str, token: &str) -> Result<SourceAccount, EngineError>;
    /// `projects` is never empty; items are made in the first.
    fn open(&self, address: &str, token: &str, projects: &[String]) -> std::sync::Arc<dyn Source>;
}

/// What dpaperwork gives back when a sign-in is approved.
#[derive(Clone, PartialEq, Eq)]
pub struct SignInGrant {
    /// The token the approval made. It goes to the secret store and nowhere else.
    pub token: String,
    /// The workspace's endpoint, which the token opens.
    pub address: String,
    pub workspace: String,
    pub you: String,
}

impl std::fmt::Debug for SignInGrant {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("SignInGrant").field("address", &self.address).field("workspace", &self.workspace).field("you", &self.you).finish_non_exhaustive()
    }
}

/// The code a person compares and approves in the browser. `device_code` is the secret half.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SignInCode {
    pub device_code: String,
    pub user_code: String,
    /// Where to approve, with the code filled in.
    pub url: String,
    pub interval: u64,
    pub expires_in: u64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SignInPoll {
    Pending,
    SlowDown { interval: Option<u64> },
    Denied,
    Expired,
    Approved(SignInGrant),
}

/// Signing in to a dpaperwork host in the browser instead of pasting a token (RFC 8628).
/// Only the host is sent; no secret leaves this computer.
pub trait SourceSignIn: Send + Sync {
    /// Ask `host` for a code. `device` is the computer's name, shown where the person approves.
    fn start(&self, host: &str, device: &str) -> Result<SignInCode, EngineError>;
    fn poll(&self, host: &str, device_code: &str) -> Result<SignInPoll, EngineError>;
}
