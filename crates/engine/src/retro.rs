//! Retro: every two weeks (and on demand) the board looks back at its own records and proposes
//! small, evidence-backed changes, which the founder approves or rejects one at a time.
//!
//! - The Retro reads only stored records. [`digest`] builds a text digest of the board's
//!   timelines (gate blocks and denials, the founder's notes), Checks, phase durations and what
//!   happened to each pull request after review; that digest is the agent's whole input.
//! - The agent ends with a fenced `factory-retro` JSON block ([`parse_retro`], the same pattern
//!   as the plan run): a short report and proposals. The board refuses a proposal that does not
//!   link evidence (two cards, or one card with a severe incident), drops one the founder
//!   rejected before (matched by target and summary), keeps at most five, most severe first.
//! - Approved proposals ship with [`Command::ShipApprovedProposals`]: one Ticket-like card per
//!   project is created, an agent run in a worktree makes the change, and from there it is an
//!   ordinary card (Proving, the founder's send to review, one pull request and Review card,
//!   merge). A follow-up Idea target needs no change run: approving it captures the Idea.
//! - The next Retro re-measures every accepted change that shipped with the metric captured at
//!   acceptance (count of a kind of timeline entry per 14 days) and marks it kept, or proposes
//!   the revert as a proposal of its own.

use std::collections::BTreeMap;
use std::sync::Arc;

use serde::{Deserialize, Serialize};

use crate::ports::{AgentMessage, AgentRunner, RunOutcome, RunRequest};
use crate::runs::{card_env, database_name, gate_policy};
use crate::{
    BoardState, Card, CardGates, CardId, CardKind, Engine, EngineError, Event, IssueMirror, Mover, Phase, Plan,
    PlanState, ProofKind, Status, TimelineEntry, TimelineKind, Write,
};

/// A Retro looks back over this long, and the next is due this long after the last.
pub const PERIOD_SECS: u64 = 14 * 24 * 3600;
/// A Retro proposes at most this many changes.
pub const MAX_PROPOSALS: usize = 5;

/// What a proposal changes. Exactly one per proposal.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum ProposalTarget {
    /// One entry in a rules file such as CLAUDE.md.
    RulesEntry { file: String, entry: String },
    /// One setting in the project file (`factory.toml`).
    ProjectSetting { setting: String },
    /// A Check of the project: add, change or remove it.
    Check { name: String },
    /// A skill the agents use.
    Skill { name: String },
    /// A follow-up Idea for the Inbox; nothing is edited.
    FollowUpIdea { title: String },
}

impl ProposalTarget {
    pub fn key(&self) -> String {
        match self {
            Self::RulesEntry { file, entry } => format!("rules_entry:{file}#{entry}"),
            Self::ProjectSetting { setting } => format!("project_setting:{setting}"),
            Self::Check { name } => format!("check:{name}"),
            Self::Skill { name } => format!("skill:{name}"),
            Self::FollowUpIdea { title } => format!("follow_up_idea:{title}"),
        }
        .to_lowercase()
    }

    /// The target in plain words, for prompts and the card page.
    pub fn label(&self) -> String {
        match self {
            Self::RulesEntry { file, entry } => format!("the rules-file entry \"{entry}\" in {file}"),
            Self::ProjectSetting { setting } => format!("the project setting {setting} in factory.toml"),
            Self::Check { name } => format!("the Check \"{name}\""),
            Self::Skill { name } => format!("the skill \"{name}\""),
            Self::FollowUpIdea { title } => format!("a follow-up Idea \"{title}\""),
        }
    }

    fn is_blank(&self) -> bool {
        let parts: Vec<&String> = match self {
            Self::RulesEntry { file, entry } => vec![file, entry],
            Self::ProjectSetting { setting } => vec![setting],
            Self::Check { name } | Self::Skill { name } => vec![name],
            Self::FollowUpIdea { title } => vec![title],
        };
        parts.iter().any(|p| p.trim().is_empty())
    }
}

/// What kind of timeline entry a metric counts.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MetricKind {
    GateBlocks,
    MoveRefusals,
    ProvingFailures,
    Reworks,
    MergeRefusals,
    PullRequestWarnings,
}

impl MetricKind {
    fn matches(self, kind: &TimelineKind) -> bool {
        match self {
            Self::GateBlocks => matches!(kind, TimelineKind::GateBlocked),
            Self::MoveRefusals => matches!(kind, TimelineKind::MoveRefused { .. }),
            Self::ProvingFailures => matches!(kind, TimelineKind::ProvingFailed),
            Self::Reworks => matches!(kind, TimelineKind::SentBack),
            Self::MergeRefusals => matches!(kind, TimelineKind::MergeRefused),
            Self::PullRequestWarnings => matches!(kind, TimelineKind::PullRequestWarning),
        }
    }
    fn label(self) -> &'static str {
        match self {
            Self::GateBlocks => "gate blocks",
            Self::MoveRefusals => "refused moves",
            Self::ProvingFailures => "failed Proving runs",
            Self::Reworks => "sends back to Building",
            Self::MergeRefusals => "refused merges",
            Self::PullRequestWarnings => "pull request warnings",
        }
    }
}

/// The measurable per-proposal metric: how often a kind of incident happens per 14 days,
/// optionally only entries whose text contains `contains`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Metric {
    pub kind: MetricKind,
    #[serde(default)]
    pub contains: Option<String>,
}

impl Metric {
    pub fn label(&self) -> String {
        match &self.contains {
            Some(t) => format!("{} mentioning \"{t}\" per 14 days", self.kind.label()),
            None => format!("{} per 14 days", self.kind.label()),
        }
    }
}

fn one() -> u8 {
    1
}

/// A proposal as the Retro agent writes it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProposalDraft {
    pub summary: String,
    pub target: ProposalTarget,
    /// Cards that show the problem.
    #[serde(default)]
    pub evidence: Vec<CardId>,
    /// True when one card alone is the evidence because it is a severe incident.
    #[serde(default)]
    pub severe: bool,
    /// 1 (minor) to 5 (severe). The list is ranked by it, most severe first.
    #[serde(default = "one")]
    pub severity: u8,
    /// How to tell later whether the change helped.
    #[serde(default)]
    pub metric: Option<Metric>,
    /// The local checkout the change is for. Defaults to the repo the Retro ran in.
    #[serde(default)]
    pub project: Option<String>,
}

/// A Retro as the agent writes it: a short report and proposals.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RetroDraft {
    pub report: String,
    #[serde(default)]
    pub proposals: Vec<ProposalDraft>,
}

/// Pull a Retro out of an agent's text: a fenced block starting with ```factory-retro that holds
/// JSON (`report`, `proposals`). The real runner uses this on the agent's text.
pub fn parse_retro(text: &str) -> Option<RetroDraft> {
    let start = text.find("```factory-retro")?;
    let rest = &text[start + "```factory-retro".len()..];
    let end = rest.find("```")?;
    serde_json::from_str(rest[..end].trim()).ok()
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ProposalState {
    Proposed,
    Approved,
    Rejected,
}

/// What the re-measure decided about an accepted change.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Verdict {
    Kept,
    /// It did not help; the revert is a proposal in the Retro that measured it.
    RevertProposed,
    /// It did not help but a revert could not be proposed (not enough evidence).
    Inconclusive,
}

/// A re-measure of an accepted change, taken by a later Retro.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Measurement {
    pub at: u64,
    /// When the change shipped; the count is over the time since.
    pub since: u64,
    /// Incidents per 14 days before acceptance.
    pub before: f64,
    /// Incidents per 14 days since the change shipped.
    pub after: f64,
}

/// Points at a proposal: the Retro card and its number.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProposalRef {
    pub retro: CardId,
    pub number: u32,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Proposal {
    /// Stable within its Retro. The list order is the ranking.
    pub number: u32,
    pub summary: String,
    pub target: ProposalTarget,
    /// The local checkout the change is for; one Review card per project.
    pub project: String,
    pub severity: u8,
    pub evidence: Vec<CardId>,
    pub severe_incident: bool,
    pub metric: Option<Metric>,
    pub state: ProposalState,
    pub decided_at: Option<u64>,
    /// The metric per 14 days at acceptance.
    pub baseline: Option<f64>,
    /// The Ticket-like card carrying the change; the pull request's Review card carries it.
    pub change: Option<CardId>,
    /// The Idea captured for a follow-up Idea target.
    pub idea: Option<CardId>,
    /// Set when this proposal reverts an earlier accepted change.
    pub revert_of: Option<ProposalRef>,
    pub verdict: Option<Verdict>,
    pub measured: Option<Measurement>,
}

impl Proposal {
    /// Matches a rejected proposal later: target plus summary, ignoring case and spacing.
    pub fn key(&self) -> String {
        proposal_key(&self.target, &self.summary)
    }
}

pub fn proposal_key(target: &ProposalTarget, summary: &str) -> String {
    let words: Vec<String> = summary.split_whitespace().map(str::to_lowercase).collect();
    format!("{}|{}", target.key(), words.join(" "))
}

/// A proposal the board did not accept, and why.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RefusedProposal {
    pub summary: String,
    pub reason: String,
}

/// One figure of the report, computed by the board from its records.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RetroNumber {
    pub label: String,
    pub value: String,
}

/// An accepted change from an earlier Retro, measured again.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Remeasured {
    pub proposal: ProposalRef,
    pub summary: String,
    pub metric: String,
    pub before: f64,
    pub after: f64,
    pub verdict: Verdict,
}

/// Everything the board keeps about one Retro.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct RetroRecord {
    pub at: u64,
    /// The end of the previous Retro's window (none for the first): the records read are after it.
    pub since: Option<u64>,
    pub repo: String,
    /// The agent's short report.
    pub report: String,
    /// Figures computed from the records, shown beside the report.
    pub numbers: Vec<RetroNumber>,
    /// The records digest the agent was given and nothing else.
    pub digest: String,
    /// Ranked, most severe first.
    pub proposals: Vec<Proposal>,
    pub refused: Vec<RefusedProposal>,
    pub remeasured: Vec<Remeasured>,
}

// ---------------------------------------------------------------------------------------------
// The records digest

fn counted(state: &BoardState) -> impl Iterator<Item = &Card> {
    state.cards.iter().filter(|c| !matches!(c.kind, CardKind::Spec | CardKind::Retro))
}

fn in_window(at: u64, since: Option<u64>, until: u64) -> bool {
    since.is_none_or(|s| at > s) && at <= until
}

fn days(secs: u64) -> String {
    format!("{:.1} days", secs as f64 / 86_400.0)
}

/// The date of a Unix time as `YYYY-MM-DD` (UTC).
pub(crate) fn iso_date(unix: u64) -> String {
    let z = (unix / 86_400) as i64 + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    format!("{:04}-{:02}-{:02}", if m <= 2 { y + 1 } else { y }, m, d)
}

pub(crate) struct Digest {
    pub numbers: Vec<RetroNumber>,
    pub text: String,
}

/// Read the board's records in `(since, until]` into figures and a text digest. This is the
/// Retro agent's only input: timelines (gate blocks and denials, the founder's notes), Check
/// results, time in each phase and what happened to each pull request after review.
pub(crate) fn digest(state: &BoardState, since: Option<u64>, until: u64) -> Digest {
    let win = |at: u64| in_window(at, since, until);
    let mut shipped = 0;
    let mut merged = 0;
    let mut merge_refusals = 0;
    let mut blocks = 0;
    let mut denials = 0;
    let mut notes = 0;
    let mut proving_total = 0;
    let mut proving_failed = 0;
    let mut reworks = 0;
    let mut check_fails: BTreeMap<String, u32> = BTreeMap::new();
    let mut phase_time: BTreeMap<String, (u64, u64)> = BTreeMap::new();
    let mut per_card = String::new();

    for card in counted(state) {
        let timeline = state.timelines.get(&card.id).map(Vec::as_slice).unwrap_or(&[]);
        let mut lines: Vec<String> = vec![];
        let mut entered = card.created_at;
        for e in timeline {
            if let TimelineKind::Moved { from, to, .. } = &e.kind {
                if win(e.at) {
                    let t = phase_time.entry(from.to_string()).or_default();
                    t.0 += e.at.saturating_sub(entered);
                    t.1 += 1;
                    if to.is_done() {
                        shipped += 1;
                    }
                    let left_review = state
                        .flow_of(card)
                        .and_then(|f| f.phase(from.as_str()))
                        .is_some_and(|p| p.step == crate::workflow::StepType::Approval);
                    if left_review && !to.is_done() {
                        reworks += 1;
                        lines.push(format!("sent back from {from} to {to} after review"));
                    }
                }
                entered = e.at;
            }
            if !win(e.at) {
                continue;
            }
            match &e.kind {
                TimelineKind::GateBlocked => {
                    blocks += 1;
                    lines.push(format!("gate: {}", e.text));
                }
                TimelineKind::GateDecision if e.text.contains("denied") => {
                    denials += 1;
                    lines.push(format!("the founder denied: {}", e.text));
                }
                TimelineKind::Comment => {
                    notes += 1;
                    lines.push(format!("founder note: {}", e.text));
                }
                TimelineKind::PlanDenied => {
                    notes += 1;
                    lines.push(format!("plan sent back: {}", e.text));
                }
                TimelineKind::MergeRefused => {
                    merge_refusals += 1;
                    lines.push(format!("merge refused: {}", e.text));
                }
                TimelineKind::PullRequestMerged if card.kind == CardKind::Review => {
                    merged += 1;
                    lines.push("pull request merged".into());
                }
                TimelineKind::MergedLocally => {
                    merged += 1;
                    lines.push("merged into the base branch".into());
                }
                TimelineKind::PullRequestUpdated if card.kind == CardKind::Review => {
                    reworks += 1;
                    lines.push("pull request edited after a rework".into());
                }
                TimelineKind::PullRequestWarning => lines.push(format!("pull request warning: {}", e.text)),
                TimelineKind::MoveRefused { .. } => lines.push(format!("move refused: {}", e.text)),
                _ => {}
            }
        }
        if let Some(record) = state.proving.get(&card.id) {
            for run in record.runs.iter().filter(|r| win(r.at)) {
                proving_total += 1;
                if !run.passed {
                    proving_failed += 1;
                }
                for c in run.checks.iter().filter(|c| c.status == crate::ResultStatus::Failed) {
                    *check_fails.entry(c.name.clone()).or_default() += 1;
                    lines.push(format!("Check \"{}\" failed in Proving run {}", c.name, run.number));
                }
            }
            if let Some(stopped) = &record.stopped {
                lines.push(format!("Proving stopped: {stopped}"));
            }
        }
        if !lines.is_empty() {
            per_card.push_str(&format!("\nCard #{} \"{}\" ({:?}, {:?})\n", card.id, card.title, card.kind, card.phase));
            for l in lines {
                per_card.push_str(&format!("- {l}\n"));
            }
        }
    }

    let mut numbers = vec![
        ("Cards done", shipped.to_string()),
        ("Pull requests merged", merged.to_string()),
        ("Merges refused by GitHub", merge_refusals.to_string()),
        ("Reworks after review", reworks.to_string()),
        ("Gate blocks", blocks.to_string()),
        ("Gate denials by the founder", denials.to_string()),
        ("Founder notes", notes.to_string()),
        ("Proving runs", format!("{proving_total} ({proving_failed} failed)")),
    ]
    .into_iter()
    .map(|(l, v)| RetroNumber { label: l.into(), value: v })
    .collect::<Vec<_>>();
    for (name, n) in &check_fails {
        numbers.push(RetroNumber { label: format!("Check \"{name}\" failures"), value: n.to_string() });
    }
    for (phase, (total, count)) in &phase_time {
        if *count > 0 {
            numbers.push(RetroNumber { label: format!("Average time in {phase}"), value: days(total / count) });
        }
    }

    let mut text = format!(
        "Records from {} to {}.\n\nFigures:\n",
        since.map(iso_date).unwrap_or_else(|| "the start".into()),
        iso_date(until)
    );
    for n in &numbers {
        text.push_str(&format!("- {}: {}\n", n.label, n.value));
    }
    text.push_str("\nCards with something to learn from:\n");
    if per_card.is_empty() {
        text.push_str("(none)\n");
    } else {
        text.push_str(&per_card);
    }
    Digest { numbers, text }
}

/// Count entries of a metric across the board in `(from, to]`; returns the count and the cards.
fn measure(state: &BoardState, metric: &Metric, from: u64, to: u64) -> (u32, Vec<CardId>) {
    let needle = metric.contains.as_ref().map(|t| t.to_lowercase());
    let mut count = 0;
    let mut cards = vec![];
    for card in counted(state) {
        for e in state.timelines.get(&card.id).map(Vec::as_slice).unwrap_or(&[]) {
            if e.at > from
                && e.at <= to
                && metric.kind.matches(&e.kind)
                && needle.as_ref().is_none_or(|n| e.text.to_lowercase().contains(n))
            {
                count += 1;
                if !cards.contains(&card.id) {
                    cards.push(card.id);
                }
            }
        }
    }
    (count, cards)
}

/// A card is a severe incident when the board stopped something outright on it: a guard
/// denial the agent could not ask about, a denied approval, a refused merge, or proving that
/// ran out of retries.
fn severe_incident(state: &BoardState, card: CardId) -> bool {
    let timeline = state.timelines.get(&card).map(Vec::as_slice).unwrap_or(&[]);
    timeline.iter().any(|e: &TimelineEntry| match e.kind {
        TimelineKind::MergeRefused => true,
        TimelineKind::GateBlocked => e.text.starts_with("Blocked ("),
        TimelineKind::GateDecision => e.text.contains("denied"),
        _ => false,
    }) || state.proving.get(&card).is_some_and(|p| p.stopped.is_some())
}

/// Turn a draft into a proposal, or say why it cannot be created.
fn admit(state: &BoardState, d: &ProposalDraft, default_project: &str, skills: &[String]) -> Result<Proposal, String> {
    if d.summary.trim().is_empty() {
        return Err("it has no summary".into());
    }
    if d.target.is_blank() {
        return Err("it does not name exactly one target".into());
    }
    if let ProposalTarget::Skill { name } = &d.target {
        if !skills.iter().any(|s| s == name.trim()) {
            return Err(format!("the project has no skill \"{}\". Fix: name one of its skills", name.trim()));
        }
    }
    let mut evidence: Vec<CardId> = vec![];
    for id in &d.evidence {
        if !state.cards.iter().any(|c| c.id == *id && c.kind != CardKind::Spec) {
            return Err(format!("its evidence names card #{id}, which is not on the board"));
        }
        if !evidence.contains(id) {
            evidence.push(*id);
        }
    }
    let severe_flagged = match evidence.as_slice() {
        [_, _, ..] => false,
        [one] if d.severe => {
            if !severe_incident(state, *one) {
                return Err(format!("card #{one} is flagged as a severe incident but its records show none"));
            }
            true
        }
        _ => {
            return Err(
                "it links no evidence. Fix: link at least two cards, or one card flagged as a severe incident".into(),
            )
        }
    };
    let key = proposal_key(&d.target, &d.summary);
    if state.rejected_proposals.contains(&key) {
        return Err("you rejected this proposal before, so it is not proposed again".into());
    }
    Ok(Proposal {
        number: 0,
        summary: d.summary.trim().to_string(),
        target: d.target.clone(),
        project: d.project.clone().filter(|p| !p.trim().is_empty()).unwrap_or_else(|| default_project.to_string()),
        severity: d.severity.clamp(1, 5),
        evidence,
        severe_incident: severe_flagged,
        metric: d.metric.clone(),
        state: ProposalState::Proposed,
        decided_at: None,
        baseline: None,
        change: None,
        idea: None,
        revert_of: None,
        verdict: None,
        measured: None,
    })
}

/// Collects admitted and refused proposals of one Retro.
#[derive(Default)]
struct Intake {
    admitted: Vec<Proposal>,
    refused: Vec<RefusedProposal>,
}

impl Intake {
    fn take(&mut self, result: Result<Proposal, String>, summary: &str) {
        match result {
            Ok(p) if self.admitted.iter().any(|q| q.key() == p.key()) => self.refused.push(RefusedProposal {
                summary: summary.into(),
                reason: "it repeats another proposal of this Retro".into(),
            }),
            Ok(p) => self.admitted.push(p),
            Err(reason) => self.refused.push(RefusedProposal { summary: summary.into(), reason }),
        }
    }
}

// ---------------------------------------------------------------------------------------------
// Running a Retro

/// A Retro run that has been checked and recorded as running, ready to execute.
pub struct PreparedRetro {
    card: CardId,
    repo: String,
    request: RunRequest,
    agent: Arc<dyn AgentRunner>,
}

/// What happened during [`PreparedRetro::execute`], to be recorded by [`Engine::finish_retro`].
#[derive(Debug, Clone, PartialEq)]
pub struct RetroReport {
    draft: Option<RetroDraft>,
    failure: Option<String>,
    /// Set when the account's usage limit ended it: it goes on after the reset.
    limited: Option<crate::ports::UsageLimit>,
}

impl PreparedRetro {
    /// Run the Retro agent. Never fails: problems are in the report.
    pub fn execute(&self, emit: &mut dyn FnMut(Event)) -> RetroReport {
        let card = self.card;
        let mut report = RetroReport { draft: None, failure: None, limited: None };
        match self.agent.gate_canary(&self.request) {
            Ok(true) => {}
            other => {
                let why = match other {
                    Err(e) => format!("the guard could not be checked ({e})"),
                    _ => "the guard let the test action through".into(),
                };
                report.failure = Some(format!(
                    "The Retro did not start: {why}. Fix: check that the gate hook is installed and working, then run it again."
                ));
                return report;
            }
        }
        let mut draft = None;
        let mut blocked = None;
        let result = self.agent.run(&self.request, &mut |message| match message {
            AgentMessage::Progress { text } => {
                emit(Event::RunProgress { card, text });
                true
            }
            AgentMessage::Retro(d) => {
                draft = Some(d);
                true
            }
            AgentMessage::GateBlocked { action, approvable, .. } => {
                if approvable && blocked.is_none() {
                    blocked = Some(action);
                    return false;
                }
                true
            }
            _ => true,
        });
        report.limited = result.as_ref().ok().and_then(|r| r.outcome.usage_limit());
        report.failure = match (&result, &blocked) {
            (Err(e), _) => Some(format!("The Retro agent could not run: {e}")),
            (_, Some(action)) => Some(format!(
                "The Retro agent tried an action that needs approval ({action}), so it stopped. The Retro only reads the digest. Fix: run it again."
            )),
            (Ok(r), _) => match &r.outcome {
                RunOutcome::Failed { reason } => Some(format!("The Retro agent failed: {reason}")),
                _ => None,
            },
        };
        if report.failure.is_none() {
            report.draft = draft;
        }
        report
    }
}

fn retro_prompt(digest: &str) -> String {
    format!(
        "You are running the board's Retro. Everything you may use is the records digest below; do not read the repo, \
the web or any other file, and do not change anything.\n\n{digest}\n\
Write a short report that quotes numbers from the digest, then at most {MAX_PROPOSALS} proposals ranked most severe \
first. Each proposal names exactly one target (a rules-file entry, a project setting, a Check, a skill, or a follow-up \
Idea) and links its evidence: at least two card numbers from the digest, or one card with `\"severe\": true` when that \
card alone is a severe incident. A proposal without linked evidence is refused. Add a `metric` so the next Retro can \
tell whether the change helped (kind is one of gate_blocks, move_refusals, proving_failures, reworks, merge_refusals, \
pull_request_warnings; `contains` optionally narrows it to entries whose text contains a phrase). Do not repeat a \
proposal the founder already rejected.\n\n\
End with one fenced block exactly like this, with your own values:\n```factory-retro\n\
{{\"report\": \"short report with numbers\", \"proposals\": [{{\"summary\": \"what to change and why\", \
\"target\": {{\"type\": \"rules_entry\", \"file\": \"CLAUDE.md\", \"entry\": \"the entry\"}}, \"evidence\": [12, 15], \
\"severe\": false, \"severity\": 4, \"metric\": {{\"kind\": \"gate_blocks\", \"contains\": \"migration\"}}}}]}}\n```\n\
Targets: {{\"type\": \"rules_entry\", \"file\", \"entry\"}}, {{\"type\": \"project_setting\", \"setting\"}}, \
{{\"type\": \"check\", \"name\"}}, {{\"type\": \"skill\", \"name\"}}, {{\"type\": \"follow_up_idea\", \"title\"}}.\n"
    )
}

impl Engine {
    /// Whether two weeks have passed since the last Retro (or since the first card when there
    /// has never been one).
    pub fn retro_due(&self) -> bool {
        let now = self.ports.clock.now_unix();
        let base = self.state.last_retro_at.or_else(|| counted(&self.state).map(|c| c.created_at).min());
        base.is_some_and(|b| now >= b + PERIOD_SECS)
    }

    /// Create the Retro card and mark it running. With `only_if_due`, returns `None` unless a
    /// Retro is due and none is running. Saves state.
    pub fn prepare_retro(&mut self, repo: &str, only_if_due: bool) -> Result<Option<PreparedRetro>, EngineError> {
        let running = self.state.cards.iter().any(|c| c.kind == CardKind::Retro && (c.status == Status::Running || self.state.usage.held.contains_key(&c.id)));
        if running {
            if only_if_due {
                return Ok(None);
            }
            return Err(EngineError::Invalid("a Retro is already running".into()));
        }
        if only_if_due && (!self.retro_due() || self.usage_paused()) {
            return Ok(None);
        }
        self.refuse_if_paused("Run the Retro after that.")?;
        let config = self.project_config(repo)?;
        let now = self.ports.clock.now_unix();
        let since = self.state.last_retro_at;
        let mut next = self.state.clone();
        self.ensure_connected(&next)?;
        let title = format!("Retro {}", iso_date(now));
        let id = self.ports.github.create_issue(&title)?;
        let digest = digest(&next, since, now);
        let text = digest.text.clone();
        let mut retro_card = Card {
            id,
            title,
            phase: Phase::inbox(),
            waiting: false,
            status: Status::Running,
            kind: CardKind::Retro,
            created_at: now,
        };
        next.put_in_review(&mut retro_card);
        next.cards.push(retro_card);
        if next.github.repo.is_some() {
            next.github.issues.insert(id, IssueMirror::default());
        }
        next.last_retro_at = Some(now);
        next.retros.insert(
            id,
            RetroRecord {
                at: now,
                since,
                repo: repo.to_string(),
                numbers: digest.numbers,
                digest: digest.text,
                ..Default::default()
            },
        );
        self.record(&mut next, id, TimelineKind::RunStarted, "Retro started");
        self.commit(next)?;
        Ok(Some(self.retro_job(id, repo, &config, &text)))
    }

    /// The Retro the usage limit stopped, on the same card and the same figures.
    pub(crate) fn prepare_held_retro(&mut self, card: CardId, repo: &str) -> Result<PreparedRetro, EngineError> {
        let config = self.project_config(repo)?;
        let digest = self.state.retros.get(&card).map(|r| r.digest.clone()).ok_or_else(|| EngineError::Invalid(format!("card #{card} is not a Retro")))?;
        let mut next = self.state.clone();
        if let Some(c) = next.cards.iter_mut().find(|c| c.id == card) {
            c.status = Status::Running;
        }
        self.record(&mut next, card, TimelineKind::RunStarted, "Retro started again");
        self.commit(next)?;
        Ok(self.retro_job(card, repo, &config, &digest))
    }

    fn retro_job(&self, id: CardId, repo: &str, config: &crate::config::ProjectConfig, digest: &str) -> PreparedRetro {
        let request = RunRequest {
            card: id,
            prompt: retro_prompt(digest),
            cwd: repo.to_string(),
            resume_session: None,
            model: config.agent.model.clone(),
            effort: config.agent.effort,
            max_turns: config.limits.max_turns_per_card,
            max_budget_usd: config.limits.cost_usd_per_card,
            use_api_key: config.agent.api_key_switch,
            allowed_env: config.agent.allowed_env.clone(),
            env: card_env(id, &database_name(id)),
            gate: crate::gates::GatePolicy { read_only: true, ..gate_policy(id, config, &CardGates::default()) },
            tools: vec![],
            sandbox: false,
            setup: vec![],
        };
        PreparedRetro { card: id, repo: repo.to_string(), request, agent: self.ports.agent.clone() }
    }

    /// Record how a Retro run ended: validate and rank the proposals, re-measure every accepted
    /// change that shipped, and hand the card to the founder.
    pub fn finish_retro(&mut self, prepared: &PreparedRetro, report: RetroReport) -> Result<Vec<Event>, EngineError> {
        let card = prepared.card;
        let mut next = self.state.clone();
        let mut events = vec![];
        if let Some(limit) = report.limited {
            let paused = self.pause_for_usage(&mut next, limit);
            self.hold_work(&mut next, card, &prepared.repo, crate::HeldKind::Retro);
            self.record(&mut next, card, TimelineKind::UsageLimit, "Claude's usage limit stopped the Retro. It runs again by itself when the limit resets.");
            self.commit(next)?;
            return Ok(paused.into_iter().collect());
        }
        let failure = match (&report.failure, &report.draft) {
            (Some(f), _) => Some(f.clone()),
            (None, None) => Some("The agent finished without a Retro block. Fix: run the Retro again.".to_string()),
            _ => None,
        };
        match (failure, &report.draft) {
            (None, Some(draft)) => {
                let repo = next.retros.get(&card).map(|r| r.repo.clone()).unwrap_or_default();
                let now = self.ports.clock.now_unix();
                let skill_names = self.project_skill_names(&repo);
                let mut intake = Intake::default();

                // Earlier accepted changes that shipped are measured first; a revert is a proposal.
                let (mut remeasured, reverts) = remeasure(&mut next, now);
                for (d, pref) in &reverts {
                    let result = admit(&next, d, &repo, &skill_names).map(|mut p| {
                        p.revert_of = Some(*pref);
                        p
                    });
                    intake.take(result, &d.summary);
                    if !intake.admitted.iter().any(|p| p.revert_of == Some(*pref)) {
                        if let Some(p) = proposal_mut(&mut next, *pref) {
                            p.verdict = Some(Verdict::Inconclusive);
                        }
                    }
                }
                for r in remeasured.iter_mut() {
                    if let Some(v) = next
                        .retros
                        .get(&r.proposal.retro)
                        .and_then(|x| x.proposals.iter().find(|p| p.number == r.proposal.number))
                        .and_then(|p| p.verdict)
                    {
                        r.verdict = v;
                    }
                }
                for d in &draft.proposals {
                    let result = admit(&next, d, &repo, &skill_names);
                    intake.take(result, &d.summary);
                }
                let Intake { mut admitted, mut refused } = intake;
                admitted.sort_by(|a, b| b.severity.cmp(&a.severity));
                for dropped in admitted.split_off(admitted.len().min(MAX_PROPOSALS)) {
                    refused.push(RefusedProposal {
                        summary: dropped.summary,
                        reason: format!("a Retro keeps at most {MAX_PROPOSALS} proposals, most severe first"),
                    });
                }
                for (i, p) in admitted.iter_mut().enumerate() {
                    p.number = i as u32 + 1;
                }
                let (count, nrefused) = (admitted.len(), refused.len());
                if let Some(rec) = next.retros.get_mut(&card) {
                    rec.report = draft.report.trim().to_string();
                    rec.proposals = admitted;
                    rec.refused = refused.clone();
                    rec.remeasured = remeasured.clone();
                }
                for r in &remeasured {
                    let verdict = match r.verdict {
                        Verdict::Kept => "kept",
                        Verdict::RevertProposed => "revert proposed",
                        Verdict::Inconclusive => "no revert could be proposed",
                    };
                    let text = format!(
                        "Re-measured \"{}\": {:.1} before, {:.1} after per 14 days: {verdict}.",
                        r.summary, r.before, r.after
                    );
                    self.record(&mut next, card, TimelineKind::Comment, text);
                }
                for r in &refused {
                    self.record(
                        &mut next,
                        card,
                        TimelineKind::Comment,
                        format!("Proposal refused: \"{}\": {}", r.summary, r.reason),
                    );
                }
                self.record(
                    &mut next,
                    card,
                    TimelineKind::RunEnded,
                    format!("Retro finished: {count} proposal(s), {nrefused} refused"),
                );
                if let Some(c) = next.cards.iter_mut().find(|c| c.id == card) {
                    c.status = Status::NeedsYou;
                }
                events.push(Event::RetroFinished { card, proposals: count, refused: nrefused });
                settle(self, &mut next, card);
            }
            (Some(f), _) => {
                self.record(&mut next, card, TimelineKind::RunEnded, format!("Retro failed: {f}"));
                if let Some(c) = next.cards.iter_mut().find(|c| c.id == card) {
                    c.status = Status::Failed;
                }
            }
            (None, None) => unreachable!("a missing draft is a failure"),
        }
        self.commit(next)?;
        events.extend(self.notices());
        Ok(events)
    }

    pub(crate) fn retro_blocking(
        &mut self,
        repo: &str,
        only_if_due: bool,
        emit: &mut dyn FnMut(&Event),
    ) -> Result<Vec<Event>, EngineError> {
        let Some(prepared) = self.prepare_retro(repo, only_if_due)? else { return Ok(vec![]) };
        let mut events = vec![];
        let report = prepared.execute(&mut |e| {
            emit(&e);
            events.push(e);
        });
        for e in self.finish_retro(&prepared, report)? {
            emit(&e);
            events.push(e);
        }
        Ok(events)
    }

    fn retro_open(next: &mut BoardState, retro: CardId) -> Result<&mut RetroRecord, EngineError> {
        next.retros.get_mut(&retro).ok_or_else(|| EngineError::Invalid(format!("card #{retro} is not a Retro")))
    }

    /// `AddProposal`: add one proposal to a Retro; refused (an error) without linked evidence.
    pub(crate) fn add_proposal(
        &mut self,
        next: &mut BoardState,
        retro: CardId,
        draft: ProposalDraft,
    ) -> Result<Vec<Event>, EngineError> {
        let (repo, count) = {
            let r = Self::retro_open(next, retro)?;
            (r.repo.clone(), r.proposals.len())
        };
        if count >= MAX_PROPOSALS {
            return Err(EngineError::Invalid(format!("a Retro keeps at most {MAX_PROPOSALS} proposals")));
        }
        let skill_names = self.project_skill_names(&repo);
        let mut p = admit(next, &draft, &repo, &skill_names).map_err(|why| {
            EngineError::Invalid(format!("proposal \"{}\" cannot be created: {why}.", draft.summary.trim()))
        })?;
        let r = Self::retro_open(next, retro)?;
        if r.proposals.iter().any(|q| q.key() == p.key()) {
            return Err(EngineError::Invalid("this Retro already has that proposal".into()));
        }
        p.number = r.proposals.iter().map(|q| q.number).max().unwrap_or(0) + 1;
        let number = p.number;
        r.proposals.push(p);
        r.proposals.sort_by(|a, b| b.severity.cmp(&a.severity));
        self.record(next, retro, TimelineKind::Comment, format!("Proposal {number} added"));
        settle(self, next, retro);
        Ok(vec![])
    }

    /// `ApproveProposal`: record the baseline of its metric. A follow-up Idea is captured now.
    pub(crate) fn approve_proposal(
        &mut self,
        next: &mut BoardState,
        retro: CardId,
        number: u32,
    ) -> Result<Vec<Event>, EngineError> {
        let now = self.ports.clock.now_unix();
        let snapshot = next.clone();
        let p = Self::proposal_open(next, retro, number)?;
        let baseline = p.metric.as_ref().map(|m| measure(&snapshot, m, now.saturating_sub(PERIOD_SECS), now).0 as f64);
        p.state = ProposalState::Approved;
        p.decided_at = Some(now);
        p.baseline = baseline;
        let target = p.target.clone();
        let mut events = vec![Event::ProposalDecided { retro, number, approved: true }];
        let mut text = format!("You approved proposal {number}");
        if let ProposalTarget::FollowUpIdea { title } = target {
            self.ensure_connected(next)?;
            let id = self.ports.github.create_issue(title.trim())?;
            if next.github.repo.is_some() {
                next.github.issues.insert(id, IssueMirror::default());
            }
            let card = Card {
                id,
                title: title.trim().to_string(),
                phase: Phase::inbox(),
                waiting: false,
                status: Status::Idle,
                kind: CardKind::Idea,
                created_at: now,
            };
            next.cards.push(card.clone());
            self.record(next, id, TimelineKind::Captured, format!("Captured from Retro #{retro}, proposal {number}"));
            if let Some(rec) = next.retros.get_mut(&retro) {
                if let Some(p) = rec.proposals.iter_mut().find(|p| p.number == number) {
                    p.idea = Some(id);
                }
            }
            text.push_str(&format!("; the follow-up Idea is #{id}"));
            events.push(Event::CardCaptured { card });
        }
        self.record(next, retro, TimelineKind::Comment, text);
        settle(self, next, retro);
        Ok(events)
    }

    /// `RejectProposal`: remembered by target and summary, never proposed again.
    pub(crate) fn reject_proposal(
        &mut self,
        next: &mut BoardState,
        retro: CardId,
        number: u32,
    ) -> Result<Vec<Event>, EngineError> {
        let now = self.ports.clock.now_unix();
        let p = Self::proposal_open(next, retro, number)?;
        p.state = ProposalState::Rejected;
        p.decided_at = Some(now);
        let key = p.key();
        if !next.rejected_proposals.contains(&key) {
            next.rejected_proposals.push(key);
        }
        self.record(
            next,
            retro,
            TimelineKind::Comment,
            format!("You rejected proposal {number}; it will not be proposed again"),
        );
        settle(self, next, retro);
        Ok(vec![Event::ProposalDecided { retro, number, approved: false }])
    }

    /// `ReopenProposal`: a rejection is forgotten, so it can be proposed again too.
    pub(crate) fn reopen_proposal(
        &mut self,
        next: &mut BoardState,
        retro: CardId,
        number: u32,
    ) -> Result<Vec<Event>, EngineError> {
        let p = Self::retro_open(next, retro)?
            .proposals
            .iter_mut()
            .find(|p| p.number == number)
            .ok_or_else(|| EngineError::Invalid(format!("Retro #{retro} has no proposal {number}")))?;
        if p.state == ProposalState::Proposed {
            return Err(EngineError::Invalid(format!("proposal {number} is not decided yet")));
        }
        if p.change.is_some() || p.idea.is_some() {
            return Err(EngineError::Invalid(format!(
                "proposal {number} already has a card. Fix: deal with that card instead."
            )));
        }
        p.state = ProposalState::Proposed;
        p.decided_at = None;
        p.baseline = None;
        let key = p.key();
        next.rejected_proposals.retain(|k| *k != key);
        self.record(next, retro, TimelineKind::Comment, format!("You took back your decision on proposal {number}"));
        settle(self, next, retro);
        Ok(vec![])
    }

    fn proposal_open(next: &mut BoardState, retro: CardId, number: u32) -> Result<&mut Proposal, EngineError> {
        let rec = Self::retro_open(next, retro)?;
        let p = rec
            .proposals
            .iter_mut()
            .find(|p| p.number == number)
            .ok_or_else(|| EngineError::Invalid(format!("Retro #{retro} has no proposal {number}")))?;
        if p.state != ProposalState::Proposed {
            return Err(EngineError::Invalid(format!("proposal {number} was already decided")));
        }
        Ok(p)
    }

    /// `ShipApprovedProposals`: one Ticket-like card carries every approved change for this
    /// project, an agent run in a worktree makes them, and the card is then an ordinary card
    /// (Proving, the founder's send to review, the pull request and its Review card, merge).
    ///
    /// Three steps like a build run, so a client need not hold the engine during the agent run:
    /// this creates the card and prepares its run; then [`crate::PreparedRun::execute`] and
    /// [`Engine::finish_run`].
    pub fn prepare_ship(&mut self, retro: CardId, repo: &str) -> Result<(CardId, crate::PreparedRun), EngineError> {
        let pending: Vec<Proposal> = self
            .state
            .retros
            .get(&retro)
            .ok_or_else(|| EngineError::Invalid(format!("card #{retro} is not a Retro")))?
            .proposals
            .iter()
            .filter(|p| {
                p.state == ProposalState::Approved && p.change.is_none() && p.idea.is_none() && p.project == repo
            })
            .cloned()
            .collect();
        if pending.is_empty() {
            return Err(EngineError::Invalid(format!(
                "Retro #{retro} has no approved proposal waiting to ship for {repo}. Fix: approve a proposal first."
            )));
        }
        self.project_config(repo)?;
        let now = self.ports.clock.now_unix();
        let mut next = self.state.clone();
        self.ensure_connected(&next)?;
        let title = format!("Retro #{retro}: apply {} approved change(s)", pending.len());
        let id = self.ports.github.create_issue(&title)?;
        let criteria: Vec<String> = pending
            .iter()
            .enumerate()
            .map(|(i, p)| format!("{}. {}: {}", i + 1, p.target.label(), p.summary))
            .collect();
        let body = format!("Approved in Retro #{retro}.\n\n## Acceptance criteria\n{}", criteria.join("\n"));
        // An approved change is a ticket the founder already agreed to: it queues past the plan.
        let mut change = Card {
            id,
            title,
            phase: Phase::inbox(),
            waiting: false,
            status: Status::Idle,
            kind: CardKind::Ticket,
            created_at: now,
        };
        let queued = next.after_plan_dest(&change);
        change.phase = queued.phase.clone();
        change.waiting = queued.waiting;
        if queued.waiting {
            next.join_waiting(id);
        }
        next.cards.push(change);
        next.github.issues.insert(id, IssueMirror { body: body.clone(), ..Default::default() });
        next.github.outbox.push(Write::SetBody { issue: id, body });
        next.plans.insert(
            id,
            Plan {
                summary: format!("Apply the changes the founder approved in Retro #{retro}."),
                proof_kinds: vec![ProofKind::None],
                criteria: vec![],
                split: vec![],
                pr_group: vec![id],
                state: PlanState::Approved,
                notes: vec![],
                approved_at: Some(now),
            },
        );
        if let Some(rec) = next.retros.get_mut(&retro) {
            for p in rec.proposals.iter_mut().filter(|p| pending.iter().any(|q| q.number == p.number)) {
                p.change = Some(id);
            }
        }
        self.record(&mut next, id, TimelineKind::Promoted, format!("Created from Retro #{retro}"));
        // The founder's approval of the proposals is the plan approval for this change: they
        // read the exact changes (target and summary) and decided on each. The Ticket goes
        // straight to Ready on that basis, so say so on its timeline, and say the Proof kind
        // is none on purpose (a rule, setting or Check edit has no screenshot or number to show;
        // the project's Checks still run in Proving).
        let approved: Vec<String> = pending.iter().map(|p| p.number.to_string()).collect();
        self.record(
            &mut next,
            id,
            TimelineKind::PlanDrafted,
            format!("Plan drafted from the approved proposals {} of Retro #{retro}", approved.join(", ")),
        );
        self.record(
            &mut next,
            id,
            TimelineKind::PlanApproved,
            format!(
                "You approved the plan by approving proposals {} in Retro #{retro}; the Proof kind is none on purpose (the Checks still run)",
                approved.join(", ")
            ),
        );
        self.record(&mut next, retro, TimelineKind::Comment, format!("Approved changes for {repo} go out as #{id}"));
        self.commit(next)?;

        let mut prompt = format!(
            "Make the changes the founder approved in Retro #{retro}. Change only what is listed; touch no other file or setting.\n\n"
        );
        for (i, p) in pending.iter().enumerate() {
            let verb = if p.revert_of.is_some() { "Revert the earlier change to" } else { "Change" };
            prompt.push_str(&format!("{}. {verb} {}: {}\n", i + 1, p.target.label(), p.summary));
        }
        let prepared = self.prepare_run(id, repo, Some(prompt), false)?;
        Ok((id, prepared))
    }

    pub(crate) fn ship_blocking(
        &mut self,
        retro: CardId,
        repo: &str,
        emit: &mut dyn FnMut(&Event),
    ) -> Result<Vec<Event>, EngineError> {
        let (ticket, prepared) = self.prepare_ship(retro, repo)?;
        let started = Event::RetroChangesStarted { retro, ticket };
        emit(&started);
        let mut events = vec![started];
        let report = prepared.execute(&mut |e| {
            emit(&e);
            events.push(e);
        });
        for e in self.finish_run(&prepared, report)? {
            emit(&e);
            events.push(e);
        }
        Ok(events)
    }
}

/// Settle the Retro card: with every proposal decided it is done (Shipped, idle).
fn settle(engine: &Engine, next: &mut BoardState, retro: CardId) {
    let all_decided = next
        .retros
        .get(&retro)
        .is_some_and(|r| r.proposals.iter().all(|p| p.state != ProposalState::Proposed));
    let Some(c) = next.cards.iter_mut().find(|c| c.id == retro) else { return };
    if matches!(c.status, Status::Running | Status::Failed) {
        return;
    }
    if all_decided {
        let from = c.phase.clone();
        c.status = Status::Idle;
        c.phase = Phase::done();
        c.waiting = false;
        if !from.is_done() {
            engine.record(
                next,
                retro,
                TimelineKind::Moved { from, to: Phase::done(), by: Mover::Founder },
                "Every proposal is decided",
            );
        }
    } else {
        c.status = Status::NeedsYou;
        let mut moved = c.clone();
        next.put_in_review(&mut moved);
        if let Some(c) = next.cards.iter_mut().find(|c| c.id == retro) {
            c.phase = moved.phase;
        }
    }
}

fn proposal_mut(state: &mut BoardState, r: ProposalRef) -> Option<&mut Proposal> {
    state.retros.get_mut(&r.retro)?.proposals.iter_mut().find(|p| p.number == r.number)
}

/// Re-measure every accepted change that shipped and has not been judged: kept, or a revert
/// draft with its evidence (the change's card plus the incident cards since).
fn remeasure(next: &mut BoardState, now: u64) -> (Vec<Remeasured>, Vec<(ProposalDraft, ProposalRef)>) {
    let mut out = vec![];
    let mut reverts = vec![];
    let due: Vec<(ProposalRef, Proposal)> = next
        .retros
        .iter()
        .flat_map(|(retro, r)| {
            r.proposals
                .iter()
                .filter(|p| p.state == ProposalState::Approved && p.verdict.is_none() && p.metric.is_some())
                .map(|p| (ProposalRef { retro: *retro, number: p.number }, p.clone()))
        })
        .collect();
    for (pref, p) in due {
        let (Some(change), Some(metric), Some(before)) = (p.change, p.metric.clone(), p.baseline) else { continue };
        if !next.cards.iter().any(|c| c.id == change && c.phase.is_done()) {
            continue;
        }
        let since = next
            .timelines
            .get(&change)
            .and_then(|t| t.iter().rev().find(|e| matches!(e.kind, TimelineKind::PullRequestMerged | TimelineKind::MergedLocally)))
            .map(|e| e.at)
            .unwrap_or(p.decided_at.unwrap_or(now));
        if now <= since {
            continue;
        }
        let (count, cards) = measure(next, &metric, since, now);
        let after = count as f64 * PERIOD_SECS as f64 / (now - since) as f64;
        let helped = count == 0 || after < before;
        let verdict = if helped { Verdict::Kept } else { Verdict::RevertProposed };
        if let Some(q) = proposal_mut(next, pref) {
            q.verdict = Some(verdict);
            q.measured = Some(Measurement { at: now, since, before, after });
        }
        if !helped {
            let mut evidence = vec![change];
            evidence.extend(cards.into_iter().filter(|c| *c != change));
            reverts.push((
                ProposalDraft {
                    summary: format!("Revert: {}", p.summary),
                    target: p.target.clone(),
                    evidence,
                    severe: false,
                    severity: 3,
                    metric: None,
                    project: Some(p.project.clone()),
                },
                pref,
            ));
        }
        out.push(Remeasured { proposal: pref, summary: p.summary.clone(), metric: metric.label(), before, after, verdict });
    }
    (out, reverts)
}
