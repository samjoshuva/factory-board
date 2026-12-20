//! A Spec run: a parent and its children as one piece of work (`docs/adr/0015`). Each child is a
//! Card of its own on a branch off the Spec's branch. A child that finishes its working phases is
//! merged into that branch (it has landed), which frees the siblings it blocked. When every child
//! has landed, the parent card itself goes through the checks and one approval, carrying them all,
//! and is delivered as one group.

use std::collections::{BTreeMap, BTreeSet};

use serde::{Deserialize, Serialize};

use crate::placement::{Dest, Stage};
use crate::blueprint::{StepType, Blueprint};
use crate::{
    BoardState, Card, CardId, CardKind, ChildStage, Engine, EngineError, Event, IssueState, Phase, Plan, PlanState, RunState, SpecChild, Status,
    TimelineKind,
};

/// What the board keeps about a Spec that was started.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct SpecRun {
    /// The Project's folder.
    pub repo: String,
    /// The children the board has taken into this run.
    pub members: BTreeSet<CardId>,
    /// The children merged into the Spec's branch, in the order they were.
    pub landed: Vec<CardId>,
    /// The children the founder left out.
    #[serde(default)]
    pub left_out: BTreeSet<CardId>,
    /// Every child has landed or been left out: the parent is being checked and approved.
    #[serde(default)]
    pub ending: bool,
    /// The founder paused the whole run: no new work starts on any child.
    #[serde(default)]
    pub paused: bool,
    /// Children the founder paused one by one.
    #[serde(default)]
    pub paused_children: BTreeSet<CardId>,
}

/// What a Spec run is ready to do next, prepared for the shell to run off the engine.
pub enum SpecWork {
    Plan(crate::PreparedPlan),
    Build(CardId, crate::PreparedRun),
    Prove(CardId, crate::PreparedProving),
}

impl BoardState {
    /// The Spec whose run `card` is a child of.
    pub(crate) fn spec_of(&self, card: CardId) -> Option<(CardId, &SpecRun)> {
        self.spec_runs.iter().find(|(_, r)| r.members.contains(&card)).map(|(id, r)| (*id, r))
    }

    /// Whether a blocker no longer holds `card` back: finished at its Source, or landed in the
    /// Spec the two belong to.
    pub(crate) fn blocker_met(&self, card: CardId, blocker: CardId) -> bool {
        let github = &self.github;
        let state = github.issue_states.get(&blocker).or_else(|| github.issues.get(&blocker).map(|m| &m.state));
        state == Some(&IssueState::Closed) || self.spec_of(card).is_some_and(|(_, run)| run.landed.contains(&blocker))
    }

    /// Whether a child's Spec, or the child itself, is paused: nothing new starts on it.
    pub(crate) fn work_paused(&self, card: CardId) -> bool {
        self.spec_of(card).is_some_and(|(_, r)| r.paused || r.paused_children.contains(&card))
    }

    /// Whether `spec` has a child that was not built, so finishing the run leaves the parent open.
    pub(crate) fn stays_open(&self, spec: CardId) -> bool {
        self.spec_runs.get(&spec).is_some_and(|r| r.members.iter().any(|m| !r.landed.contains(m)))
    }

    /// Why a child of a running Spec is not built, if it is not.
    pub(crate) fn left_out_because(&self, run: &SpecRun, child: CardId) -> Option<&'static str> {
        if run.left_out.contains(&child) {
            return Some("you left it out");
        }
        let card = self.cards.iter().find(|c| c.id == child)?;
        if card.status == Status::Later {
            return Some("it is marked later");
        }
        let mirror = self.github.issues.get(&child).filter(|m| m.state == IssueState::Closed);
        if mirror.is_some_and(|m| m.not_planned) || (mirror.is_some() && !card.phase.is_done()) {
            return Some("it was closed where it came from without being built");
        }
        let meta = self.github.items.get(&child);
        if meta.is_some_and(|m| m.automated) {
            return Some("another program is doing it");
        }
        if meta.is_some_and(|m| m.others) {
            return Some("it is assigned to someone else");
        }
        None
    }

    /// The parent's Blueprint asks for each child to be reviewed and delivered on its own.
    pub(crate) fn reviews_children(&self, spec: CardId) -> bool {
        self.cards.iter().find(|c| c.id == spec).and_then(|c| self.flow_of(c)).is_some_and(|f| f.review_children)
    }

    fn ref_list(&self, cards: &[CardId]) -> String {
        cards.iter().map(|c| self.ref_of(*c)).collect::<Vec<_>>().join(", ")
    }

    fn children_of(&self, spec: CardId) -> Vec<CardId> {
        let mut out: Vec<CardId> =
            self.cards.iter().filter(|c| self.github.issues.get(&c.id).is_some_and(|m| m.parent == Some(spec))).map(|c| c.id).collect();
        out.sort_unstable();
        out
    }

    /// A circle among the children's blockers, as the cards in it.
    fn blocker_circle(&self, children: &[CardId]) -> Option<Vec<CardId>> {
        fn walk(state: &BoardState, at: CardId, among: &[CardId], path: &mut Vec<CardId>, clear: &mut BTreeSet<CardId>) -> Option<Vec<CardId>> {
            if clear.contains(&at) {
                return None;
            }
            if let Some(from) = path.iter().position(|c| *c == at) {
                return Some(path[from..].to_vec());
            }
            path.push(at);
            for b in state.github.issues.get(&at).map(|m| m.blocked_by.clone()).unwrap_or_default() {
                if among.contains(&b) {
                    if let Some(circle) = walk(state, b, among, path, clear) {
                        return Some(circle);
                    }
                }
            }
            path.pop();
            clear.insert(at);
            None
        }
        let mut clear = BTreeSet::new();
        children.iter().find_map(|c| walk(self, *c, children, &mut vec![], &mut clear))
    }

    /// Whether a child has finished the working phases of its Blueprint.
    fn working_done(&self, card: &Card) -> bool {
        if matches!(card.status, Status::Running | Status::Failed) || self.question_pending(card) {
            return false;
        }
        if self.proving.get(&card.id).is_some_and(|p| p.feedback.is_some() || p.stopped.is_some()) {
            return false;
        }
        match self.stage_of(card) {
            Stage::Review | Stage::Done => true,
            // Its checks passed. What is left to judge is judged at the one review of the whole.
            Stage::Prove => self.proving.get(&card.id).and_then(|p| p.runs.last()).is_some_and(|r| r.passed && !r.superseded),
            // A Blueprint with no checks phase: the build itself is the last of the work.
            Stage::Build => {
                !card.waiting
                    && card.status == Status::Idle
                    && self.runs.get(&card.id).is_some_and(|r| r.state == RunState::Completed && !r.check_due)
                    && self.flow_of(card).is_some_and(|flow| {
                        let next = self.next_dest(card).and_then(|d| flow.phase(d.phase.as_str()).map(|p| p.step));
                        matches!(next, None | Some(StepType::Approval) | Some(StepType::Deliver))
                    })
            }
            _ => false,
        }
    }

    /// Where a child, or the parent, goes back to for more work: queued in its last agent phase.
    fn rework(flow: &Blueprint) -> Option<Dest> {
        flow.phases.iter().rev().find(|p| p.step == StepType::Agent).map(|p| Dest { phase: Phase::new(&p.name), waiting: true })
    }
}

impl Engine {
    /// `StartSpec`: one start for the parent; its children come in and run without being started.
    pub(crate) fn start_spec(&mut self, next: &mut BoardState, spec: CardId, repo: &str) -> Result<Vec<Event>, EngineError> {
        let invalid = EngineError::Invalid;
        let name = next.ref_of(spec);
        if !next.cards.iter().any(|c| c.id == spec && c.kind == CardKind::Spec) {
            return Err(invalid(format!("{name} has no children, so there is no Spec to start.")));
        }
        if next.spec_runs.contains_key(&spec) {
            return Err(invalid(format!("{name} is already running.")));
        }
        let children = next.children_of(spec);
        if let Some(circle) = next.blocker_circle(&children) {
            return Err(invalid(format!(
                "{} block each other in a circle, so none could start. Fix: remove one of those blockers, then start again.",
                next.ref_list(&circle)
            )));
        }
        let config = self.project_config(repo)?;
        let (worktree, branch) = if self.is_card_folder_project(repo) {
            (crate::ports::card_folder(repo, spec), None)
        } else {
            let made = self.ports.worktrees.create(repo, spec, &next.short_ref(spec), &config.repo.base_branch)?;
            (made.path, Some(made.branch))
        };
        let record = next.runs.entry(spec).or_default();
        record.worktree = Some(worktree);
        record.branch = branch;
        record.state = RunState::Completed;
        next.put_card(spec, &Dest { phase: Phase::inbox(), waiting: false });
        next.spec_runs.insert(spec, SpecRun { repo: repo.to_string(), ..Default::default() });
        self.take_children(next, spec);
        let members: Vec<CardId> = next.spec_runs[&spec].members.iter().copied().collect();
        let text = format!("You started the Spec: {}", next.ref_list(&members));
        self.record(next, spec, TimelineKind::Decision, text);
        Ok(vec![Event::SpecStarted { spec, children: members }])
    }

    /// Bring the children the Source now gives into the run, and let go of the ones it no longer
    /// does. A child already landed stays landed.
    fn take_children(&mut self, next: &mut BoardState, spec: CardId) {
        let children = next.children_of(spec);
        let Some(run) = next.spec_runs.get_mut(&spec) else { return };
        let landed = run.landed.clone();
        run.members.retain(|m| children.contains(m) || landed.contains(m));
        run.members.extend(children);
        let left = run.left_out.clone();
        // Those still waiting to come in: the new ones, and any taken up again since.
        let new: Vec<CardId> = run.members.iter().copied().filter(|m| !left.contains(m)).collect();
        let repo = run.repo.clone();
        let parent_flow = next.placements.get(&spec).map(|p| p.blueprint.clone());
        for child in new {
            let Some(card) = next.cards.iter().find(|c| c.id == child).cloned() else { continue };
            // A parent inside a parent is its own Spec.
            if card.kind == CardKind::Spec || !card.phase.is_inbox() || card.status != Status::Idle && card.status != Status::Blocked {
                continue;
            }
            // Its own label picks its Blueprint; without one it follows the parent's.
            let labels = next.github.issues.get(&child).map(|m| m.labels.clone()).unwrap_or_default();
            let own = self
                .project_blueprints(&repo)
                .ok()
                .is_some_and(|f| f.blueprints.values().any(|w| w.labels.iter().any(|l| labels.iter().any(|x| x.eq_ignore_ascii_case(l)))));
            if let (false, Some(flow)) = (own, &parent_flow) {
                next.placements.entry(child).or_insert_with(|| crate::placement::Placement::in_inbox(flow)).blueprint = flow.clone();
            }
            if card.kind == CardKind::Idea {
                self.make_ticket(next, child);
            } else {
                self.enter_from_inbox(next, child);
            }
        }
    }

    /// Run on every save: children come and go, finished ones land, and the end is reached.
    pub(crate) fn follow_specs(&mut self, next: &mut BoardState) {
        let specs: Vec<CardId> = next.spec_runs.keys().copied().collect();
        for spec in specs {
            let Some(card) = next.cards.iter().find(|c| c.id == spec).cloned() else {
                next.spec_runs.remove(&spec);
                continue;
            };
            if card.phase.is_done() {
                self.close_spec(next, spec);
                continue;
            }
            self.take_children(next, spec);
            if next.reviews_children(spec) {
                self.follow_reviewed_children(next, spec);
            } else if next.spec_runs[&spec].ending {
                self.end_returned(next, spec);
            } else {
                self.land_children(next, spec);
                self.reach_end(next, spec);
            }
        }
    }

    /// With a review per child there is no review of the whole: each child is delivered to the
    /// base branch, and the run ends when the last one is.
    fn follow_reviewed_children(&mut self, next: &mut BoardState, spec: CardId) {
        let run = next.spec_runs[&spec].clone();
        let mut delivered = run.landed.clone();
        for child in run.members.iter().copied() {
            let done = next.cards.iter().any(|c| c.id == child && c.phase.is_done());
            if done && !delivered.contains(&child) && next.left_out_because(&run, child).is_none() {
                delivered.push(child);
            }
        }
        let waiting = run.members.iter().any(|m| !delivered.contains(m) && !run.left_out.contains(m));
        if let Some(r) = next.spec_runs.get_mut(&spec) {
            r.landed = delivered;
        }
        if waiting {
            return;
        }
        if !next.stays_open(spec) {
            next.put_card(spec, &Dest { phase: Phase::done(), waiting: false });
        }
        self.close_spec(next, spec);
    }

    fn land_children(&mut self, next: &mut BoardState, spec: CardId) {
        let run = next.spec_runs[&spec].clone();
        for child in run.members.iter().copied() {
            if run.landed.contains(&child) || next.left_out_because(&run, child).is_some() {
                continue;
            }
            let Some(card) = next.cards.iter().find(|c| c.id == child).cloned() else { continue };
            if !next.working_done(&card) {
                continue;
            }
            let into = next.runs.get(&spec).and_then(|r| r.worktree.clone()).unwrap_or_default();
            if let Some(branch) = next.runs.get(&child).and_then(|r| r.branch.clone()) {
                if let Err(e) = self.ports.worktrees.merge_branch(&into, &branch) {
                    let onto = next.runs.get(&spec).and_then(|r| r.branch.clone()).unwrap_or_default();
                    let note = format!(
                        "Your work could not be merged into the Spec's branch {onto}: {e}\nMerge {onto} into your branch, settle the conflicts, check that it still works, and commit."
                    );
                    self.return_child(next, spec, child, &note, "Landing hit a conflict; back to work");
                    continue;
                }
            }
            if let Some(r) = next.spec_runs.get_mut(&spec) {
                r.landed.push(child);
            }
            // Where the Source shows statuses, a landed child reads as waiting for the review.
            if matches!(next.stage_of(&card), Stage::Build | Stage::Prove) {
                if let Some(to) = next.review_dest(&card) {
                    next.put_card(child, &to);
                }
            }
            let text = format!("Landed in the branch of {}", next.ref_of(spec));
            self.record(next, child, TimelineKind::Landed, text);
        }
    }

    /// Put a child back to work with `note`. It is no longer landed.
    fn return_child(&mut self, next: &mut BoardState, spec: CardId, child: CardId, note: &str, why: &str) {
        if let Some(r) = next.spec_runs.get_mut(&spec) {
            r.landed.retain(|c| *c != child);
        }
        let record = next.proving.entry(child).or_default();
        record.feedback = Some(note.to_string());
        record.retries_used = 0;
        record.stopped = None;
        next.return_counts.remove(&child);
        let dest = next.cards.iter().find(|c| c.id == child).and_then(|c| next.flow_of(c)).and_then(BoardState::rework);
        if let Some(dest) = dest {
            next.put_card(child, &dest);
        }
        if let Some(c) = next.cards.iter_mut().find(|c| c.id == child) {
            c.status = Status::Idle;
        }
        self.record(next, child, TimelineKind::ChangesRequested, why);
        self.wake_for(next, format!("{why} on card #{child}."), false);
    }

    /// Every child has landed or was left out by the founder: the parent is checked and approved.
    fn reach_end(&mut self, next: &mut BoardState, spec: CardId) {
        let run = &next.spec_runs[&spec];
        let waiting = run.members.iter().any(|m| !run.landed.contains(m) && !run.left_out.contains(m));
        if waiting || run.landed.is_empty() {
            return;
        }
        let landed = run.landed.clone();
        let Some(card) = next.cards.iter().find(|c| c.id == spec).cloned() else { return };
        let Some(flow) = next.flow_of(&card).cloned() else { return };
        let approval = flow.phases.iter().rposition(|p| p.step == StepType::Approval);
        let checks = flow.phases[..approval.unwrap_or(flow.phases.len())].iter().rposition(|p| p.step == StepType::Checks);
        // With nothing for the checks to run, the whole goes straight to its approval.
        let repo = run.repo.clone();
        let nothing = self.project_config(&repo).is_ok_and(|c| c.checks.is_empty())
            && next.github.issues.get(&spec).is_none_or(|m| crate::engine::parse_criteria(&m.body).is_empty());
        let Some(at) = checks.filter(|_| !nothing || approval.is_none()).or(approval) else { return };
        if let Some(r) = next.spec_runs.get_mut(&spec) {
            r.ending = true;
        }
        if let Some(c) = next.cards.iter_mut().find(|c| c.id == spec) {
            c.kind = CardKind::Ticket;
            c.status = Status::Idle;
        }
        next.put_card(spec, &Dest { phase: Phase::new(&flow.phases[at].name), waiting: false });
        next.plans.insert(
            spec,
            Plan {
                summary: String::new(),
                proof_kinds: vec![],
                criteria: Default::default(),
                split: Default::default(),
                pr_group: landed.clone(),
                state: PlanState::Approved,
                notes: vec![],
                approved_at: Some(self.ports.clock.now_unix()),
            },
        );
        next.carries.insert(spec, landed.clone());
        let text = format!("Every child has landed: {}", next.ref_list(&landed));
        self.record(next, spec, TimelineKind::Decision, text);
    }

    /// The parent's checks failed on the whole, or a new child appeared: the run opens again.
    fn end_returned(&mut self, next: &mut BoardState, spec: CardId) {
        let run = next.spec_runs[&spec].clone();
        let Some(card) = next.cards.iter().find(|c| c.id == spec).cloned() else { return };
        if card.status == Status::Running || next.pull_requests.values().any(|p| p.lead == spec) {
            return;
        }
        // The whole passed its checks: on to the one approval.
        let passed = next.stage_of(&card) == Stage::Prove
            && next.proving.get(&spec).and_then(|p| p.runs.last()).is_some_and(|r| r.passed && !r.superseded);
        if let Some(to) = next.review_dest(&card).filter(|_| passed) {
            next.put_card(spec, &to);
        }
        let failed = matches!(next.stage_of(&card), Stage::Build | Stage::Queued);
        let joined = run.members.iter().any(|m| !run.landed.contains(m) && !run.left_out.contains(m));
        if !failed && !joined {
            return;
        }
        let feedback = next.proving.get_mut(&spec).and_then(|p| p.feedback.take());
        self.reopen(next, spec);
        if let (true, Some(last)) = (failed, run.landed.last()) {
            let note = format!(
                "The checks of the whole Spec failed after your work landed.\n{}",
                feedback.unwrap_or_default()
            );
            self.return_child(next, spec, *last, &note, "A check failed on the whole Spec; back to work");
        }
    }

    /// The parent stops being a card of its own and waits for its children again.
    fn reopen(&mut self, next: &mut BoardState, spec: CardId) {
        if let Some(r) = next.spec_runs.get_mut(&spec) {
            r.ending = false;
        }
        next.plans.remove(&spec);
        next.carries.remove(&spec);
        next.put_card(spec, &Dest { phase: Phase::inbox(), waiting: false });
        if let Some(c) = next.cards.iter_mut().find(|c| c.id == spec) {
            c.kind = CardKind::Spec;
            c.status = Status::Idle;
        }
    }

    /// The parent was delivered. With a child never built it stays open, saying which.
    fn close_spec(&mut self, next: &mut BoardState, spec: CardId) {
        if next.stays_open(spec) {
            let run = next.spec_runs[&spec].clone();
            let open: Vec<String> = run
                .members
                .iter()
                .filter(|m| !run.landed.contains(m))
                .map(|m| format!("{} ({})", next.ref_of(*m), next.left_out_because(&run, *m).unwrap_or("not built")))
                .collect();
            self.reopen(next, spec);
            let text = format!("Delivered without {}, so this stays open.", open.join(", "));
            self.record(next, spec, TimelineKind::Decision, text);
        }
        next.spec_runs.remove(&spec);
    }

    /// `SendSpecBack`: the note is for some of the children; only those run again.
    pub(crate) fn send_spec_back(
        &mut self,
        next: &mut BoardState,
        spec: CardId,
        children: &[CardId],
        note: &str,
    ) -> Result<Vec<Event>, EngineError> {
        let invalid = EngineError::Invalid;
        let note = note.trim();
        let run = next.spec_runs.get(&spec).filter(|r| r.ending).cloned();
        let Some(run) = run else { return Err(invalid("this Spec is not waiting for your review.".into())) };
        if note.is_empty() || children.is_empty() {
            return Err(invalid("there is nothing to change. Fix: choose the children and write what to change.".into()));
        }
        if let Some(stranger) = children.iter().find(|c| !run.landed.contains(c)) {
            return Err(invalid(format!("{} is not part of this review.", next.ref_of(*stranger))));
        }
        if next.pull_requests.values().any(|p| p.lead == spec) {
            return Err(invalid("its pull request is already open. Fix: close it on GitHub first, then send the Spec back.".into()));
        }
        self.reopen(next, spec);
        for child in children {
            let text = format!("The founder asked for changes on the whole Spec. Make yours:\n- {note}");
            self.return_child(next, spec, *child, &text, "You asked for changes");
        }
        let list = next.ref_list(children);
        self.record(next, spec, TimelineKind::ChangesRequested, format!("You asked {list} for changes: {note}"));
        Ok(vec![Event::SpecSentBack { spec, children: children.to_vec() }])
    }

    /// `LeaveOut` / `TakeBack`: whether a child is built in its Spec run.
    pub(crate) fn leave_out(&mut self, next: &mut BoardState, child: CardId, out: bool) -> Result<Vec<Event>, EngineError> {
        let Some((spec, run)) = next.spec_of(child).map(|(s, r)| (s, r.clone())) else {
            return Err(EngineError::Invalid("that card is not part of a Spec that is running.".into()));
        };
        if run.landed.contains(&child) {
            return Err(EngineError::Invalid("it has already landed, so it stays.".into()));
        }
        if let Some(r) = next.spec_runs.get_mut(&spec) {
            if out {
                r.left_out.insert(child);
            } else {
                r.left_out.remove(&child);
            }
        }
        let text = if out { "You left this out of the Spec" } else { "You took this back into the Spec" };
        self.record(next, child, TimelineKind::Decision, text);
        Ok(vec![])
    }

    /// `PauseSpec`: stop new work on a running Spec or one child, or let it go on again.
    pub(crate) fn pause_spec(&mut self, next: &mut BoardState, card: CardId, paused: bool) -> Result<Vec<Event>, EngineError> {
        let target = if next.spec_runs.contains_key(&card) { Some(card) } else { next.spec_of(card).map(|(s, _)| s) };
        let Some(spec) = target else {
            return Err(EngineError::Invalid("that card is not part of a Spec that is running.".into()));
        };
        let whole = spec == card;
        if let Some(r) = next.spec_runs.get_mut(&spec) {
            match (whole, paused) {
                (true, p) => r.paused = p,
                (false, true) => {
                    r.paused_children.insert(card);
                }
                (false, false) => {
                    r.paused_children.remove(&card);
                }
            }
        }
        let text = match (whole, paused) {
            (true, true) => "You paused the Spec: nothing new starts until you go on",
            (true, false) => "You let the Spec go on",
            (false, true) => "You paused this child: nothing new starts on it until you go on",
            (false, false) => "You let this child go on",
        };
        self.record(next, card, TimelineKind::Decision, text);
        Ok(vec![])
    }

    /// The children in the order they run, each with where it is. Blockers inside the Spec come
    /// first; otherwise the Source's order stands.
    pub(crate) fn spec_order(&self, spec: CardId) -> Vec<SpecChild> {
        let state = self.state();
        let ids = state.children_of(spec);
        let blockers = |id: CardId| state.github.issues.get(&id).map(|m| m.blocked_by.clone()).unwrap_or_default();
        // A child comes after those of its blockers that are in the Spec.
        let mut placed: Vec<CardId> = vec![];
        while placed.len() < ids.len() {
            let next = ids.iter().copied().find(|id| !placed.contains(id) && blockers(*id).iter().all(|b| !ids.contains(b) || placed.contains(b)));
            // A circle is refused at the start; if one is here, the rest follow in the Source's order.
            match next.or_else(|| ids.iter().copied().find(|id| !placed.contains(id))) {
                Some(id) => placed.push(id),
                None => break,
            }
        }
        let default = SpecRun::default();
        let run = state.spec_runs.get(&spec).unwrap_or(&default);
        placed
            .into_iter()
            .filter_map(|id| {
                let card = state.cards.iter().find(|c| c.id == id)?;
                let all = blockers(id);
                let waits_for: Vec<CardId> = all.iter().copied().filter(|b| !state.blocker_met(id, *b)).collect();
                let closed = state.github.issues.get(&id).is_some_and(|m| m.state == IssueState::Closed);
                let why = state.left_out_because(run, id);
                let stage = if run.landed.contains(&id) {
                    ChildStage::Landed
                } else if card.phase.is_done() {
                    ChildStage::Done
                } else if why.is_some() {
                    ChildStage::LeftOut
                } else if closed {
                    ChildStage::Done
                } else if state.spec_runs.contains_key(&spec) && (run.paused || run.paused_children.contains(&id)) {
                    ChildStage::Paused
                } else if card.status == Status::Failed {
                    ChildStage::Failed
                } else if card.status == Status::NeedsYou {
                    ChildStage::NeedsYou
                } else if card.status == Status::Running {
                    ChildStage::Running
                } else if !waits_for.is_empty() {
                    ChildStage::Waiting
                } else {
                    ChildStage::Ready
                };
                Some(SpecChild { id, stage, waits_for, why: why.map(str::to_string), blockers: all })
            })
            .collect()
    }

    /// The children that would wait if `card` were left out: those it blocks, and theirs.
    pub fn waits_on(&self, card: CardId) -> Vec<CardId> {
        let state = self.state();
        let Some((_, run)) = state.spec_of(card) else { return vec![] };
        let mut held = BTreeSet::from([card]);
        loop {
            let more: Vec<CardId> = run
                .members
                .iter()
                .copied()
                .filter(|m| !held.contains(m) && !run.landed.contains(m))
                .filter(|m| state.github.issues.get(m).is_some_and(|i| i.blocked_by.iter().any(|b| held.contains(b))))
                .collect();
            if more.is_empty() {
                break;
            }
            held.extend(more);
        }
        held.remove(&card);
        held.into_iter().collect()
    }

    /// Why each child of a running Spec that has not landed is not moving.
    pub(crate) fn spec_holds(&self, spec: CardId) -> BTreeMap<CardId, String> {
        let state = self.state();
        let Some(run) = state.spec_runs.get(&spec) else { return BTreeMap::new() };
        let mut out = BTreeMap::new();
        for child in run.members.iter().filter(|m| !run.landed.contains(m)) {
            let Some(card) = state.cards.iter().find(|c| c.id == *child) else { continue };
            let blockers: Vec<CardId> = state
                .github
                .issues
                .get(child)
                .map(|m| m.blocked_by.iter().copied().filter(|b| !state.blocker_met(*child, *b)).collect())
                .unwrap_or_default();
            let why = if let Some(why) = state.left_out_because(run, *child) {
                format!("Not built: {why}")
            } else if card.status == Status::Failed {
                "Failed".to_string()
            } else if card.status == Status::NeedsYou {
                "Needs you".to_string()
            } else if !blockers.is_empty() {
                format!("Waits for {}", state.ref_list(&blockers))
            } else {
                continue;
            };
            out.insert(*child, why);
        }
        out
    }

    /// What the running Specs are ready to do, up to the Project's limit: plans to draft, builds
    /// to start or take up again, and the checks of a finished whole. Each is marked running.
    pub(crate) fn prepare_spec_work(&mut self, repo: &str) -> Vec<SpecWork> {
        let mut out = vec![];
        if self.usage_paused() || self.state.spec_runs.is_empty() {
            return out;
        }
        // A Card without Git shares its Spec's folder, so its children run one at a time.
        let limit = if self.is_card_folder_project(repo) {
            1
        } else {
            self.project_config(repo).map(|c| c.limits.concurrency as usize).unwrap_or(1)
        };
        // The Orchestrator, when on, directs the children itself.
        let directing = self.state.orchestrator.enabled;
        let mut ordered: Vec<CardId> = self.state.waiting_order.clone();
        let specs: Vec<CardId> = self.state.spec_runs.keys().copied().collect();
        for spec in specs {
            let Some(run) = self.state.spec_runs.get(&spec).cloned() else { continue };
            if run.ending {
                let ready = self.state.cards.iter().any(|c| c.id == spec && c.status == Status::Idle && self.state.stage_of(c) == Stage::Prove);
                if ready && !self.state.proving.get(&spec).is_some_and(|p| p.stopped.is_some()) {
                    match self.prepare_proving(spec, repo) {
                        Ok(job) => out.push(SpecWork::Prove(spec, job)),
                        Err(e) => self.stall(spec, &format!("the Spec could not start it: {e}")),
                    }
                }
                continue;
            }
            if directing {
                continue;
            }
            let mut members: Vec<CardId> = run.members.iter().copied().collect();
            ordered.retain(|c| self.state.cards.iter().any(|x| x.id == *c));
            members.sort_by_key(|m| ordered.iter().position(|o| o == m).unwrap_or(usize::MAX));
            for child in members {
                // The limit is the Project's, shared with every other card on the board.
                let running = self.state.cards.iter().filter(|c| c.status == Status::Running).count();
                if running >= limit {
                    break;
                }
                let Some(card) = self.state.cards.iter().find(|c| c.id == child).cloned() else { continue };
                if card.status != Status::Idle
                    || run.landed.contains(&child)
                    || self.state.left_out_because(&run, child).is_some()
                    || run.paused
                    || run.paused_children.contains(&child)
                    || self.state.usage.held.contains_key(&child)
                    || crate::plans::has_open_blocker(&self.state, child)
                {
                    continue;
                }
                let has_plan = self.state.plans.get(&child).is_some_and(|p| matches!(p.state, PlanState::Proposed | PlanState::Approved));
                let work = match self.state.stage_of(&card) {
                    Stage::Plan if !has_plan => self.prepare_plan(child, repo).map(|p| Some(SpecWork::Plan(p))),
                    Stage::Queued => self.prepare_run(child, repo, None, false).map(|p| Some(SpecWork::Build(child, p))),
                    Stage::Prove if !self.state.proving.get(&child).is_some_and(|p| p.stopped.is_some() || !p.runs.is_empty()) => {
                        self.prepare_proving(child, repo).map(|p| Some(SpecWork::Prove(child, p)))
                    }
                    _ => Ok(None),
                };
                match work {
                    Ok(Some(job)) => out.push(job),
                    Ok(None) => {}
                    Err(e) => self.stall(child, &format!("the Spec could not start it: {e}")),
                }
            }
        }
        out
    }

    /// `RunSpecs`: do everything the running Specs can do now, one job after another.
    pub(crate) fn run_specs(&mut self, repo: &str, emit: &mut dyn FnMut(&Event)) -> Result<Vec<Event>, EngineError> {
        let mut events = vec![];
        // Bounded, so a card that stays ready through a fault cannot spin.
        for _ in 0..crate::job::CHAIN_CAP {
            let ready = self.prepare_spec_work(repo);
            if ready.is_empty() {
                break;
            }
            for work in ready {
                let job = match work {
                    SpecWork::Plan(p) => crate::job::Job::new(p, repo),
                    SpecWork::Build(_, p) => crate::job::Job::new(p, repo),
                    SpecWork::Prove(_, p) => crate::job::Job::new(p, repo),
                };
                events.extend(self.drive(job, true, emit)?);
            }
        }
        Ok(events)
    }
}
