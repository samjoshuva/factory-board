use serde::{Deserialize, Serialize};

use crate::gates::{DeniedAction, Gate, Grant};

/// A card is the board's view of one GitHub issue; its id is the issue number.
pub type CardId = u64;

/// A card's phase: the name of one of its Workflow's phases, or the two the board keeps for every
/// Workflow, `Inbox` before the first phase and `Done` after the last. A workflow's own phases can
/// be named anything but those two.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(transparent)]
pub struct Phase(String);

impl Phase {
    pub const INBOX: &'static str = "Inbox";
    pub const DONE: &'static str = "Done";

    pub fn new(name: impl Into<String>) -> Self {
        Phase(name.into())
    }
    pub fn inbox() -> Self {
        Phase(Self::INBOX.into())
    }
    pub fn done() -> Self {
        Phase(Self::DONE.into())
    }
    pub fn as_str(&self) -> &str {
        &self.0
    }
    pub fn is_inbox(&self) -> bool {
        self.0 == Self::INBOX
    }
    pub fn is_done(&self) -> bool {
        self.0 == Self::DONE
    }
}

impl Default for Phase {
    fn default() -> Self {
        Phase::inbox()
    }
}

impl std::fmt::Display for Phase {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}

impl PartialEq<str> for Phase {
    fn eq(&self, other: &str) -> bool {
        self.0 == other
    }
}

impl PartialEq<&str> for Phase {
    fn eq(&self, other: &&str) -> bool {
        self.0 == *other
    }
}

impl PartialEq<Phase> for &str {
    fn eq(&self, other: &Phase) -> bool {
        *self == other.0
    }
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
    /// Its owner decided not to work on it yet. Nothing starts it.
    Later,
}

/// What kind of card this is. A Spec is a parent issue: it is kept on the board for its
/// rollup but is never shown as a card in a column.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CardKind {
    #[default]
    Idea,
    Ticket,
    Spec,
    /// The card for one pull request; carries Tickets that ship together.
    Review,
    /// A fortnightly look back at the board's own records, with proposals to decide on.
    Retro,
}

/// A card that could be approved as written: it has acceptance criteria and waits for a plan.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AsWrittenCandidate {
    pub id: CardId,
    pub title: String,
    pub criteria: usize,
    /// A drafted plan is waiting for the founder; approving as written would drop it.
    pub has_plan: bool,
}

/// Progress of one Spec: shipped (closed or in Shipped) of total child Tickets.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SpecProgress {
    pub id: CardId,
    pub title: String,
    pub shipped: usize,
    pub total: usize,
    /// The Spec's Tickets, in board order.
    #[serde(default)]
    pub children: Vec<Card>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Card {
    pub id: CardId,
    pub title: String,
    pub phase: Phase,
    /// Queued at the start of its phase, not yet started (an agent phase after an approval).
    #[serde(default)]
    pub waiting: bool,
    #[serde(default)]
    pub status: Status,
    #[serde(default)]
    pub kind: CardKind,
    /// Unix seconds, from the injected clock.
    pub created_at: u64,
}

/// The whole board as the UI sees it. Serialisable so the shell can pass it through unchanged.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct BoardState {
    /// Format of the saved board; absent (0) in a board saved before cards recorded a Workflow.
    /// `Engine::new` migrates it, see `placement.rs`.
    #[serde(default)]
    pub version: u32,
    pub cards: Vec<Card>,
    /// When each card entered its current phase and status, so waiting is not read as card age.
    /// Absent for a card unchanged since before this was kept.
    #[serde(default)]
    pub since: std::collections::BTreeMap<CardId, u64>,
    /// Each card's Workflow and its phase in it, by name and step type. Derived from the card
    /// and `workflows` on every save; the Workflow a card follows is kept here once it leaves
    /// the Inbox. Boards saved before version 2 are read through it, see `placement.rs`.
    #[serde(default)]
    pub placements: std::collections::BTreeMap<CardId, crate::placement::Placement>,
    /// The Workflows as the board last read them, by name. Cards are placed and moved by these,
    /// so the board needs no file at hand to know what comes after a phase.
    #[serde(default)]
    pub workflows: std::collections::BTreeMap<String, crate::workflow::Workflow>,
    /// The text of the skills each Workflow's phases name, as the Project had them when last
    /// read. A Card takes a copy when it leaves the Inbox (`Placement.pinned_skills`).
    #[serde(default, skip_serializing_if = "std::collections::BTreeMap::is_empty")]
    pub workflow_skills: std::collections::BTreeMap<String, crate::skills::SkillTexts>,
    /// The Orchestrator's instructions for each Workflow as the Project had them when last read
    /// (`orchestrator/instructions.rs`); a Card takes a copy when it leaves the Inbox.
    #[serde(default, skip_serializing_if = "std::collections::BTreeMap::is_empty")]
    pub workflow_instructions: std::collections::BTreeMap<String, String>,
    /// The local mirror of GitHub: connected repo, sync cursor, pending writes, per-issue fields.
    #[serde(default)]
    pub github: GithubSync,
    /// Project files drafted by the connect wizard and waiting for approval.
    #[serde(default)]
    pub pending_configs: Vec<ConfigDraft>,
    /// Agent runs by card: worktree, stored session, spend, progress.
    #[serde(default)]
    pub runs: std::collections::BTreeMap<CardId, RunRecord>,
    /// Per-card timeline of recorded entries, oldest first. Append-only; moves and refused
    /// moves are always recorded.
    #[serde(default)]
    pub timelines: std::collections::BTreeMap<CardId, Vec<TimelineEntry>>,
    /// Gate decisions and the pending approval, by card.
    #[serde(default)]
    pub gates: std::collections::BTreeMap<CardId, CardGates>,
    /// Proof state of each numbered criterion (absent means pending), by card then number.
    #[serde(default)]
    pub criteria: std::collections::BTreeMap<CardId, std::collections::BTreeMap<u32, CriterionProgress>>,
    /// Tickets each Review card carries.
    #[serde(default)]
    pub carries: std::collections::BTreeMap<CardId, Vec<CardId>>,
    /// The drafted, approved or denied plan of each card (Proof kinds and PR grouping).
    #[serde(default)]
    pub plans: std::collections::BTreeMap<CardId, Plan>,
    /// The founder's hand order of the cards waiting to start, top first. Only a preference
    /// list: cards that are not in it follow in board order, and entries for cards no longer
    /// waiting are ignored.
    #[serde(default, alias = "ready_order")]
    pub waiting_order: Vec<CardId>,
    /// Cards whose phase's own question has been raised, is to be judged or is settled, for the
    /// work now in that phase (`phase_questions.rs`).
    #[serde(default, skip_serializing_if = "std::collections::BTreeMap::is_empty")]
    pub phase_questions: std::collections::BTreeMap<CardId, crate::PhaseAsk>,
    /// Cards on which an agent has worked (or is queued to) since the checks last passed. The
    /// founder may not move one into the approval before delivery.
    #[serde(default, skip_serializing_if = "std::collections::BTreeSet::is_empty")]
    pub unchecked: std::collections::BTreeSet<CardId>,
    /// The cards whose work needs a review before delivery, with their reviewing checks phases
    /// by name: true when a review there has cleared the work since an agent last worked on the
    /// card, false when it is owed (it failed, never finished, or every route goes through it).
    /// Delivery needs no false and at least one true. A pass in any other phase changes nothing.
    #[serde(default, skip_serializing_if = "std::collections::BTreeMap::is_empty")]
    pub reviews: std::collections::BTreeMap<CardId, std::collections::BTreeMap<String, bool>>,
    /// How often each card's work, or what it is held to, has changed. A Proving run that sees
    /// this move while it runs has not proved what is there now.
    #[serde(default, skip_serializing_if = "std::collections::BTreeMap::is_empty")]
    pub work_changes: std::collections::BTreeMap<CardId, u64>,
    /// Proving runs (Checks and Proof) by card, per run.
    #[serde(default)]
    pub proving: std::collections::BTreeMap<CardId, ProvingRecord>,
    /// How often each card has come back to each phase, by name, since the founder last moved it.
    #[serde(default, skip_serializing_if = "std::collections::BTreeMap::is_empty")]
    pub return_counts: std::collections::BTreeMap<CardId, std::collections::BTreeMap<String, u32>>,
    /// Pull requests by Review card (the Review card's id is the pull request number).
    #[serde(default)]
    pub pull_requests: std::collections::BTreeMap<CardId, crate::pr::PullRequest>,
    /// The gated paths the founder approved for merging, by Review card.
    #[serde(default)]
    pub merge_approvals: std::collections::BTreeMap<CardId, Vec<String>>,
    /// Retros by Retro card: report, figures, ranked proposals, re-measures.
    #[serde(default)]
    pub retros: std::collections::BTreeMap<CardId, crate::retro::RetroRecord>,
    /// Proposals the founder rejected, as target+summary keys; never proposed again.
    #[serde(default)]
    pub rejected_proposals: Vec<String>,
    /// When the last Retro card was created; the next is due two weeks later.
    #[serde(default)]
    pub last_retro_at: Option<u64>,
    /// The Orchestrator: its switch and how its last turn went. See `orchestrator/`.
    #[serde(default)]
    pub orchestrator: crate::orchestrator::OrchestratorState,
    /// Per-card caps the founder set, used instead of the project file's.
    #[serde(default)]
    pub cap_overrides: std::collections::BTreeMap<CardId, CapOverride>,
    /// One entry per finished agent run (spend, turns, time), for the activity ledger.
    #[serde(default)]
    pub ledger: Vec<crate::activity::LedgerEntry>,
    /// The folder connected as a Project, whether or not it is a Git repository.
    #[serde(default)]
    pub project: Option<ProjectFolder>,
    /// Test Cards by id: Cards that try a Workflow end to end and deliver nothing. See `test_card.rs`.
    #[serde(default)]
    pub test_cards: std::collections::BTreeMap<CardId, crate::test_card::TestCard>,
    /// Commands a person approved to run in a phase, by the exact text. A changed command is a new one.
    #[serde(default)]
    pub command_approvals: Vec<crate::phase_commands::CommandApproval>,
    /// Each scheduled Workflow's next date and whether it is paused, by Workflow name.
    #[serde(default)]
    pub schedules: std::collections::BTreeMap<String, crate::schedule::ScheduleState>,
    /// Cards a schedule created, with the Workflow that made them. See `schedule.rs`.
    #[serde(default)]
    pub scheduled_cards: std::collections::BTreeMap<CardId, String>,
    /// The folder a person chose for each save-to-folder delivery phase, by phase name. It lives
    /// here, not in `workflow.toml`, so a file an agent can edit never picks where work goes.
    #[serde(default)]
    pub delivery_folders: std::collections::BTreeMap<String, String>,
}

/// A folder connected as a Project. Without Git each Card works in a folder of its own.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProjectFolder {
    pub folder: String,
    pub git: bool,
}

/// How a Check or a piece of Proof ended. A failed one is never shown as passed; one that was
/// never run (an earlier Check failed, or no runner exists yet) is `Skipped`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ResultStatus {
    Passed,
    Failed,
    Skipped,
}

/// One Check's result in one Proving run. The full log is in the proof folder at `log`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CheckResult {
    pub name: String,
    pub command: String,
    pub status: ResultStatus,
    /// Evidence link to the full log in the proof folder (empty when the Check never ran).
    pub log: String,
    /// The end of the log, so the card page can show it without opening the file.
    pub log_tail: String,
}

/// Why a Proof item or a Proving run failed. A wrong result is the work's (a test fails with the
/// change, a check fails): it counts toward `[limits] retries`. An environment failure is the
/// machine's or the project file's (no recipe, a command that cannot start, a service that is
/// down): rebuilding cannot fix it, so it spends no retry and waits for the founder with the fix.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FailureClass {
    Wrong,
    Environment,
}

/// One piece of Proof a proof runner produced. `files` are evidence links.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProofItem {
    pub kind: ProofKind,
    pub name: String,
    pub status: ResultStatus,
    /// What it shows, in plain words (for behaviour proof: the record count).
    pub summary: String,
    pub files: Vec<String>,
    /// Set when `status` is failed: a wrong result or an environment failure.
    #[serde(default)]
    pub failure: Option<FailureClass>,
}

/// A person's override of a failed checklist item. The score stays as the agent gave it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ChecklistOverride {
    pub note: String,
    pub at: u64,
}

/// One checklist item's score in one Proving run, with the scorer's reason.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ChecklistResult {
    /// Position in the checklist, from 1.
    pub number: u32,
    pub item: String,
    pub status: ResultStatus,
    pub reason: String,
    #[serde(default)]
    pub overridden: Option<ChecklistOverride>,
}

/// What the scoring agent says about one checklist item.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ItemScore {
    pub number: u32,
    pub pass: bool,
    pub reason: String,
}

/// What the criteria judge says one criterion's evidence does.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Verdict {
    /// The evidence shows the criterion: it is proved.
    Shows,
    /// The evidence contradicts or misses it: the run fails.
    DoesNotShow,
    /// The evidence is too thin to say: the criterion stays unproved and the run is unaffected.
    CannotTell,
}

/// The criteria judge's verdict on one criterion in one Proving run, with its one-sentence reason.
/// The agent answers `{ number, verdict, reason }`; the board fills in the rest.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CriterionJudgement {
    /// The criterion's number on the card, from 1.
    pub number: u32,
    /// The criterion's words as they were judged (set by the board, not the agent).
    #[serde(default)]
    pub criterion: String,
    pub verdict: Verdict,
    pub reason: String,
    /// The evidence link Proof claimed for it (set by the board, not the agent).
    #[serde(default)]
    pub evidence: Option<String>,
    /// A person's override of a `does_not_show`. The verdict stays as the judge gave it.
    #[serde(default)]
    pub overridden: Option<ChecklistOverride>,
}

/// The reviewer's answer on the change as a whole.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ReviewResult {
    /// Nothing found. This is not proof that the change is right.
    Pass,
    Fail,
}

/// One thing the reviewer found wrong, so the builder can reproduce it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReviewFinding {
    #[serde(rename = "where")]
    pub location: String,
    pub tried: String,
    pub happened: String,
}

/// The reviewer's `factory-review` block.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReviewAnswer {
    pub result: ReviewResult,
    #[serde(default)]
    pub findings: Vec<ReviewFinding>,
}

/// Where the reviewer stands for one Proving run.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ReviewStatus {
    /// The phase does not ask for a review, or the project is a folder without Git, which has no
    /// change to read.
    Off,
    /// The phase asks for one and it did not run, because an earlier step failed.
    Skipped,
    /// It ran and found nothing.
    Passed,
    /// It ran and found something wrong.
    Failed,
    /// It ran, or tried to, and gave no usable answer. Never a pass.
    NoVerdict,
}

/// The reviewer's part of one Proving run.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Review {
    pub status: ReviewStatus,
    /// Plain words: nothing found, why it was skipped, or why there is no verdict.
    pub reason: String,
    #[serde(default)]
    pub findings: Vec<ReviewFinding>,
    /// The board's own run of the project's end-to-end suite just before the reviewer: skipped
    /// when no command is configured. `None` when the reviewer was not started.
    #[serde(default)]
    pub e2e: Option<CheckResult>,
    /// A person's override of a failed review. The findings stay as they were.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub overridden: Option<ChecklistOverride>,
    /// The review failed on the end-to-end suite alone: the reviewer gave no verdict, so nobody
    /// read the work and there is nothing a person may override.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub no_answer: bool,
    /// Criteria this run would have proved, with their evidence, had the review not failed. An
    /// override of the review records them.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub held: Vec<(u32, String)>,
    /// Whether a person may override this review now. Worked out for the card page only.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub can_override: bool,
    /// The checks phase the card has to be moved to first, when nothing else stands in the way of
    /// an override. Worked out for the card page only.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub override_in: Option<String>,
}

impl Review {
    /// Whether this leaves the run free to pass: the reviewer was not asked for, it ran and
    /// found nothing, or a person overrode what it found. Everything that can turn a failed run
    /// into a passed one asks this.
    pub fn clears(&self) -> bool {
        match self.status {
            ReviewStatus::Off | ReviewStatus::Passed => true,
            ReviewStatus::Failed => self.overridden.is_some() && !self.no_answer,
            ReviewStatus::Skipped | ReviewStatus::NoVerdict => false,
        }
    }
}

/// One Proving attempt: its ordered Check results and its Proof. Runs are numbered from 1 per card.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProvingRun {
    pub number: u32,
    pub at: u64,
    /// The checks phase it ran in. Empty for runs saved before this was recorded.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub phase: String,
    pub checks: Vec<CheckResult>,
    pub proofs: Vec<ProofItem>,
    /// The phase's written checklist, scored by a second agent. Empty when it has none.
    #[serde(default)]
    pub checklist: Vec<ChecklistResult>,
    /// The criteria judge's verdict on each criterion Proof claimed evidence for. Empty when the
    /// phase does not judge, the judge did not run, or the run was saved before judging existed.
    #[serde(default)]
    pub verdicts: Vec<CriterionJudgement>,
    /// The reviewer's part. `None` for a phase that is not a checks phase and for runs saved
    /// before there was a reviewer.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub review: Option<Review>,
    /// True only when every Check passed and no Proof failed.
    pub passed: bool,
    /// Plain words on what failed. Set when `passed` is false.
    pub explanation: Option<String>,
    /// Set when `passed` is false: whether the work or the environment failed.
    #[serde(default)]
    pub failure: Option<FailureClass>,
    /// An agent has worked on the card since this run, so it says nothing about that work.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub superseded: bool,
}

/// Everything the board keeps about a card's Proving.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct ProvingRecord {
    pub runs: Vec<ProvingRun>,
    /// Times a failed run sent the card back to Building since the last pass or founder move.
    pub retries_used: u32,
    /// What failed last, for the next Building run's prompt. Taken when that run starts.
    #[serde(default)]
    pub feedback: Option<String>,
    /// Set when the retry limit was reached: the plain explanation shown as Needs you.
    #[serde(default)]
    pub stopped: Option<String>,
    /// Criteria the founder explicitly approved sending to review unproved (the PR lists them).
    #[serde(default)]
    pub approved_unproved: Vec<u32>,
}

/// What kind of evidence a Ticket must carry. Chosen in the plan, approved with it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ProofKind {
    /// Before and after screenshots.
    Ui,
    /// Before and after numbers from a production build.
    Performance,
    /// A failing-first test plus a query or record count.
    BehaviourOrData,
    None,
}

/// A card's own cost and turn caps. `None` keeps the project file's value.
#[derive(Debug, Clone, Copy, PartialEq, Default, Serialize, Deserialize)]
pub struct CapOverride {
    pub cost_usd: Option<f64>,
    pub max_turns: Option<u32>,
}

/// How one acceptance criterion of this Ticket is shown.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CriterionPlan {
    /// The criterion's number on the card.
    pub number: u32,
    /// The Proof kind that settles it; `None` means no automatic proof can.
    pub proof: ProofKind,
    /// For UI proof, the screenshot recipe that shows it.
    #[serde(default)]
    pub recipe: Option<String>,
}

/// A smaller Ticket proposed in place of one that is too big for one agent run.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ChildDraft {
    pub title: String,
    #[serde(default)]
    pub criteria: Vec<String>,
}

/// A plan as the planning agent proposes it.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct PlanDraft {
    /// The plan in plain words.
    pub summary: String,
    #[serde(default)]
    pub proof_kinds: Vec<ProofKind>,
    /// Which Proof settles each acceptance criterion.
    #[serde(default)]
    pub criteria: Vec<CriterionPlan>,
    /// Not empty when the Ticket is too big: the smaller Tickets to make instead.
    #[serde(default)]
    pub split: Vec<ChildDraft>,
    /// The Tickets that ship in one pull request with this card (this card included).
    /// Empty means this card ships alone.
    #[serde(default)]
    pub pr_group: Vec<CardId>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PlanState {
    /// Waiting for the founder.
    Proposed,
    Approved,
    /// Sent back with a note; the next planning run is told the note.
    Denied,
}

/// A card's plan, stored on the card for later phases to read: the summary (the build), the
/// Proof kinds and criteria links (Proving) and the PR grouping (the pull request).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Plan {
    pub summary: String,
    pub proof_kinds: Vec<ProofKind>,
    #[serde(default)]
    pub criteria: Vec<CriterionPlan>,
    #[serde(default)]
    pub split: Vec<ChildDraft>,
    /// Tickets sharing one pull request, this card included.
    pub pr_group: Vec<CardId>,
    pub state: PlanState,
    /// The founder's denial notes so far, oldest first.
    #[serde(default)]
    pub notes: Vec<String>,
    pub approved_at: Option<u64>,
}

/// Which way to move a card in the Ready order.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Direction {
    Up,
    Down,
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
    /// Stopped at a gate: the founder must decide before the run can resume.
    NeedsApproval,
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
    /// What the card's criteria judge and checklist scorer spent. Counts against the card's cost cap.
    #[serde(default)]
    pub side_cost_usd: f64,
    pub turns: u32,
    /// Plain words saying why the run ended, when it did not complete.
    pub reason: Option<String>,
    /// The latest progress lines, oldest first (bounded).
    pub progress: Vec<String>,
    /// Changed files in the card's diff that sit on gated paths (the gate badge).
    #[serde(default)]
    pub gated_paths: Vec<GatedPath>,
    /// The founder moved the card back into its build phase after this run, so the agent has to
    /// run again before the card moves on.
    #[serde(default)]
    pub rework: bool,
    /// The Project skills the latest run was given, by name.
    #[serde(default)]
    pub skills: Vec<String>,
    /// The Worker's brief; the card's run is a Worker's while this is set.
    #[serde(default)]
    pub brief: Option<String>,
}

/// A changed file that matches a gate pattern from the project file.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct GatedPath {
    pub gate: Gate,
    pub path: String,
}

/// An action the guard stopped and the founder has to decide on.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PendingApproval {
    pub gate: Option<Gate>,
    /// The blocked command or tool call, as the agent asked for it.
    pub action: String,
    /// What it is and why it stopped, in plain words.
    pub explanation: String,
    pub at: u64,
}

/// What the board remembers about one card's gate decisions.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct CardGates {
    pub pending: Option<PendingApproval>,
    pub grants: Vec<Grant>,
    pub denied: Vec<DeniedAction>,
    /// Plain lines to tell the agent on its next run (denial notes).
    pub notes: Vec<String>,
}

/// The founder's choice on a blocked action. There is no always-approve.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum GateDecision {
    /// Let this one action through on the next run.
    ApproveOnce,
    /// Let everything under this gate through for the rest of this card.
    ApproveForCard,
    /// Keep it blocked and tell the agent why.
    Deny { note: String },
}

/// Who asks for a move. The founder can always move a card; an agent only along allowed edges.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Mover {
    Founder,
    Agent,
}

/// Where an acceptance criterion stands.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CriterionState {
    #[default]
    Pending,
    Proved,
    Unproved,
    NotApplicable,
}

impl CriterionState {
    pub fn label(self) -> &'static str {
        match self {
            Self::Pending => "pending",
            Self::Proved => "proved",
            Self::Unproved => "unproved",
            Self::NotApplicable => "not applicable",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct CriterionProgress {
    pub state: CriterionState,
    /// A link to the proof (screenshot, metric, run).
    pub evidence: Option<String>,
}

/// One numbered acceptance criterion as the card page shows it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Criterion {
    pub number: u32,
    pub text: String,
    pub state: CriterionState,
    pub evidence: Option<String>,
}

/// What a timeline entry records.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum TimelineKind {
    /// What the Orchestrator would do with the card, and why.
    Decision,
    /// The Orchestrator started a Worker on the card.
    WorkerStarted,
    /// A Worker reported progress through its own tool.
    WorkerReport,
    /// A question was asked on the card: by a Worker of the Orchestrator, or by the Orchestrator of the founder.
    QuestionAsked { id: u64 },
    /// A question on the card was answered.
    QuestionAnswered { id: u64 },
    /// The card was put in Later, or taken up again.
    Later,
    /// A board tool call the engine refused.
    ToolRefused { by: crate::Actor, tool: String },
    Moved { from: Phase, to: Phase, by: Mover },
    /// A person marked their task in `phase` done; the card moved on.
    TaskDone { phase: Phase },
    /// A wait in `phase` ended; `file` is the file that appeared, none when a person marked it done.
    WaitEnded { phase: Phase, file: Option<String> },
    /// A move that was asked for and not allowed. The card stayed in `from`.
    MoveRefused { from: Phase, to: Phase, by: Mover, reason: String },
    Captured,
    Imported,
    Promoted,
    Comment,
    CriterionUpdated,
    CommentsDelivered,
    RunStarted,
    RunProgress,
    RunEnded,
    RunCapReached,
    /// A run changed the Card's folder; the version before it is kept.
    VersionKept,
    /// The founder put the Card's folder back to an earlier version.
    VersionRestored,
    /// The guard blocked an action (asking, refused outright, or the guard itself failed).
    GateBlocked,
    /// The founder decided on a blocked action.
    GateDecision,
    PlanDrafted,
    PlanApproved,
    PlanDenied,
    ProvingStarted,
    /// One Check finished (passed, failed or skipped).
    CheckFinished,
    /// A piece of Proof was stored.
    ProofRecorded,
    ProvingPassed,
    ProvingFailed,
    /// A Proving run stopped by the machine or the project file, not the work: no retry was spent.
    EnvironmentProblem,
    /// A failed run sent the card back to Building for another try.
    SentBack,
    /// The founder sent the card to review with unproved criteria, on purpose.
    UnprovedApproved,
    /// The board opened the draft pull request (on the Review card and every Ticket it carries).
    PullRequestOpened,
    /// A rework: the board edited the same pull request to show the latest run.
    PullRequestUpdated,
    /// Something about the pull request did not go through but did not fail it (an image).
    PullRequestWarning,
    /// The founder approved the gated paths of a pull request before merging.
    MergeGateApproved,
    /// The founder merged the pull request.
    PullRequestMerged,
    /// The founder's merge into the local base branch, with no GitHub repo.
    MergedLocally,
    /// A test Card reached delivery; the board delivered nothing.
    DeliverySkipped,
    /// A person delivered the Card by saving its files to a folder.
    SavedToFolder,
    /// A save stopped because a file was already there and no one had said yes.
    SaveHeld,
    /// GitHub refused the merge; the card keeps its place.
    MergeRefused,
    /// The founder sent a pull request back with changes to make.
    ChangesRequested,
    /// The founder changed this card's cost or turn cap.
    CapsChanged,
    /// A worktree could not be torn down after a merge.
    TeardownFailed,
    /// Written by the old Autopilot; kept so boards saved with it still load. Nothing writes it now.
    Autopilot,
    /// The app closed while this card ran; the board put it right at the next start.
    Recovered,
}

/// One kept version of a Card's folder (a project without Git). Newest first when listed.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FolderVersion {
    /// Stable id, what `RestoreVersion` names.
    pub id: String,
    /// Unix seconds, from the injected clock.
    pub at: u64,
    /// Why it was kept, in plain words ("After a run", "Before restoring v1").
    pub label: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TimelineEntry {
    /// Unix seconds, from the injected clock.
    pub at: u64,
    pub kind: TimelineKind,
    pub text: String,
    /// Comments only: true once passed to an agent run.
    #[serde(default)]
    pub delivered: bool,
}

/// One column of the Kanban view.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct KanbanColumn {
    /// The Workflow's name for the phase; "Inbox" first and "Done" last.
    pub name: String,
    /// What the phase does; none for Inbox and Done.
    pub step: Option<crate::workflow::StepType>,
    /// The phase drafts a plan that a person approves before the card moves on.
    #[serde(default)]
    pub plan: bool,
    /// A wait phase: what it waits for, in words.
    #[serde(default)]
    pub waiting_for: Option<String>,
    /// The phase this column stands for: its name.
    pub phase: Phase,
    /// Cards in the column. Those waiting to start come last, in the order they will start.
    pub cards: Vec<Card>,
    /// The cards in `cards` that are approved and waiting for their turn, in start order.
    #[serde(default)]
    pub waiting: Vec<CardId>,
}

/// The Kanban view: Inbox, the Workflow's phases and Done, in order, and how many cards need the founder.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Kanban {
    /// When each card entered its current phase and status.
    #[serde(default)]
    pub since: std::collections::BTreeMap<CardId, u64>,
    /// The Workflow these columns belong to.
    #[serde(default)]
    pub workflow: String,
    /// Every Workflow the project has: the default first, then the rest by name.
    #[serde(default)]
    pub workflows: Vec<String>,
    pub columns: Vec<KanbanColumn>,
    /// How many cards, across every Workflow, need the founder.
    pub need_you: usize,
    /// Inbox cards the board cannot place; they show in every Workflow's Inbox.
    #[serde(default)]
    pub conflicts: Vec<LabelConflict>,
}

/// An Inbox card whose labels match more than one Workflow.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LabelConflict {
    pub card: CardId,
    /// Names both Workflows and the fix.
    pub reason: String,
}

/// Everything the card page shows for one card.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CardPage {
    pub card: Card,
    pub criteria: Vec<Criterion>,
    pub timeline: Vec<TimelineEntry>,
    /// The Workflow the card follows as a state diagram, with the route it has taken. None when
    /// the board cannot tell which Workflow that is.
    #[serde(default)]
    pub diagram: Option<crate::CardDiagram>,
    /// Comments not yet passed to an agent run.
    pub pending_comments: Vec<TimelineEntry>,
    /// Questions asked on this card, oldest first.
    #[serde(default)]
    pub questions: Vec<crate::Question>,
    /// Of those, the ones waiting for the founder's answer.
    #[serde(default)]
    pub questions_for_founder: Vec<crate::Question>,
    /// The rest the founder may read: answered ones, and a Worker's not yet passed on. A Worker's
    /// question the Orchestrator passed to the founder shows once, as the founder's.
    #[serde(default)]
    pub questions_earlier: Vec<crate::Question>,
    /// For a Review card, the Tickets it carries.
    pub carries: Vec<Card>,
    /// The blocked action waiting for the founder, when the card needs an approval.
    pub pending_approval: Option<PendingApproval>,
    /// The gate badge: changed files on gated paths. Empty means no badge.
    pub gated_paths: Vec<GatedPath>,
    /// The card's plan, once one has been drafted.
    pub plan: Option<Plan>,
    /// When the card entered its current phase and status.
    #[serde(default)]
    pub since: u64,
    /// The phases you can move the card to now.
    #[serde(default)]
    pub moves: Vec<MoveOption>,
    /// The issue's text as the board holds it; empty when the card has no issue yet.
    #[serde(default)]
    pub body: String,
    /// The card's issue on GitHub, once it has one.
    #[serde(default)]
    pub issue_url: Option<String>,
    /// Where the card's own agent run stands, once it has had one.
    #[serde(default)]
    pub run: Option<RunSummary>,
    /// Proving runs: Check results with logs, Proof, retries and why it stopped.
    pub proving: Option<ProvingRecord>,
    /// The pull request this card is (a Review card) or ships in (a Ticket), once opened.
    #[serde(default)]
    pub pull_request: Option<crate::pr::PullRequest>,
    /// For a Review card: every gated path its Tickets touch has the founder's approval for
    /// merging (also true when there is nothing gated).
    #[serde(default)]
    pub merge_gate_approved: bool,
    /// For a Retro card: the report, figures, proposals and re-measures.
    #[serde(default)]
    pub retro: Option<crate::retro::RetroRecord>,
    /// A newer version of the card's Workflow exists than the one it started with.
    #[serde(default)]
    pub workflow_update: Option<WorkflowUpdate>,
    /// The person's task the card waits on, with the phase's instructions.
    #[serde(default)]
    pub task: Option<PersonTask>,
    /// The question the Workflow asks the person who approves, when the approval phase has one.
    #[serde(default)]
    pub approval_question: Option<PersonTask>,
    /// What the card waits for in a wait phase.
    #[serde(default)]
    pub waiting_for: Option<WaitingFor>,
    /// Set on a test Card: the Workflow it was made to try. It delivers nothing.
    #[serde(default)]
    pub test_workflow: Option<String>,
    /// A project without Git: the kept versions of the Card's folder, newest first. Empty otherwise.
    #[serde(default)]
    pub versions: Vec<FolderVersion>,
    /// Set while the card waits for a person to deliver it by saving to a folder.
    #[serde(default)]
    pub save_delivery: Option<SaveDelivery>,
    /// The card waits for the founder to merge it into the local base branch (no GitHub repo).
    pub local_merge: bool,
    /// At an approval: the files the phases since the last approval named as their evidence.
    #[serde(default)]
    pub proof_files: Vec<PhaseProofFile>,
}

/// A phase the card can be moved to, and what the move passes over.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MoveOption {
    pub phase: Phase,
    /// Phases between here and there that the card would not go through.
    pub skips: Vec<String>,
}

/// What the card offers after a run: whether it can be resumed or its worktree thrown away.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RunSummary {
    pub state: RunState,
    /// A worktree and a stored session exist, so the run can carry on where it stopped.
    pub resumable: bool,
    /// There is a worktree. A new run needs it resumed or torn down first.
    pub has_worktree: bool,
    /// The worktree may be torn down: not running, and not a Card's own folder.
    pub discardable: bool,
    /// Plain words saying why the run ended, when it did not complete.
    pub reason: Option<String>,
    /// The Project skills this run was given, by name.
    #[serde(default)]
    pub skills: Vec<String>,
    /// What the Orchestrator told the Worker to do, as the Worker received it. `None` for a run
    /// the founder started.
    pub brief: Option<String>,
}

/// A delivery that saves to a folder, as shown on the card.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SaveDelivery {
    pub phase: Phase,
    /// The folder a person chose for this phase, if they have.
    pub folder: Option<String>,
}

/// One file a phase named as its evidence, read from the Card's own folder.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PhaseProofFile {
    pub phase: Phase,
    /// The name as the phase wrote it, relative to the Card's folder.
    pub name: String,
    /// The file is not in the Card's folder.
    pub missing: bool,
    /// What the file says (cut at 64 KB); `None` when it is missing.
    pub text: Option<String>,
    #[serde(default)]
    pub truncated: bool,
}

/// What a card in a wait phase is waiting for, as shown on the board and the card.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct WaitingFor {
    pub phase: Phase,
    /// What is being waited for, in the phase's own words.
    pub description: String,
    /// The file whose appearance in the Card's folder ends the wait, if the phase names one.
    pub file: Option<String>,
}

/// A phase only a person can do, as shown on the card.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PersonTask {
    pub phase: Phase,
    pub instructions: String,
}

/// An offer to move a started Card to the current version of its Workflow.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct WorkflowUpdate {
    /// The Workflow's name.
    pub workflow: String,
    /// The phase the Card would land in.
    pub lands_in: Phase,
    /// The skills whose text differs between the Card's version and the current one.
    #[serde(default)]
    pub changed_skills: Vec<String>,
    /// The Orchestrator's instructions for the Workflow differ between the Card's version and
    /// the current one.
    #[serde(default)]
    pub instructions_changed: bool,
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
    /// GitHub's database id, which the sub-issue and dependency write endpoints take.
    /// Zero until the first pull has seen the issue.
    #[serde(default)]
    pub database_id: u64,
    /// The parent issue (the Spec this belongs to), by issue number.
    #[serde(default)]
    pub parent: Option<CardId>,
    /// Issues that must close first, by issue number.
    #[serde(default)]
    pub blocked_by: Vec<CardId>,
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
    /// Make `child` a sub-issue of `parent` (sent with the child's database id).
    AddSubIssue { parent: CardId, child: CardId },
    /// Make `blocker` block `issue` (sent with the blocker's database id).
    AddBlockedBy { issue: CardId, blocker: CardId },
    /// Close an issue (its card reached Done on the board).
    CloseIssue { issue: CardId },
    /// Reopen an issue (its card left Done on the board).
    ReopenIssue { issue: CardId },
}

#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct GithubSync {
    /// The connected repo as `owner/name`.
    pub repo: Option<String>,
    /// ETag of the last full issue list, sent back as a conditional request.
    pub etag: Option<String>,
    pub outbox: Vec<Write>,
    pub issues: std::collections::BTreeMap<CardId, IssueMirror>,
    /// Open or closed for every issue seen on the last pull, cards or not (blockers may
    /// be issues that are not cards).
    #[serde(default)]
    pub issue_states: std::collections::BTreeMap<CardId, IssueState>,
    /// The OAuth App's client id, saved from the connect dialog. A public value, not a secret.
    /// (The OAuth token itself is never here: it lives only in the token store.)
    #[serde(default)]
    pub client_id: Option<String>,
    /// Which issues become cards (see `sync.rs`). Default: only those labelled `inbox`.
    #[serde(default)]
    pub import_filter: crate::sync::ImportFilter,
    /// When and how the last pulls went, for the sidebar.
    #[serde(default)]
    pub sync_status: crate::sync::SyncStatus,
    /// Labels of every issue seen on the last full pull (issues without labels are absent),
    /// for the label picker and the import preview.
    #[serde(default)]
    pub issue_labels: std::collections::BTreeMap<CardId, Vec<String>>,
    /// Cards captured before any repo was connected: their ids are in the reserved local
    /// space and can never equal an issue number.
    #[serde(default)]
    pub local_cards: Vec<CardId>,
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
    /// When each listed card entered its current phase and status.
    #[serde(default)]
    pub since: std::collections::BTreeMap<CardId, u64>,
    pub needs_you: Vec<Card>,
    pub failed: Vec<Card>,
    pub inbox_ideas: Vec<Card>,
    pub ready: Vec<Card>,
    pub running: Vec<Card>,
    /// Idle cards in the Review phase: waiting for the founder to merge or send back.
    #[serde(default)]
    pub in_review: Vec<Card>,
    /// Questions the Orchestrator asked the founder and nobody has answered.
    #[serde(default)]
    pub questions: Vec<crate::Question>,
}

/// The project file shown in the board's editor.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ConfigFile {
    pub text: String,
    /// False when the repo has no file yet and `text` is a draft.
    pub on_disk: bool,
}

/// A Project's Workflows as a list of phases, for reading. Built from the file the board runs.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct WorkflowOutline {
    /// False when the repo has no `workflow.toml` and these are the built-in Workflow.
    pub on_disk: bool,
    /// By name. Empty when the file cannot be read; `problems` then says why.
    pub workflows: Vec<WorkflowSummary>,
    /// Everything wrong with the file, in plain words.
    pub problems: Vec<String>,
    /// The problems not about one phase: shown above the list. The rest sit on their phase.
    #[serde(default)]
    pub file_problems: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct WorkflowSummary {
    pub name: String,
    /// The Workflow a Card takes when no label picks another.
    pub is_default: bool,
    /// A Card with one of these labels takes this Workflow.
    pub labels: Vec<String>,
    /// The Workflow this one is based on, when it has one. `phases` is the combined result.
    #[serde(default)]
    pub base: Option<String>,
    /// When it creates Cards by itself: how often, and the next date. Absent when it does not.
    #[serde(default)]
    pub schedule: Option<crate::schedule::ScheduleSummary>,
    pub phases: Vec<PhaseSummary>,
    /// The phases and the paths between them, to draw.
    #[serde(default)]
    pub diagram: crate::Diagram,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PhaseSummary {
    pub name: String,
    pub step: crate::workflow::StepType,
    /// Whether a person must say so before the card leaves.
    pub waits: bool,
    /// Where a failure goes; none means it stops and asks.
    pub on_fail: Option<FailRoute>,
    /// The skill an agent phase starts with.
    #[serde(default)]
    pub skill: Option<String>,
    /// Where that old-style `skill` stands, with a project folder known (`workflow_outline_in`):
    /// found in the Project, installed here, or nowhere (flagged). Absent when there is none.
    #[serde(default)]
    pub legacy_skill: Option<crate::LegacySkill>,
    /// The Project skills an agent phase gives its run.
    #[serde(default)]
    pub skills: Vec<String>,
    /// The instructions an agent phase adds to the card's text.
    #[serde(default)]
    pub prompt: Option<String>,
    /// What an agent phase is for. An older `prompt` shows here until the goal is saved.
    #[serde(default)]
    pub goal: Option<String>,
    /// How to tell an agent phase is done. Judged by the Orchestrator; never a Check.
    #[serde(default)]
    pub done_when: Option<String>,
    /// The file a wait phase ends on.
    #[serde(default)]
    pub file: Option<String>,
    /// Where an agent, checks, task or wait phase may go next, in order. Empty: the next phase.
    #[serde(default)]
    pub paths: Vec<crate::workflow::PhasePath>,
    /// Where an approval leads when approved. Absent: the next phase.
    #[serde(default)]
    pub approved: Option<String>,
    /// Where an approval leads when changes are requested. Absent: the nearest agent phase before.
    #[serde(default)]
    pub changes: Option<String>,
    /// The question an agent or checks phase asks the founder when its work is done.
    #[serde(default)]
    pub question: Option<crate::workflow::PhaseQuestion>,
    /// Whether a checks phase runs the reviewer after everything else has passed.
    #[serde(default)]
    pub review: bool,
    /// The settings the editor offers for this phase: only what its Step type uses.
    #[serde(default)]
    pub editable: Vec<PhaseField>,
    /// What is wrong with this phase, in plain words.
    #[serde(default)]
    pub problems: Vec<String>,
    /// Settings in which this phase differs from the base (their names in the file); empty when
    /// the Workflow has no base or the phase is the base's.
    #[serde(default)]
    pub changed: Vec<String>,
}

/// A setting of a phase the editor can change.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PhaseField {
    Name,
    Skill,
    Skills,
    Prompt,
    /// What an agent phase is for.
    Goal,
    /// How to tell an agent phase is done.
    DoneWhen,
    /// The file a wait phase ends on.
    File,
    /// Whether a person must say so before the card leaves.
    Wait,
    /// The earlier phase a failure goes back to.
    ReturnTo,
    Retries,
    /// The destinations, in order, with their conditions.
    Paths,
    /// Where an approval leads when approved.
    Approved,
    /// Where an approval leads when changes are requested.
    Changes,
    Question,
    /// Whether a checks phase runs the reviewer.
    Review,
}

/// One change to one phase of one Workflow in the file's text.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PhaseEdit {
    pub workflow: String,
    /// The phase's position in its Workflow.
    pub phase: usize,
    pub change: PhaseChange,
}

/// A change to the shape of one Workflow: which phases it has and in what order.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ShapeEdit {
    pub workflow: String,
    pub change: ShapeChange,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "change", rename_all = "snake_case")]
pub enum ShapeChange {
    /// A new phase of this Step type at position `at` (the end, but before a closing delivery, when absent).
    Add { step: crate::workflow::StepType, at: Option<usize> },
    Remove { phase: usize },
    /// Take the phase at `from` and put it at position `to` (counted after it is taken out).
    Move { from: usize, to: usize },
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "field", content = "value", rename_all = "snake_case")]
pub enum PhaseChange {
    Name(String),
    Skill(Option<String>),
    /// The Project skills an agent phase gives its run; empty removes the setting.
    Skills(Vec<String>),
    Prompt(Option<String>),
    Goal(Option<String>),
    DoneWhen(Option<String>),
    File(Option<String>),
    Wait(bool),
    ReturnTo(Option<String>),
    Retries(Option<u32>),
    /// Every destination, in the order they are tried; empty removes the list.
    Paths(Vec<crate::workflow::PhasePath>),
    Approved(Option<String>),
    Changes(Option<String>),
    /// The phase's question for the founder; `None`, or a blank `ask`, removes it.
    Question(Option<crate::workflow::PhaseQuestion>),
    Review(bool),
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FailRoute {
    pub back_to: String,
    pub retries: Option<u32>,
}

/// Everything a client can ask the engine to do.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum Command {
    /// Turn the Orchestrator on or off for the project (`repo` is the local checkout).
    SetOrchestrator { repo: String, enabled: bool },
    /// The agent the Orchestrator runs on, from its next wake. The founder's only: no board tool.
    SetOrchestratorAgent { agent: String },
    /// The model the Orchestrator uses when it runs on `agent`; empty means the agent's default.
    SetOrchestratorModel { agent: String, model: String },
    /// What its own turns may cost per day; `None` removes the limit. The founder's only.
    SetOrchestratorLimit { cents: Option<u64> },
    /// One Orchestrator turn, blocking.
    WakeOrchestrator { repo: String },
    /// The founder answers a question the Orchestrator asked on a Card. Wakes the Orchestrator.
    AnswerQuestion { question: u64, text: String },
    /// The founder gives the Orchestrator a standing instruction. Recorded, wakes it and goes into
    /// every later turn.
    SendInstruction { text: String },
    /// The founder asks what is stuck. The board answers at once and the Orchestrator is woken.
    AskWhatIsStuck,
    /// Put a card in or out of Later. Only its owner does this.
    SetLater { card: CardId, later: bool },
    /// A board tool called by an agent actor; `input` is the call's JSON arguments. Answered by
    /// `Event::ToolAnswered`.
    ToolCall { actor: crate::Actor, tool: String, input: String },
    /// Capture a thought as an Idea card (creates the GitHub issue).
    CaptureIdea { title: String },
    /// Connect a repo (`owner/name`) through the existing `gh` login.
    ConnectRepo { repo: String },
    /// Connect a folder on this computer as the Project, Git repository or not. Cards of a folder
    /// that is not a Git repository run in a folder of their own, with no GitHub, branch or pull request.
    ConnectFolder { folder: String },
    /// One pull: send pending writes, fetch issues if changed, import `inbox` issues, merge.
    Sync,
    /// Choose which issues become cards. The next pull starts from scratch (no ETag).
    SetImportFilter { filter: crate::sync::ImportFilter },
    /// Edit a card's issue body on the board (sent to GitHub on the next sync).
    SetBody { card: CardId, body: String },
    /// Add a label to a card's issue (sent to GitHub on the next sync).
    AddLabel { card: CardId, label: String },
    /// Settle a flagged body conflict.
    ResolveBodyConflict { card: CardId, keep: BodyChoice },
    /// Promote an Idea to a Ticket. Needs at least one acceptance criterion; they are
    /// written into the issue body as a numbered list.
    PromoteToTicket { card: CardId, criteria: Vec<String> },
    /// Make `child` a sub-issue of `parent`; the parent becomes a Spec.
    AddSubIssue { parent: CardId, child: CardId },
    /// `blocker` must close before `card` can start.
    AddBlockedBy { card: CardId, blocker: CardId },
    /// Connect wizard: draft a project file for a repo. Writes nothing.
    ProposeConfig { repo: String },
    /// Approve the pending draft for a repo: writes the project file into it.
    ApproveConfig { repo: String },
    /// The founder's own edit of the project file. Refused when the text is not valid, or when
    /// the file on disk no longer reads `previous` (`None`: there was no file).
    SaveConfig { repo: String, text: String, previous: Option<String> },
    /// The founder saving `workflow.toml`. Refused when the board could not run it.
    SaveWorkflow { repo: String, text: String, previous: Option<String> },
    /// Run a card's agent in its own worktree. `repo` is the local checkout. Blocks until the
    /// run ends; progress arrives as events while it runs (see `Engine::dispatch_with`).
    StartRun { card: CardId, repo: String, prompt: Option<String> },
    /// Continue a stopped run from its stored session, in the same worktree.
    ResumeRun { card: CardId, repo: String },
    /// Remove the card's worktree and its private database.
    TeardownRun { card: CardId, repo: String },
    /// Put a Card's folder back to a kept version (a project without Git). The folder as it is now
    /// is kept first as a version of its own, so restoring loses nothing.
    RestoreVersion { card: CardId, repo: String, version: String },
    /// Move a card to a phase. The founder can always do this; an agent only moves a card
    /// forward along an allowed edge (or Proving back to Building), never through a gate.
    MoveCard { card: CardId, to: Phase, by: Mover },
    /// Move a card to a Kanban column, by its position in `Engine::kanban().columns`. Dropping a
    /// card from Planning on the build column sends it to wait there, which needs the plan
    /// approved; anywhere else it is `MoveCard` to the column's phase.
    MoveToColumn { card: CardId, column: usize, by: Mover },
    /// Set a criterion's state and evidence link; recorded on the timeline.
    SetCriterion { card: CardId, number: u32, state: CriterionState, evidence: Option<String> },
    /// Send an update or instruction. Recorded on the timeline and kept for the next agent run.
    AddComment { card: CardId, text: String },
    /// An agent run has taken the pending comments; the queue empties, the timeline stays.
    MarkCommentsDelivered { card: CardId },
    /// Make `review` a Review card carrying `tickets`.
    CarryTickets { review: CardId, tickets: Vec<CardId> },
    /// Decide on the action a run stopped at. The next `ResumeRun` carries the decision.
    DecideGate { card: CardId, decision: GateDecision },
    /// A person marks the task the card waits on done; the card moves on. Only a person does this.
    CompleteTask { card: CardId },
    /// A person ends the wait the card is in; the card moves on. Autopilot and the agent never do.
    CompleteWait { card: CardId },
    /// Look in each waiting card's folder for the file its wait names; a card whose file is there
    /// moves on. Dispatched by the shell's clock; reads folders, starts no run.
    CheckWaits,
    /// Run the planning agent on a card in Planning (in the repo checkout, no worktree). It
    /// drafts a plan with proposed Proof kinds and PR grouping, stored on the card. A
    /// denied plan is re-planned with the founder's notes.
    PlanCard { card: CardId, repo: String },
    /// Approve the card's proposed plan: stores it as approved and moves the card to Ready.
    ApprovePlan { card: CardId },
    /// Move a started card to the current version of its Workflow, landing in the phase the card page says.
    UseCurrentWorkflow { card: CardId },
    /// The founder takes a Ticket as it is written, with no planning run: the issue is the plan.
    /// Needs acceptance criteria. Moves it from Inbox or Planning to Ready, running the Proof
    /// kinds given (none by default). No criterion is linked to a Proof, so the founder judges
    /// each one at review.
    ApproveAsWritten { card: CardId, #[serde(default)] proof_kinds: Vec<ProofKind> },
    /// Send the proposed plan back with a note; the card stays in Planning to be re-planned.
    DenyPlan { card: CardId, note: String },
    /// Move a card one place up or down the Ready order.
    MoveInReady { card: CardId, direction: Direction },
    /// Start Building on the top Ready cards whose blockers are all closed, up to the
    /// project's concurrency limit minus the runs already going.
    RunBuilder { repo: String },
    /// Run the project's ordered Checks and the plan's Proof kinds in the card's worktree. The
    /// card must be in Proving. Blocks until done; see `Engine::prepare_proving` for the
    /// three-step form. A failure sends the card back to Building up to `[limits] retries`,
    /// then stops it as Needs you.
    RunProving { card: CardId, repo: String },
    /// A person overrides a failed checklist item of a Proving run, with a note (required). The
    /// score is kept and the override recorded; a run whose only failures are overridden passes.
    OverrideChecklist { card: CardId, run: u32, item: u32, note: String },
    /// A person overrides a `does_not_show` verdict of a Proving run's criteria judge, with a note
    /// (required). The verdict is kept and the override recorded; a run whose only failures are
    /// overridden passes and the criteria judged `shows` are proved. Only a person can: no agent
    /// or Orchestrator tool does this.
    OverrideCriterion { card: CardId, run: u32, criterion: u32, note: String },
    /// A person overrides the failed review of a Proving run, with a note (required). The findings
    /// are kept and the override recorded; a run with nothing else failing passes. Only the latest
    /// run, not superseded, with the card in its checks phase and not running. Only a person can:
    /// no agent or Orchestrator tool does this, and the next Proving run reviews afresh.
    OverrideReview { card: CardId, run: u32, note: String },
    /// A person approves the commands of one phase as they stand in `workflow.toml`. Refused when
    /// the file no longer lists exactly these, so what is approved is what was shown. Until then
    /// the board runs none of them.
    ApproveCommands { repo: String, workflow: String, phase: String, commands: Vec<String> },
    /// A person enters or replaces a secret a Workflow's delivery names. It goes to the keychain
    /// and nowhere else; see `secrets.rs`.
    SetSecret { repo: String, name: String, value: crate::Secret },
    /// A person removes a stored secret. A delivery that needs it asks again.
    RemoveSecret { repo: String, name: String },
    /// Add a shared Workflow bundle (or plain Workflow file) to the project, under `name` when
    /// given, with its skills and Orchestrator instructions. Refused when it does not parse or the
    /// board cannot run it, when the name is taken, when a label is in use (unless `without_labels`),
    /// when a skill or the instructions are already here with other text, or when any file looks
    /// like it holds a credential; then nothing is written. Its commands stay unapproved.
    ImportWorkflow { repo: String, text: String, name: Option<String>, without_labels: bool },
    /// Create or edit a skill of the project: the folder `.claude/skills/<name>` with its
    /// `SKILL.md`. `previous` is the text the person opened (`None` when creating): creating never
    /// overwrites a skill, and an edit is refused when the file changed since. Refused for an
    /// invalid name, empty content and credential-like content (the message never repeats it).
    SaveSkill { repo: String, name: String, text: String, previous: Option<String> },
    /// Create or edit the Orchestrator's instructions for one Workflow: the file
    /// `.claude/orchestrator/<workflow>.md`. `previous` is the text the person opened (`None` when
    /// creating). Refused for an unknown Workflow, a file that changed since, and credential-like
    /// content (the message never repeats it). The text steers the Orchestrator; it cannot widen
    /// what it may do.
    SaveOrchestratorInstructions { repo: String, workflow: String, text: String, previous: Option<String> },
    /// Write a Template's skills into the project's `.claude/skills`. A skill the project already
    /// has under the same name is left exactly as it is and reported. This is the founder adding a
    /// Template, so it needs no approval. Event `TemplateSkillsAdded`.
    AddTemplateSkills { repo: String, template: String },
    /// Delete a skill's whole folder. Refused while a phase uses it, naming the phases, unless
    /// `even_if_used`.
    DeleteSkill { repo: String, name: String, even_if_used: bool },
    /// Copy a skill installed on this machine into the project's `.claude/skills`, with its
    /// supporting files. `name` is the installed skill's folder name or the name Claude Code
    /// invokes it by; `source` picks one when several places hold that name. Never overwrites a
    /// project skill of the same name (refused, nothing written) and refuses a skill holding
    /// something that looks like a credential, without repeating it.
    CopySkill { repo: String, name: String, source: Option<String> },
    /// The founder sends a Proving card to Review (the PR ready gate). With a criterion still
    /// pending or unproved this is refused unless `approve_unproved` is true; the approval is
    /// recorded on the timeline.
    SendToReview { card: CardId, approve_unproved: bool },
    /// After Proving and the founder's send to review: the board (not the agent) pushes the
    /// branch and opens one draft pull request for this Ticket and the Tickets its plan groups
    /// with it. A Review card is created for it, carrying them. `repo` is the local checkout.
    OpenPullRequest { card: CardId, repo: String },
    /// A rework finished: push again and edit the same pull request so its body shows the
    /// latest run and collapses the earlier ones. `card` is the Review card or a carried Ticket.
    UpdatePullRequest { card: CardId, repo: String },
    /// The founder approves the gate badge on a Review card: the gated paths its Tickets touch
    /// right now. Recorded on the timeline. Without it a gated diff cannot be merged.
    ApproveMergeGate { card: CardId },
    /// The founder merges a Review card's pull request, with the merge method the project file
    /// sets for its target branch. Only the founder issues this; an agent has no way to. GitHub
    /// branch protection is still the real guard: if GitHub refuses, the refusal is shown on
    /// the card and nothing changes. After a merge the carried Tickets are Shipped and their
    /// issues closed.
    MergePullRequest { card: CardId, repo: String },
    /// The founder's click only, with no GitHub repo connected: merge the card's branch (and its
    /// group's) into the local base branch.
    MergeLocally { card: CardId, repo: String },
    /// A person chooses the folder a save-to-folder delivery phase saves to. It is kept on the
    /// board, not in the Workflow file.
    ChooseDestination { phase: String, folder: String },
    /// A person delivers a Card waiting at the approval phase before a save-to-folder delivery:
    /// the board copies the Card's files into `folder` (or the phase's chosen folder). An
    /// existing file is replaced only with `overwrite`; without it the save stops and lists them.
    SaveToFolder { card: CardId, repo: String, folder: Option<String>, overwrite: bool },
    /// The founder asks for changes on a pull request: the board gathers its new review
    /// comments and `note`, and sends the Ticket whose branch it is back to Building with them.
    /// `card` is the Review card or a carried Ticket.
    RequestChanges { card: CardId, note: String },
    /// Set one card's own cost and turn caps, instead of the project file's.
    SetCardCaps { card: CardId, cost_cents: Option<u64>, max_turns: Option<u32> },
    /// Try a Workflow end to end: a test Card in the Inbox that follows the named Workflow through
    /// every phase. Nothing is delivered (no pull request, no merge, no GitHub write), and it stays
    /// out of Activity. `repo` is the project folder.
    StartTestCard { repo: String, workflow: String },
    /// The schedule clock: create a Card for each Workflow whose schedule is due (one, however many
    /// dates passed while the app was closed). The shell sends it on its own tick. `repo` is the project folder.
    RunSchedules { repo: String },
    /// Pause or resume a Workflow's schedule. Resuming does not make up the dates skipped.
    SetSchedulePaused { repo: String, workflow: String, paused: bool },
    /// Remove a test Card and what it created (its worktree, its records). Refused for any other Card.
    RemoveTestCard { card: CardId, repo: String },
    /// Create a Retro card now and run the Retro agent over the board's records. `repo` is the
    /// local checkout holding `factory.toml`. Blocks until done.
    RunRetroNow { repo: String },
    /// The clock tick: runs a Retro if two weeks have passed since the last one, otherwise does
    /// nothing.
    Tick { repo: String },
    /// Add one proposal to a Retro. Refused (an error) when it links no evidence: at least two
    /// cards, or one card with a severe incident.
    AddProposal { retro: CardId, proposal: crate::retro::ProposalDraft },
    /// Approve one proposal of a Retro. Its metric's baseline is taken now.
    ApproveProposal { retro: CardId, number: u32 },
    /// Reject one proposal of a Retro. It is remembered and not proposed again.
    RejectProposal { retro: CardId, number: u32 },
    /// Take back a decision on a proposal, while nothing has been made from it.
    ReopenProposal { retro: CardId, number: u32 },
    /// Ship the approved proposals for one project: one card carries the change, an agent run
    /// in a worktree makes it, then it goes through Proving and one pull request like any card.
    ShipApprovedProposals { retro: CardId, repo: String },
    /// Start Sign in with GitHub (OAuth Device Flow): ask GitHub for a one-time code.
    StartGithubLogin,
    /// Poll the sign-in once. On approval the token goes to the token store, never to the board.
    PollGithubLogin,
    /// Forget a sign-in under way.
    CancelGithubLogin,
    /// Remove the OAuth token. The gh login, if any, is untouched.
    SignOutGithub,
    /// Save the OAuth App's public client id (an empty id clears it).
    SetGithubClientId { client_id: String },
}

/// Everything that happened because of a command.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum Event {
    OrchestratorSet { enabled: bool },
    OrchestratorSettingsChanged,
    QuestionAnswered { card: CardId, question: u64 },
    InstructionRecorded,
    /// Each Card that cannot go on by itself, with its reason.
    StuckReported { stuck: Vec<crate::StuckCard> },
    ToolAnswered { actor: crate::Actor, tool: String, text: String, is_error: bool },
    OrchestratorTurnEnded { failure: Option<String> },
    /// Its spend today reached the daily limit; it runs again tomorrow.
    OrchestratorLimitReached { message: String },
    CardCaptured { card: Card },
    RepoConnected { repo: String },
    FolderConnected { folder: String, git: bool },
    /// A card was created from an `inbox` issue.
    IdeaImported { card: Card },
    /// The body changed on both sides; the board's body was kept and GitHub's is held aside.
    BodyConflictFlagged { card: CardId },
    /// A sync finished. `error` is set if sending writes stopped early; the rest stay queued.
    Synced { imported: usize, pending_writes: usize, error: Option<String> },
    ConfigProposed { draft: ConfigDraft },
    ConfigApproved { repo: String, path: String },
    CommandsApproved { workflow: String, phase: String, commands: Vec<String> },
    /// A secret was stored or replaced. Never carries the value.
    SecretStored { name: String },
    SecretRemoved { name: String },
    /// A shared Workflow was added to the project's `workflow.toml`, with the skills (names) and
    /// Orchestrator instructions its bundle brought.
    WorkflowImported { repo: String, workflow: String, skills: Vec<String>, instructions: bool },
    /// A skill was created or edited in the project's `.claude/skills`.
    SkillSaved { repo: String, name: String },
    /// The Orchestrator's instructions for a Workflow were created or edited.
    OrchestratorInstructionsSaved { repo: String, workflow: String },
    SkillDeleted { repo: String, name: String },
    /// A Template's skills were written; `clashes` are the names the project already had and kept.
    TemplateSkillsAdded { repo: String, template: String, added: Vec<String>, clashes: Vec<String> },
    /// An installed skill was copied into the project. `skipped` lists files that are not text and were left out.
    SkillCopied { repo: String, name: String, files: Vec<String>, skipped: Vec<String> },
    RunStarted { card: CardId, worktree: String, database: String, resumed: bool },
    /// One live line of the agent's progress.
    RunProgress { card: CardId, text: String },
    /// The run ended. `reason` is set unless it completed.
    RunEnded { card: CardId, state: RunState, reason: Option<String> },
    RunTornDown { card: CardId },
    /// A Card's folder was put back to an earlier version. The state it had before is kept too.
    VersionRestored { card: CardId, version: String },
    /// The guard blocked an action. `approvable` is false when there is nothing to decide
    /// (no merge power, the agent's own guard, a failed guard, an action already denied).
    GateBlocked { card: CardId, gate: Option<Gate>, action: String, explanation: String, approvable: bool },
    GateDecided { card: CardId, decision: GateDecision },
    TaskDone { card: CardId, phase: Phase },
    /// A wait ended, by a person or because its file appeared.
    WaitEnded { card: CardId, phase: Phase, by_file: bool },
    CardMoved { card: CardId, from: Phase, to: Phase, by: Mover },
    /// An agent asked for a move the rules do not allow. Nothing moved; the timeline has it.
    MoveRefused { card: CardId, from: Phase, to: Phase, reason: String },
    CommentAdded { card: CardId, at: u64 },
    PlanDrafted { card: CardId },
    PlanApproved { card: CardId },
    PlanDenied { card: CardId, note: String },
    ReadyReordered { card: CardId },
    /// The builder chose these cards to start, top of Ready first.
    BuilderPicked { cards: Vec<CardId> },
    /// A Proving run ended. `explanation` is set when it did not pass.
    ProvingEnded { card: CardId, run: u32, passed: bool, explanation: Option<String> },
    /// A draft pull request was opened; `review` is its Review card.
    PullRequestOpened { review: CardId, url: String, tickets: Vec<CardId> },
    /// A test Card was made to try a Workflow.
    TestCardStarted { card: Card, workflow: String },
    /// A schedule created a Card.
    ScheduledCardCreated { card: Card, workflow: String },
    /// A schedule was paused or resumed.
    SchedulePaused { workflow: String, paused: bool },
    /// A test Card and what it created were removed.
    TestCardRemoved { card: CardId },
    /// A test Card reached a delivery and nothing was delivered.
    DeliverySkipped { card: CardId },
    /// The Card's files were saved to a folder and the Card is Done.
    SavedToFolder { card: CardId, folder: String, files: Vec<String> },
    /// Files already in the folder would be replaced. Nothing was saved; saying yes saves them.
    SaveNeedsYes { card: CardId, existing: Vec<String> },
    /// A person chose where a delivery phase saves.
    DestinationChosen { phase: String, folder: String },
    /// The same pull request was edited after a rework.
    PullRequestUpdated { review: CardId, url: String },
    /// GitHub refused something (an image upload); the pull request itself went through.
    PullRequestWarning { review: CardId, text: String },
    /// The founder approved the gate badge of a pull request.
    MergeGateApproved { review: CardId },
    /// The pull request was merged by the founder; these Tickets are Shipped.
    PullRequestMerged { review: CardId, method: String, tickets: Vec<CardId> },
    MergedLocally { card: CardId, base: String, method: String, tickets: Vec<CardId> },
    /// GitHub refused the merge (branch protection, a failing check). Nothing changed.
    MergeRefused { review: CardId, reason: String },
    /// A pull request was sent back; `card` is the Ticket now in Building.
    ChangesRequested { review: CardId, card: CardId },
    CardCapsSet { card: CardId },
    /// An approved plan split a Ticket: it is now a Spec with these child Tickets.
    TicketSplit { spec: CardId, tickets: Vec<CardId> },
    /// A Retro ran: how many proposals it holds and how many the board refused.
    RetroFinished { card: CardId, proposals: usize, refused: usize },
    ProposalDecided { retro: CardId, number: u32, approved: bool },
    /// The approved changes of a Retro are being made on this card.
    RetroChangesStarted { retro: CardId, ticket: CardId },
    /// A card newly needs the founder: an approval, a failure, a plan, or ready to send to review.
    NeedsYou { card: CardId, reason: String },
    /// A sign-in started: the code to type on GitHub.
    GithubLoginStarted { login: crate::auth::LoginStart },
    /// One poll of a sign-in under way.
    GithubLoginPolled { poll: crate::auth::LoginPoll },
    GithubSignedOut,
    GithubClientIdSaved { saved: bool },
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
    /// A command could not start, a service is unreachable or a recipe is missing: not the work's fault.
    #[error("{0}")]
    Environment(String),
}

impl Command {
    /// The project folder this command names, if any (not the `owner/name` of `ConnectRepo`).
    pub(crate) fn project_folder(&self) -> Option<&str> {
        match self {
            Command::ConnectFolder { folder: repo }
            | Command::ProposeConfig { repo }
            | Command::ApproveConfig { repo }
            | Command::SaveConfig { repo, .. }
            | Command::SaveWorkflow { repo, .. }
            | Command::ApproveCommands { repo, .. }
            | Command::SetSecret { repo, .. }
            | Command::RemoveSecret { repo, .. }
            | Command::ImportWorkflow { repo, .. }
            | Command::SaveSkill { repo, .. }
            | Command::SaveOrchestratorInstructions { repo, .. }
            | Command::DeleteSkill { repo, .. }
            | Command::AddTemplateSkills { repo, .. }
            | Command::CopySkill { repo, .. }
            | Command::StartRun { repo, .. }
            | Command::ResumeRun { repo, .. }
            | Command::TeardownRun { repo, .. }
            | Command::RestoreVersion { repo, .. }
            | Command::PlanCard { repo, .. }
            | Command::RunBuilder { repo }
            | Command::RunProving { repo, .. }
            | Command::OpenPullRequest { repo, .. }
            | Command::UpdatePullRequest { repo, .. }
            | Command::MergePullRequest { repo, .. }
            | Command::MergeLocally { repo, .. }
            | Command::SaveToFolder { repo, .. }
            | Command::StartTestCard { repo, .. }
            | Command::RunSchedules { repo }
            | Command::SetSchedulePaused { repo, .. }
            | Command::RemoveTestCard { repo, .. }
            | Command::RunRetroNow { repo }
            | Command::Tick { repo }
            | Command::ShipApprovedProposals { repo, .. }
            | Command::SetOrchestrator { repo, .. }
            | Command::WakeOrchestrator { repo } => Some(repo),
            _ => None,
        }
    }
}
