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
}

/// Progress of one Spec: shipped (closed or in Shipped) of total child Tickets.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SpecProgress {
    pub id: CardId,
    pub title: String,
    pub shipped: usize,
    pub total: usize,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Card {
    pub id: CardId,
    pub title: String,
    pub phase: Phase,
    #[serde(default)]
    pub status: Status,
    #[serde(default)]
    pub kind: CardKind,
    /// Unix seconds, from the injected clock.
    pub created_at: u64,
}

/// The whole board as the UI sees it. Serialisable so the shell can pass it through unchanged.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct BoardState {
    pub cards: Vec<Card>,
    /// The local mirror of GitHub: connected repo, sync cursor, pending writes, per-issue fields.
    #[serde(default)]
    pub github: GithubSync,
    /// Project files drafted by the connect wizard and waiting for approval.
    #[serde(default)]
    pub pending_configs: Vec<ConfigDraft>,
    /// Per-card timeline of recorded entries, oldest first.
    #[serde(default)]
    pub timelines: std::collections::BTreeMap<CardId, Vec<TimelineEntry>>,
    /// Proof state of each numbered criterion (absent means pending), by card then number.
    #[serde(default)]
    pub criteria: std::collections::BTreeMap<CardId, std::collections::BTreeMap<u32, CriterionProgress>>,
    /// Tickets each Review card carries.
    #[serde(default)]
    pub carries: std::collections::BTreeMap<CardId, Vec<CardId>>,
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
    Moved { from: Phase, to: Phase, by: Mover },
    /// A move that was asked for and not allowed. The card stayed in `from`.
    MoveRefused { from: Phase, to: Phase, by: Mover, reason: String },
    Captured,
    Imported,
    Promoted,
    Comment,
    CriterionUpdated,
    CommentsDelivered,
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
    pub phase: Phase,
    pub cards: Vec<Card>,
}

/// The Kanban view: seven phase columns in order, and how many cards need the founder.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Kanban {
    pub columns: Vec<KanbanColumn>,
    pub need_you: usize,
}

/// Everything the card page shows for one card.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CardPage {
    pub card: Card,
    pub criteria: Vec<Criterion>,
    pub timeline: Vec<TimelineEntry>,
    /// Comments not yet passed to an agent run.
    pub pending_comments: Vec<TimelineEntry>,
    /// For a Review card, the Tickets it carries.
    pub carries: Vec<Card>,}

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
    /// Idle cards in the Review phase: waiting for the founder to merge or send back.
    #[serde(default)]
    pub in_review: Vec<Card>,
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
    /// Move a card to a phase. The founder can always do this; an agent only moves a card
    /// forward along an allowed edge (or Proving back to Building), never through a gate.
    MoveCard { card: CardId, to: Phase, by: Mover },
    /// Set a criterion's state and evidence link; recorded on the timeline.
    SetCriterion { card: CardId, number: u32, state: CriterionState, evidence: Option<String> },
    /// Send an update or instruction. Recorded on the timeline and kept for the next agent run.
    AddComment { card: CardId, text: String },
    /// An agent run has taken the pending comments; the queue empties, the timeline stays.
    MarkCommentsDelivered { card: CardId },
    /// Make `review` a Review card carrying `tickets`.
    CarryTickets { review: CardId, tickets: Vec<CardId> },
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
    CardMoved { card: CardId, from: Phase, to: Phase, by: Mover },
    /// An agent asked for a move the rules do not allow. Nothing moved; the timeline has it.
    MoveRefused { card: CardId, from: Phase, to: Phase, reason: String },
    CommentAdded { card: CardId, at: u64 },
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
