//! Merging from the board: the founder's one click, or the board's own by the project's rule
//! (`auto_merge.rs`). Nothing here is reachable by an agent: the
//! agent's only mover is `MoveCard` with `Mover::Agent`, which refuses Review to Shipped, and
//! its guard denies `gh pr merge` outright.
//!
//! A pull request whose Tickets touch gated paths cannot be merged until the founder approves
//! those paths with [`Command::ApproveMergeGate`]; the approval is recorded on the timeline and
//! covers only the paths seen then. GitHub branch protection stays the real guard: when GitHub
//! refuses the merge, the reason is recorded on the card as it came and nothing else changes.
//! After a merge the carried Tickets are Shipped, their issues closed (a close that cannot be
//! sent is queued for the next sync), their worktrees torn down, and the Review card is Shipped.

use crate::config::MergeMethod;
use crate::placement::{Dest, Stage};
use crate::pr::PullRequest;
use crate::ports::{PrComment, PullState, RemotePull};
use crate::blueprint::StepType;
use crate::{
    BoardState, Card, CardId, Engine, EngineError, Event, GatedPath, IssueState, Mover, Phase, Status, TimelineKind, Write,
};

/// Who merged, for the timeline.
fn merged_by(rule: bool) -> (&'static str, Mover) {
    if rule {
        ("Merged by Factory, as this project allows", Mover::Board)
    } else {
        ("Merged by the founder", Mover::Founder)
    }
}

/// The gated paths the Tickets of a pull request touch, each once, in ticket order.
pub(crate) fn gated_paths_of(state: &BoardState, tickets: &[CardId]) -> Vec<GatedPath> {
    let mut out: Vec<GatedPath> = vec![];
    for t in tickets {
        for g in state.runs.get(t).map(|r| r.gated_paths.as_slice()).unwrap_or(&[]) {
            if !out.iter().any(|o| o.path == g.path) {
                out.push(g.clone());
            }
        }
    }
    out
}

/// Whether every gated path of the pull request has the founder's approval for merging.
pub(crate) fn gate_approved(state: &BoardState, review: CardId, tickets: &[CardId]) -> bool {
    let approved = state.merge_approvals.get(&review);
    gated_paths_of(state, tickets).iter().all(|g| approved.is_some_and(|a| a.contains(&g.path)))
}

/// The gated paths of a card that is delivered without a pull request (a folder save or delivery
/// commands) that the founder has not approved, by the same approval as a merge.
pub(crate) fn unapproved_gated_paths(state: &BoardState, card: CardId) -> Vec<String> {
    let approved = state.merge_approvals.get(&card);
    gated_paths_of(state, &[card]).into_iter().filter(|g| !approved.is_some_and(|a| a.contains(&g.path))).map(|g| g.path).collect()
}

/// Why a delivery without a pull request waits for the founder's approval of gated paths.
pub(crate) fn gated_delivery_refusal(paths: &[String]) -> String {
    format!(
        "this card changes gated paths ({}), so nothing was delivered. Fix: approve the gated paths on the card first, then deliver.",
        paths.join(", ")
    )
}

impl BoardState {
    /// Whether the card's coming delivery is the founder's merge into the local base branch: it
    /// waits for approval before a pull request phase, there is no repo to open one on, and it
    /// has a branch.
    pub(crate) fn merges_locally(&self, card: &Card) -> bool {
        self.github.repo.is_none()
            && self.stage_of(card) == Stage::Review
            && self.runs.get(&card.id).is_some_and(|r| r.branch.is_some())
            && self.flow_of(card).is_some_and(|flow| {
                flow.index_of(card.phase.as_str())
                    .and_then(|at| flow.phases.get(at + 1))
                    .is_some_and(|p| p.step == StepType::Deliver && p.pull_request)
            })
    }
}

impl Engine {
    pub(crate) fn merge_locally(&mut self, next: &mut BoardState, card: CardId, repo: &str) -> Result<Vec<Event>, EngineError> {
        self.merge_locally_as(next, card, repo, false)
    }

    /// [`Engine::merge_locally`]; `by_rule` when the board does it as the project allows.
    pub(crate) fn merge_locally_as(&mut self, next: &mut BoardState, card: CardId, repo: &str, by_rule: bool) -> Result<Vec<Event>, EngineError> {
        let Some(c) = next.cards.iter().find(|c| c.id == card).cloned() else {
            return Err(Self::no_card(card));
        };
        if !next.merges_locally(&c) {
            return Err(EngineError::Invalid(
                "this card is not waiting to be merged here. Fix: build it, send it to review, and merge with no GitHub repo connected (with one, merge its pull request).".into(),
            ));
        }
        Self::ships_on_its_own(next, card)?;
        let tickets = Self::group_of(next, card);
        Self::require_in_review(next, &tickets)?;
        if let Some(reason) = self.not_checked_any(next, &tickets) {
            return Err(EngineError::Invalid(reason));
        }
        let unapproved: Vec<String> = tickets.iter().flat_map(|t| unapproved_gated_paths(next, *t)).collect();
        if !unapproved.is_empty() {
            return Err(EngineError::Invalid(gated_delivery_refusal(&unapproved)));
        }
        // A Spec's branch already holds its children.
        let carriers: Vec<CardId> = if next.spec_runs.contains_key(&card) { vec![card] } else { tickets.clone() };
        let branches = carriers
            .iter()
            .map(|t| {
                let branch = next.runs.get(t).and_then(|r| r.branch.clone()).ok_or_else(|| {
                    EngineError::Invalid("a card in this group has no branch, so its code cannot be merged. Fix: build it first.".into())
                })?;
                let title = next.cards.iter().find(|c| c.id == *t).map(|c| c.title.clone()).unwrap_or_default();
                Ok((branch, title))
            })
            .collect::<Result<Vec<_>, EngineError>>()?;
        let settings = self.project_config(repo)?.repo;
        let base = settings.base_branch.clone();
        let method = settings.merge_method_of(&base);

        if let Err(e) = self.ports.worktrees.merge_into_base(repo, &base, &branches, method) {
            let reason = match e {
                EngineError::Invalid(m) => m,
                other => other.to_string(),
            };
            let text = format!("Could not merge into {base}: {reason} Nothing was merged and nothing moved.");
            for t in &tickets {
                self.record(next, *t, TimelineKind::MergeRefused, text.clone());
            }
            return Ok(vec![Event::MergeRefused { review: card, reason }]);
        }

        // Merged. From here nothing may fail the command, or the board would disagree.
        let text = format!("{} into {base} ({})", merged_by(by_rule).0, method.as_str());
        let mut events = vec![Event::MergedLocally {
            card,
            base,
            method: method.as_str().to_string(),
            tickets: tickets.clone(),
        }];
        for t in &tickets {
            let Some(c) = next.cards.iter_mut().find(|c| c.id == *t) else { continue };
            let from = c.phase.clone();
            c.phase = Phase::done();
            c.waiting = false;
            c.status = Status::Idle;
            self.record(next, *t, TimelineKind::MergedLocally, text.clone());
            let by = merged_by(by_rule).1;
            self.record(next, *t, TimelineKind::Moved { from: from.clone(), to: Phase::done(), by }, format!("Moved from {from} to Done"));
            events.push(Event::CardMoved { card: *t, from, to: Phase::done(), by });
        }
        for t in &tickets {
            events.extend(self.tear_down_merged(next, *t, repo));
        }
        Ok(events)
    }

    pub(crate) fn open_review(state: &BoardState, review: CardId) -> Result<crate::PullRequest, EngineError> {
        let Some(pr) = state.pull_requests.get(&review) else {
            return Err(EngineError::Invalid(format!(
                "card #{review} is not a pull request's Review card. Fix: merge from the Review card that holds the pull request."
            )));
        };
        if state.cards.iter().any(|c| c.id == review && c.phase.is_done()) {
            return Err(EngineError::Invalid(format!("pull request #{review} is already merged")));
        }
        Ok(pr.clone())
    }

    pub(crate) fn approve_merge_gate(&self, next: &mut BoardState, review: CardId) -> Result<Vec<Event>, EngineError> {
        // A card delivered without a pull request is approved for itself, by the same command.
        let tickets = match next.pull_requests.get(&review) {
            Some(_) => Self::open_review(next, review)?.tickets,
            None => {
                let in_review = next.cards.iter().find(|c| c.id == review).is_some_and(|c| next.stage_of(c) == Stage::Review);
                if !in_review {
                    return Err(EngineError::Invalid(format!(
                        "card #{review} is not a pull request's Review card. Fix: merge from the Review card that holds the pull request."
                    )));
                }
                vec![review]
            }
        };
        let gated = gated_paths_of(next, &tickets);
        if gated.is_empty() {
            return Err(EngineError::Invalid(format!(
                "pull request #{review} has no gated paths, so there is nothing to approve"
            )));
        }
        let paths: Vec<String> = gated.iter().map(|g| g.path.clone()).collect();
        let text = format!("You approved merging with gated paths: {}", paths.join(", "));
        next.merge_approvals.entry(review).or_default().extend(paths);
        if let Some(list) = next.merge_approvals.get_mut(&review) {
            list.sort();
            list.dedup();
        }
        self.record(next, review, TimelineKind::MergeGateApproved, text.clone());
        for t in tickets.iter().filter(|t| **t != review) {
            self.record(next, *t, TimelineKind::MergeGateApproved, text.clone());
        }
        Ok(vec![Event::MergeGateApproved { review }])
    }

    pub(crate) fn merge_pull_request(
        &mut self,
        next: &mut BoardState,
        review: CardId,
        repo: &str,
    ) -> Result<Vec<Event>, EngineError> {
        let (pr, method) = self.may_merge(next, review, repo)?;
        let report = self.prepared_merge(next, review, repo, &pr, method)?.execute();
        self.record_merge(next, review, repo, &pr, method, report, false)
    }

    /// Whether the founder's merge may be asked of GitHub now, and how.
    pub(crate) fn may_merge(&self, next: &BoardState, review: CardId, repo: &str) -> Result<(PullRequest, MergeMethod), EngineError> {
        self.not_merging(review)?;
        let pr = Self::open_review(next, review)?;
        Self::require_in_review(next, &pr.tickets)?;
        if let Some(reason) = self.not_checked_any(next, &pr.tickets) {
            return Err(EngineError::Invalid(reason));
        }
        let unapproved: Vec<String> = {
            let approved = next.merge_approvals.get(&review);
            gated_paths_of(next, &pr.tickets)
                .into_iter()
                .filter(|g| !approved.is_some_and(|a| a.contains(&g.path)))
                .map(|g| g.path)
                .collect()
        };
        if !unapproved.is_empty() {
            return Err(EngineError::Invalid(format!(
                "this pull request changes gated paths ({}). Fix: approve the gate on the card first, then merge.",
                unapproved.join(", ")
            )));
        }
        if crate::pr::is_stale(next, &pr) {
            return Err(EngineError::Invalid(
                "this card was rebuilt after the pull request was written, so GitHub has the older code. Fix: update the pull request first, then merge.".into(),
            ));
        }
        let method = self.project_config(repo)?.repo.merge_method_of(&pr.base);
        Ok((pr, method))
    }

    pub(crate) fn not_merging(&self, review: CardId) -> Result<(), EngineError> {
        if self.merging.contains(&review) {
            return Err(EngineError::Invalid(format!("pull request #{review} is being merged. Wait for GitHub to answer.")));
        }
        Ok(())
    }

    /// Begin a merge as a job, so GitHub is asked with no engine held. Refused for the same
    /// reasons as the Command, and while that pull request is already being merged.
    pub fn start_merge(&mut self, review: CardId, repo: &str) -> Result<crate::Job, EngineError> {
        let (pr, method) = self.may_merge(&self.state, review, repo)?;
        let prepared = self.prepared_merge(&self.state, review, repo, &pr, method)?;
        self.merging.insert(review);
        Ok(crate::Job::new(prepared, repo))
    }

    /// With the Orchestrator on, a merge refused over conflicts sends the work back by itself:
    /// the person has already said to merge it. Off, nobody would pick the card up, so it waits
    /// for [`crate::Command::FixConflicts`].
    pub(crate) fn prepared_merge(&self, state: &BoardState, review: CardId, repo: &str, pr: &PullRequest, method: MergeMethod) -> Result<PreparedMerge, EngineError> {
        let worktree = state.runs.get(&pr.lead).and_then(|r| r.worktree.clone()).filter(|_| state.orchestrator.enabled);
        let rework = match worktree {
            Some(worktree) => Some(Rework { worktree, base: self.project_config(repo)?.repo.base_branch, worktrees: self.ports.worktrees.clone() }),
            None => None,
        };
        Ok(PreparedMerge { review, repo: repo.to_string(), method, github: self.ports.github.clone(), rework })
    }

    pub(crate) fn finish_merge(&mut self, prepared: &PreparedMerge, report: MergeReport) -> Result<Vec<Event>, EngineError> {
        let PreparedMerge { review, repo, method, .. } = prepared;
        self.merging.remove(review);
        let mut next = self.state.clone();
        let pr = Self::open_review(&next, *review);
        // A sync may have seen the merge first and moved the cards already.
        let Ok(pr) = pr else { return Ok(vec![Event::PullRequestMerged { review: *review, method: method.as_str().to_string(), tickets: vec![] }]) };
        let events = self.record_merge(&mut next, *review, repo, &pr, *method, report, false)?;
        self.commit(next)?;
        Ok(events)
    }

    /// `by_rule` when the board merged it as the project allows, not the founder.
    pub(crate) fn record_merge(
        &mut self,
        next: &mut BoardState,
        review: CardId,
        repo: &str,
        pr: &PullRequest,
        method: MergeMethod,
        report: MergeReport,
        by_rule: bool,
    ) -> Result<Vec<Event>, EngineError> {
        let MergeReport { answer, conflict } = report;
        if let Err(e) = answer {
            let reason = match e {
                EngineError::GitHub(m) | EngineError::Invalid(m) => m,
                other => other.to_string(),
            };
            let moved = if conflict.is_some() { "." } else { " and nothing moved." };
            let text = format!("GitHub refused the merge: {reason} Nothing was merged{moved}");
            self.record(next, review, TimelineKind::MergeRefused, text.clone());
            for t in &pr.tickets {
                self.record(next, *t, TimelineKind::MergeRefused, text.clone());
            }
            let mut events = vec![Event::MergeRefused { review, reason }];
            if let Some(Conflict { note, comments }) = conflict {
                // Refused, it changes nothing: the card keeps its Fix merge conflicts button.
                events.extend(self.request_changes_with(next, review, &note, Some(comments)).unwrap_or_default());
            }
            return Ok(events);
        }

        // GitHub merged. From here nothing may fail the command, or the board would disagree.
        if let Some(p) = next.pull_requests.get_mut(&review) {
            p.draft = false;
            p.on_github = PullState::Merged;
            p.followed = PullState::Merged;
        }
        let text = format!("{} ({}): {}", merged_by(by_rule).0, method.as_str(), pr.url);
        let mut events = vec![Event::PullRequestMerged { review, method: method.as_str().to_string(), tickets: pr.tickets.clone() }];
        for card in std::iter::once(review).chain(pr.tickets.iter().copied()) {
            let at = self.ports.clock.now_unix();
            let Some(c) = next.cards.iter_mut().find(|c| c.id == card) else { continue };
            let from = c.phase.clone();
            c.phase = Phase::done();
            c.waiting = false;
            c.status = Status::Idle;
            let timeline = next.timelines.entry(card).or_default();
            timeline.push(crate::TimelineEntry { at, kind: TimelineKind::PullRequestMerged, text: text.clone(), delivered: false });
            timeline.push(crate::TimelineEntry {
                at,
                kind: TimelineKind::Moved { from: from.clone(), to: Phase::done(), by: merged_by(by_rule).1 },
                text: format!("Moved from {from} to Done"),
                delivered: false,
            });
            events.push(Event::CardMoved { card, from, to: Phase::done(), by: merged_by(by_rule).1 });
        }
        // Cards are finished at their Source; a card made on the board, or of a Source the
        // Project has left, has nowhere to finish.
        let source = self.source().ok().flatten();
        let held: Vec<CardId> = pr
            .tickets
            .iter()
            .copied()
            .filter(|t| !next.stays_open(*t))
            .filter(|t| {
                next.cards.iter().any(|c| {
                    c.id == *t
                        && !crate::sync::is_local(&next, c)
                        && source.as_ref().is_some_and(|s| crate::source::held_by(c, s.info().kind))
                })
            })
            .collect();
        // A Source with statuses is told when the board is saved, so a person's change can win.
        let by_status = source.as_ref().is_some_and(|s| s.info().capabilities.statuses);
        for t in held.iter().filter(|_| !by_status) {
            let write = next.source_write(&Write::CloseIssue { issue: *t });
            let closed = write.and_then(|w| source.as_ref().map_or(Ok(()), |s| s.send(&w).map(|_| ())));
            if closed.is_err() && !next.github.outbox.iter().any(|w| matches!(w, Write::CloseIssue { issue } if issue == t)) {
                next.github.outbox.push(Write::CloseIssue { issue: *t });
            }
            if let Some(m) = next.github.issues.get_mut(t) {
                m.state = IssueState::Closed;
            }
            next.github.issue_states.insert(*t, IssueState::Closed);
        }
        // The work is merged: free each card's worktree and private database.
        for t in &pr.tickets {
            events.extend(self.tear_down_merged(next, *t, repo));
        }
        Ok(events)
    }

    /// Bring the cards in line with what happened to their pull requests on GitHub: merged or
    /// closed there, or reopened. A pull request with a running card waits for a later pull.
    pub(crate) fn follow_pull_requests(&mut self, next: &mut BoardState, pulls: &[RemotePull]) -> Vec<Event> {
        for remote in pulls {
            let Some(pr) = next.pull_requests.get_mut(&remote.number) else { continue };
            pr.on_github = remote.state;
            pr.draft = remote.draft;
            if let Some(c) = next.cards.iter_mut().find(|c| c.id == remote.number) {
                c.title = remote.title.clone();
            }
        }
        let running = |id: &CardId| next.cards.iter().any(|c| c.id == *id && c.status == Status::Running);
        let due: Vec<crate::pr::PullRequest> = next
            .pull_requests
            .values()
            .filter(|p| p.on_github != p.followed && !running(&p.number) && !p.tickets.iter().any(running))
            .cloned()
            .collect();
        let mut events = vec![];
        for pr in due {
            if let Some(p) = next.pull_requests.get_mut(&pr.number) {
                p.followed = pr.on_github;
            }
            let in_review = |next: &BoardState, id: CardId| next.cards.iter().any(|c| c.id == id && next.stage_of(c) == Stage::Review);
            let tickets: Vec<CardId> = pr.tickets.iter().copied().filter(|t| in_review(next, *t)).collect();
            match pr.on_github {
                PullState::Merged => {
                    let text = format!("Merged on GitHub: {}", pr.url);
                    for card in std::iter::once(pr.number).chain(tickets) {
                        events.extend(self.move_for_pull(next, card, Phase::done(), TimelineKind::PullRequestMerged, &text));
                    }
                    // Every ticket now Done, not only those moved just now: GitHub closing the
                    // issue may have moved it first. One sent back to be reworked keeps its own.
                    for t in &pr.tickets {
                        if !next.cards.iter().any(|c| c.id == *t && c.phase.is_done()) {
                            continue;
                        }
                        let repo = next.codebase_folder_of(*t).map(String::from).or_else(|| self.project_folder.clone());
                        if let Some(repo) = repo {
                            events.extend(self.tear_down_merged(next, *t, &repo));
                        }
                    }
                }
                PullState::Closed => {
                    let text = format!(
                        "Closed on GitHub without merging: {}. Reopen it there, or move the card back to a build phase to change the work.",
                        pr.url
                    );
                    events.extend(self.move_for_pull(next, pr.number, Phase::done(), TimelineKind::PullRequestWarning, &text));
                    for t in tickets {
                        self.record(next, t, TimelineKind::PullRequestWarning, text.clone());
                        if let Some(c) = next.cards.iter_mut().find(|c| c.id == t) {
                            c.status = Status::NeedsYou;
                        }
                    }
                }
                PullState::Open => {
                    let Some(review) = next.cards.iter().find(|c| tickets.contains(&c.id)).map(|c| c.phase.clone()) else { continue };
                    let text = format!("Reopened on GitHub: {}", pr.url);
                    events.extend(self.move_for_pull(next, pr.number, review, TimelineKind::PullRequestUpdated, &text));
                    for t in tickets {
                        self.record(next, t, TimelineKind::PullRequestUpdated, text.clone());
                        if let Some(c) = next.cards.iter_mut().find(|c| c.id == t && c.status == Status::NeedsYou) {
                            c.status = Status::Idle;
                        }
                    }
                }
            }
        }
        events
    }

    /// Free a merged card's worktree and private database. A worktree holding changes that were
    /// never committed is kept, since the merge did not take them. Never fails the merge: the
    /// card's timeline says why a worktree is still there.
    fn tear_down_merged(&mut self, next: &mut BoardState, card: CardId, repo: &str) -> Vec<Event> {
        let Some(path) = next.runs.get(&card).and_then(|r| r.worktree.clone()) else { return vec![] };
        // A Card's own folder, in a Project without Git, holds its work and is never removed.
        if self.is_card_folder_project(repo) {
            return vec![];
        }
        let torn_down = self.project_config(repo).and_then(|config| {
            let state = self.ports.worktrees.branch_state(&path, &config.repo.base_branch)?;
            if !state.uncommitted.is_empty() {
                return Err(EngineError::Invalid(format!(
                    "{path} has changes that were never committed ({}). Fix: save what you need from it, then remove it with `git worktree remove`.",
                    state.uncommitted.join(", ")
                )));
            }
            self.teardown(next, card, repo)
        });
        torn_down.unwrap_or_else(|e| {
            self.record(next, card, TimelineKind::TeardownFailed, format!("Merged, but not torn down: {e}"));
            vec![]
        })
    }

    /// Put a card where its pull request's state on GitHub says, with why. Nothing when it is there.
    fn move_for_pull(&self, next: &mut BoardState, card: CardId, to: Phase, kind: TimelineKind, text: &str) -> Option<Event> {
        let from = next.cards.iter().find(|c| c.id == card)?.phase.clone();
        if from == to {
            return None;
        }
        next.put_card(card, &Dest { phase: to.clone(), waiting: false });
        if let Some(c) = next.cards.iter_mut().find(|c| c.id == card) {
            c.status = Status::Idle;
        }
        self.record(next, card, kind, text);
        self.record(next, card, TimelineKind::Moved { from: from.clone(), to: to.clone(), by: Mover::Founder }, format!("Moved from {from} to {to}"));
        Some(Event::CardMoved { card, from, to, by: Mover::Founder })
    }
}

/// A merge asked for and not yet answered.
pub(crate) struct PreparedMerge {
    review: CardId,
    repo: String,
    method: MergeMethod,
    github: std::sync::Arc<dyn crate::ports::GitHub>,
    /// Set when a conflict sends the work back by itself.
    rework: Option<Rework>,
}

/// Where the conflicts of a refused merge would be settled.
struct Rework {
    worktree: String,
    base: String,
    worktrees: std::sync::Arc<dyn crate::ports::Worktrees>,
}

/// What the agent needs to settle the conflicts, read with no engine held.
struct Conflict {
    note: String,
    comments: Vec<PrComment>,
}

/// What GitHub answered.
pub struct MergeReport {
    answer: Result<(), EngineError>,
    conflict: Option<Conflict>,
}

impl MergeReport {
    /// A conflict is not sent back again by itself.
    pub(crate) fn keep_for_a_person(&mut self) {
        self.conflict = None;
    }
}

impl PreparedMerge {
    pub(crate) fn method(&self) -> MergeMethod {
        self.method
    }

    pub(crate) fn execute(&self) -> MergeReport {
        self.answered(self.github.merge_pr(self.review, self.method))
    }

    /// Merge only if the pull request is still at this commit.
    pub(crate) fn execute_at(&self, head: &str) -> MergeReport {
        self.answered(self.github.merge_pr_at(self.review, self.method, head))
    }

    fn answered(&self, answer: Result<(), EngineError>) -> MergeReport {
        let conflict = answer.as_ref().err().filter(|e| crate::pr::over_conflicts(&e.to_string())).and_then(|_| self.conflict());
        MergeReport { answer, conflict }
    }

    /// `None` when it cannot be read: the card then waits for the person, as any refusal does.
    fn conflict(&self) -> Option<Conflict> {
        let rework = self.rework.as_ref()?;
        let from = rework.worktrees.update_base(&rework.worktree, &rework.base).ok()?;
        let comments = self.github.pr_comments(self.review).ok()?;
        Some(Conflict { note: crate::pr::conflict_note(&rework.base, &from), comments })
    }
}
