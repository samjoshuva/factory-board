//! Merging by the project's own rule (`[autopilot] merge_when_proved`, off unless the file says
//! so; `docs/adr/0019-a-project-may-let-the-board-merge.md`).
//!
//! The board merges, never an agent: no tool reaches this, and no agent's word counts. It merges
//! only what its own records say was proved, and then only the exact commit it pushed, once GitHub
//! shows nothing failing, running, asked for or said. Anything else waits for a person, with the
//! reason on the card. [`Engine::take_auto_merges`] is asked with the board's other ready work;
//! GitHub and Git are read in [`PreparedAutoMerge::execute`], with no engine held.

use std::sync::Arc;

use serde::{Deserialize, Serialize};

use crate::merge::{MergeReport, PreparedMerge};
use crate::placement::Stage;
use crate::ports::{CiState, GitHub, PrLook, PullState, ReviewState, Worktrees};
use crate::{BoardState, CardId, Engine, EngineError, Event, Job, ReviewStatus, Status, TimelineKind};

/// How long a pull request is left after it is opened, updated or marked ready: GitHub takes a
/// moment to start its checks, and a person can step in.
pub const SETTLE_SECS: u64 = 120;
/// How often GitHub is asked again while something there waits for a person.
const PERSON_SECS: u64 = 600;
/// How often one pull request goes back over conflicts before a person is asked.
const MAX_CONFLICTS: u32 = 2;

/// Where a delivery the board may merge by itself stands.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct AutoMerge {
    /// What it waits for, in plain words.
    pub reason: String,
    /// It will not go on until a person does something.
    pub needs_person: bool,
    /// When to look again; unset when only a new version of the work, or a person, changes it.
    #[serde(default)]
    pub next_look: Option<u64>,
    /// Which version of the work this is about: a new one starts over.
    #[serde(default)]
    pub round: u32,
    /// The board marked the draft ready for review.
    #[serde(default)]
    pub made_ready: bool,
    /// How often it went back to settle conflicts.
    #[serde(default)]
    pub conflicts: u32,
}

impl AutoMerge {
    fn new(round: u32, now: u64) -> Self {
        Self {
            reason: "Factory merges this by itself once nothing stands in the way.".into(),
            next_look: Some(now + SETTLE_SECS),
            round,
            ..Default::default()
        }
    }
}

/// One delivery to look at: a pull request, or a card that merges into the local base branch.
struct Candidate {
    /// The pull request's number, or the local card.
    key: CardId,
    lead: CardId,
    tickets: Vec<CardId>,
    round: u32,
}

/// A look at one delivery, and the merge when nothing stands in its way.
pub(crate) struct PreparedAutoMerge {
    key: CardId,
    lead: CardId,
    repo: String,
    worktree: String,
    base: String,
    /// The commit its passing Proving run ran on.
    proved: String,
    worktrees: Arc<dyn Worktrees>,
    /// Unset for a merge into the local base branch.
    pull: Option<Pull>,
}

struct Pull {
    merge: PreparedMerge,
    github: Arc<dyn GitHub>,
    made_ready: bool,
    /// Comments already handed to the agent.
    delivered: Vec<String>,
}

/// What a look came to.
pub enum AutoMergeReport {
    /// GitHub was asked to merge, and answered.
    Asked(MergeReport),
    /// Nothing stands in the way of the local merge, which is made as the report is recorded.
    Clear,
    MadeReady,
    Wait(String),
    Person(String),
}

/// Files that decide what GitHub runs. A change to one could switch off the checks this rests on.
fn decides_ci(path: &str) -> bool {
    path.starts_with(".github/")
}

impl PreparedAutoMerge {
    pub(crate) fn execute(&self) -> AutoMergeReport {
        self.look().unwrap_or_else(|e| AutoMergeReport::Wait(format!("It could not be looked at: {e}")))
    }

    fn look(&self) -> Result<AutoMergeReport, EngineError> {
        use AutoMergeReport::*;
        let files = self.worktrees.changed_files(&self.worktree, &self.base)?;
        let held: Vec<&str> = files.iter().map(String::as_str).filter(|f| decides_ci(f) || crate::gates::is_rule_path(f)).collect();
        if !held.is_empty() {
            return Ok(Person(format!("It changes files that decide how work is checked ({}).", held.join(", "))));
        }
        if !self.worktrees.branch_state(&self.worktree, &self.base)?.uncommitted.is_empty() {
            return Ok(Person("Its worktree holds changes that were never committed, so a merge would leave them out.".into()));
        }
        if self.worktrees.head(&self.worktree)? != self.proved {
            return Ok(Person("Its branch has moved since Factory proved it.".into()));
        }
        let Some(pull) = &self.pull else { return Ok(Clear) };
        let PrLook { state, head, draft, ci, review } = pull.github.pr_look(self.key)?;
        if state != PullState::Open {
            return Ok(Wait("It is no longer open on GitHub; the next sync brings the board up to date.".into()));
        }
        if head != self.proved {
            return Ok(Person("The branch on GitHub is not the commit Factory proved.".into()));
        }
        let said = pull.github.pr_comments(self.key)?;
        if said.iter().any(|c| c.trusted && !c.text.trim().is_empty() && !pull.delivered.contains(&c.id)) {
            return Ok(Person("Someone commented on the pull request. Request changes to pass it on, or merge it yourself.".into()));
        }
        match review {
            ReviewState::ChangesRequested => return Ok(Person("A reviewer on GitHub asked for changes.".into())),
            ReviewState::Required => return Ok(Person("GitHub wants a person to approve it first.".into())),
            ReviewState::Clear => {}
        }
        if let CiState::Failed(names) = &ci {
            return Ok(Person(format!("Checks failed on GitHub: {}.", names.join(", "))));
        }
        if draft {
            if pull.made_ready {
                return Ok(Person("It was put back to a draft on GitHub.".into()));
            }
            pull.github.mark_ready(self.key)?;
            return Ok(MadeReady);
        }
        if ci == CiState::Running {
            return Ok(Wait("GitHub's checks are still running.".into()));
        }
        Ok(Asked(pull.merge.execute_at(&head)))
    }
}

impl BoardState {
    /// How the board's own merge of this card's delivery stands, while the card is in review.
    pub(crate) fn auto_merge_of(&self, card: CardId) -> Option<&AutoMerge> {
        let found = self.cards.iter().find(|c| c.id == card)?;
        let key = crate::pr::pull_request_of(self, card).map_or(card, |p| p.number);
        self.auto_merges.get(&key).filter(|_| self.stage_of(found) == Stage::Review)
    }

    fn has_failed_or_waits(&self, card: CardId) -> bool {
        self.cards.iter().any(|c| c.id == card && matches!(c.status, Status::NeedsYou | Status::Failed | Status::Running))
            || self.orchestrator.questions.iter().any(|q| q.card == card && q.open())
    }
}

impl Engine {
    fn merges_by_rule(&self) -> Option<String> {
        let o = &self.state.orchestrator;
        o.repo.clone().filter(|repo| o.enabled && self.orchestrator_permissions(repo).merge_when_proved)
    }

    fn repo_of(&self, card: CardId, home: &str) -> String {
        self.state.codebase_folder_of(card).unwrap_or(home).to_string()
    }

    /// Everything in review that the rule could merge.
    fn auto_merge_candidates(state: &BoardState) -> Vec<Candidate> {
        let open = |id: CardId| state.cards.iter().any(|c| c.id == id && !c.phase.is_done());
        let pulls = state.pull_requests.values().filter(|p| p.on_github == PullState::Open && open(p.number)).map(|p| Candidate {
            key: p.number,
            lead: p.lead,
            tickets: p.tickets.clone(),
            round: p.updates,
        });
        let local = state.cards.iter().filter(|c| state.merges_locally(c) && Self::ships_on_its_own(state, c.id).is_ok()).map(|c| Candidate {
            key: c.id,
            lead: c.id,
            tickets: Self::group_of(state, c.id),
            round: state.proving.get(&c.id).map_or(0, |p| p.runs.len() as u32),
        });
        pulls.chain(local).collect()
    }

    /// Say at once, in the change that brings a delivery to review, that the board will look at
    /// it, so it is never counted as waiting for the founder in the meantime.
    pub(crate) fn open_auto_merges(&self, next: &mut BoardState) {
        let new: Vec<Candidate> = Self::auto_merge_candidates(next)
            .into_iter()
            .filter(|c| !next.auto_merges.contains_key(&c.key) && Self::require_in_review(next, &c.tickets).is_ok())
            .collect();
        if new.is_empty() || self.merges_by_rule().is_none() {
            return;
        }
        let now = self.ports.clock.now_unix();
        for c in new {
            next.auto_merges.insert(c.key, AutoMerge::new(c.round, now));
        }
    }

    /// Why the board's own records do not let it merge this without a person.
    fn not_by_rule(&self, found: &Candidate) -> Option<String> {
        let state = &self.state;
        let spec = state.spec_runs.contains_key(&found.lead);
        if found.tickets.len() > 1 && !spec {
            return Some("It carries several tickets, each proved alone: nothing has proved them together.".into());
        }
        if found.tickets.iter().any(|t| state.has_failed_or_waits(*t)) {
            return Some("A ticket in it waits for you.".into());
        }
        let gated = crate::merge::gated_paths_of(state, &found.tickets);
        if !gated.is_empty() {
            return Some(format!("It changes gated paths ({}).", gated.iter().map(|g| g.path.as_str()).collect::<Vec<_>>().join(", ")));
        }
        if let Some(why) = self.not_checked_any(state, &found.tickets) {
            return Some(why);
        }
        let Some(run) = state.proving.get(&found.lead).and_then(|p| p.runs.last()).filter(|r| r.passed && !r.superseded) else {
            return Some("Its last Proving run did not pass.".into());
        };
        if run.review.as_ref().is_none_or(|r| r.status != ReviewStatus::Passed) {
            return Some("No reviewer cleared it in its last Proving run.".into());
        }
        let criteria = |t: &CardId| state.github.issues.get(t).map_or(0, |m| crate::engine::parse_criteria(&m.body).len());
        if found.tickets.iter().map(criteria).sum::<usize>() == 0 {
            return Some("It has no acceptance criteria, so nothing says what had to be proved.".into());
        }
        let let_through = |t: &CardId| state.proving.get(t).is_some_and(|p| !p.approved_unproved.is_empty());
        if found.tickets.iter().any(|t| !crate::proving::unproved_criteria(state, *t).is_empty() || let_through(t)) {
            return Some("Not every acceptance criterion is proved.".into());
        }
        None
    }

    /// Bring every delivery's standing up to date, and start a look at those due one. Nothing
    /// while the project does not allow it. Cheap, and safe to ask twice.
    pub(crate) fn take_auto_merges(&mut self) -> Vec<Job> {
        let Some(home) = self.merges_by_rule() else {
            if !self.state.auto_merges.is_empty() {
                let mut next = self.state.clone();
                next.auto_merges.clear();
                let _ = self.commit(next);
            }
            return vec![];
        };
        let now = self.ports.clock.now_unix();
        let candidates = Self::auto_merge_candidates(&self.state);
        let mut kept = self.state.auto_merges.clone();
        kept.retain(|key, _| candidates.iter().any(|c| c.key == *key));
        let mut due = vec![];
        for found in &candidates {
            // Being reworked, or being looked at now.
            if self.merging.contains(&found.key) || Self::require_in_review(&self.state, &found.tickets).is_err() {
                continue;
            }
            let repo = self.repo_of(found.lead, &home);
            let mut at = kept.get(&found.key).cloned().unwrap_or(AutoMerge { round: u32::MAX, ..Default::default() });
            if at.round != found.round {
                at = AutoMerge { conflicts: at.conflicts, made_ready: at.made_ready, ..AutoMerge::new(found.round, now) };
            }
            let pull = self.state.pull_requests.get(&found.key);
            if pull.is_some_and(|p| crate::pr::is_stale(&self.state, p)) {
                // The Orchestrator brings it up to date, where it may.
                at.needs_person = !self.orchestrator_permissions(&home).open_pull_request;
                at.reason = "It was reworked, and the pull request still shows the older work.".into();
            } else if let Some(why) = self.not_by_rule(found) {
                at.needs_person = true;
                at.reason = why;
                at.next_look = at.next_look.or(Some(0));
            } else if at.next_look.is_some_and(|t| t <= now) {
                match self.prepare_auto_merge(found, &repo, at.made_ready) {
                    Ok(job) => due.push((found.key, Job::new(job, &repo))),
                    Err(e) => {
                        at.needs_person = true;
                        at.reason = e.to_string();
                    }
                }
            }
            kept.insert(found.key, at);
        }
        if kept != self.state.auto_merges {
            let mut next = self.state.clone();
            for (key, at) in kept {
                self.set_auto_merge(&mut next, key, at);
            }
            next.auto_merges.retain(|key, _| candidates.iter().any(|c| c.key == *key));
            if self.commit(next).is_err() {
                return vec![];
            }
        }
        due.into_iter()
            .map(|(key, job)| {
                self.merging.insert(key);
                job
            })
            .collect()
    }

    /// Keep how a delivery stands, and say on its cards when it starts to wait for a person.
    fn set_auto_merge(&self, next: &mut BoardState, key: CardId, at: AutoMerge) {
        let told = next.auto_merges.get(&key).is_some_and(|b| b.needs_person && b.reason == at.reason);
        if at.needs_person && !told {
            let tickets = next.pull_requests.get(&key).map(|p| p.tickets.clone()).unwrap_or_default();
            for card in std::iter::once(key).chain(tickets) {
                self.record(next, card, TimelineKind::Decision, format!("Factory did not merge this by itself, so it waits for you: {}", at.reason));
            }
        }
        next.auto_merges.insert(key, at);
    }

    fn prepare_auto_merge(&self, found: &Candidate, repo: &str, made_ready: bool) -> Result<PreparedAutoMerge, EngineError> {
        let worktree = self.state.runs.get(&found.lead).and_then(|r| r.worktree.clone()).ok_or_else(|| {
            EngineError::Invalid("Its worktree is gone, so what was proved cannot be compared with what would be merged.".into())
        })?;
        let pull = match self.state.pull_requests.get(&found.key) {
            Some(pr) => {
                let (pr, method) = self.may_merge(&self.state, pr.number, repo)?;
                Some(Pull {
                    merge: self.prepared_merge(&self.state, pr.number, repo, &pr, method)?,
                    github: self.ports.github.clone(),
                    made_ready,
                    delivered: pr.delivered_comments.clone(),
                })
            }
            None => None,
        };
        let base = self.project_config(repo)?.repo.base_branch;
        let proved = self.state.proving.get(&found.lead).and_then(|p| p.runs.last()).and_then(|r| r.commit.clone()).ok_or_else(|| {
            EngineError::Invalid("The commit that was proved was not recorded. Run Proving again.".into())
        })?;
        Ok(PreparedAutoMerge { key: found.key, lead: found.lead, repo: repo.to_string(), worktree, base, proved, worktrees: self.ports.worktrees.clone(), pull })
    }

    pub(crate) fn finish_auto_merge(&mut self, prepared: &PreparedAutoMerge, report: AutoMergeReport) -> Result<Vec<Event>, EngineError> {
        let key = prepared.key;
        self.merging.remove(&key);
        let now = self.ports.clock.now_unix();
        let mut next = self.state.clone();
        let Some(mut at) = next.auto_merges.get(&key).cloned() else { return Ok(vec![]) };
        // A sync may have seen it merged or closed while GitHub was asked.
        if !Self::auto_merge_candidates(&self.state).iter().any(|c| c.key == key) {
            return Ok(vec![]);
        }
        let mut events = vec![];
        let was = (at.needs_person, at.reason.clone());
        (at.needs_person, at.next_look) = (false, Some(now + SETTLE_SECS));
        match report {
            AutoMergeReport::Wait(why) => at.reason = why,
            AutoMergeReport::Person(why) => {
                at.reason = why;
                at.needs_person = true;
                at.next_look = Some(now + PERSON_SECS);
            }
            AutoMergeReport::MadeReady => {
                at.made_ready = true;
                at.reason = "Marked ready for review. GitHub's checks get a moment to start before it is merged.".into();
                if let Some(p) = next.pull_requests.get_mut(&key) {
                    p.draft = false;
                }
            }
            AutoMergeReport::Asked(mut asked) => {
                let Some(pull) = &prepared.pull else { return Ok(vec![]) };
                if at.conflicts >= MAX_CONFLICTS {
                    asked.keep_for_a_person();
                }
                let (pr, method) = (Self::open_review(&next, key)?, pull.merge.method());
                events = self.record_merge(&mut next, key, &prepared.repo, &pr, method, asked, true)?;
                self.after_asking(&mut at, &events);
            }
            AutoMergeReport::Clear => {
                events = self.merge_locally_as(&mut next, prepared.lead, &prepared.repo, true)?;
                self.after_asking(&mut at, &events);
            }
        }
        if events.iter().any(|e| matches!(e, Event::PullRequestMerged { .. } | Event::MergedLocally { .. })) {
            next.auto_merges.remove(&key);
        } else {
            if was != (at.needs_person, at.reason.clone()) {
                events.push(Event::AutoMergeChanged { card: key });
            }
            self.set_auto_merge(&mut next, key, at);
        }
        self.commit(next)?;
        Ok(events)
    }

    /// A refusal is not asked again until the work changes: a person reads why.
    fn after_asking(&self, at: &mut AutoMerge, events: &[Event]) {
        let Some(reason) = events.iter().find_map(|e| match e {
            Event::MergeRefused { reason, .. } => Some(reason.clone()),
            _ => None,
        }) else {
            return;
        };
        at.next_look = None;
        if events.iter().any(|e| matches!(e, Event::ChangesRequested { .. })) {
            at.conflicts += 1;
            at.reason = "The agent is settling conflicts with the base branch.".into();
        } else {
            at.needs_person = true;
            at.reason = format!("The merge was refused: {reason}");
        }
    }
}
