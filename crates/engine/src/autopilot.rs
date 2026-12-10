//! Autopilot: the board does the board-owned, non-gate steps by itself, and stops at every
//! founder gate.
//!
//! What it may do is exactly what an agent or the board is already allowed to do:
//! - draft a plan for a Ticket in Planning with no plan (and move an Inbox Ticket there),
//! - start Building on Ready cards (the builder's rules: blockers, `[limits] concurrency`),
//! - resume a card sent back from Proving, so the failure text reaches the agent (retries are
//!   already bounded by `[limits] retries`),
//! - move a cleanly built card Building to Proving (an agent edge) and run Proving,
//! - open the draft pull request after the founder's `SendToReview`,
//! - pick up a card whose run the app lost by closing, up to the same number of tries.
//!
//! Two things it does only when `[autopilot]` in the project file says so: take an issue labelled
//! `ready-for-agent` with acceptance criteria as written (`build_ready_issues`), and send a card
//! whose Proving passed to review so the draft pull request opens (`open_pull_request`).
//!
//! What it never does: approve a plan, merge, approve a gate or an outward action, move a card
//! back, or retry a run that failed on its own. Unless told to open the pull request, when
//! Proving passes it stops and marks the
//! card Needs you ("ready to send to review"). Every step is a timeline entry naming who did it and
//! why, and an `AutopilotActed` event.
//!
//! A pass is stepwise so the shell never holds the engine during a run: [`Engine::autopilot_begin`],
//! then [`Engine::autopilot_next`] until it returns `None` (each returned [`AutopilotWork`] is
//! executed off the engine and handed to [`Engine::autopilot_finish_work`]), then
//! [`Engine::autopilot_end`]. `Command::AutopilotTick` does all of it in one blocking dispatch.

use std::collections::{BTreeMap, BTreeSet};

use serde::{Deserialize, Serialize};

use crate::placement::Stage;
use crate::workflow::StepType;
use crate::plans::{has_open_blocker, issue_closed, ordered_waiting};
use crate::recovery::{needs_you_reason, RECOVERED_TEXT};
use crate::{
    BoardState, Card, CardId, CardKind, Command, Engine, EngineError, Event, Mover, Phase, PlanReport, PlanState,
    PreparedPlan, PreparedProving, PreparedRun, ProvingReport, RunReport, RunState, Status, TimelineKind,
};

/// The issue label that says the founder has done the planning.
const READY_LABEL: &str = "ready-for-agent";

/// How many times a step may fail before autopilot gives up on it and asks the founder.
const MAX_TRIES: u32 = 3;
/// Actions kept in `AutopilotState.recent`.
const RECENT_KEPT: usize = 20;

/// The project-level switch and what autopilot has done lately. Part of `BoardState`.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct AutopilotState {
    /// `None` until the founder uses the switch: then `[limits] autopilot` in factory.toml decides
    /// (off when that is absent too).
    #[serde(default)]
    pub enabled: Option<bool>,
    /// The local checkout the shell ticks.
    #[serde(default)]
    pub repo: Option<String>,
    #[serde(default)]
    pub last_tick_at: Option<u64>,
    /// The latest things autopilot did, oldest first (bounded).
    #[serde(default)]
    pub recent: Vec<AutopilotAction>,
    /// Cards it looked at and left alone in the last pass, each with the reason.
    #[serde(default)]
    pub held: Vec<AutopilotHeld>,
    /// Failed tries per step (`"card:step"`), cleared when the step works.
    #[serde(default)]
    pub tries: BTreeMap<String, u32>,
}

/// One thing autopilot did.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AutopilotAction {
    pub at: u64,
    pub card: CardId,
    /// `planned`, `moved_to_proving`, `proving`, `building`, `rebuilding`, `ready_for_review`,
    /// `opened_pull_request` or `gave_up`.
    pub action: String,
    /// Who did it and why, in plain words (the same text is on the card's timeline).
    pub text: String,
}

/// A card autopilot did not act on, and why.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AutopilotHeld {
    pub card: CardId,
    pub title: String,
    pub reason: String,
}

/// What the Autopilot screen shows.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct AutopilotStatus {
    pub enabled: bool,
    /// True when `enabled` comes from `[limits] autopilot` because the switch was never used.
    pub from_config: bool,
    /// The checkout the shell ticks, once known.
    pub repo: Option<String>,
    pub last_tick_at: Option<u64>,
    /// The latest things it did, oldest first.
    pub did: Vec<AutopilotAction>,
    /// Cards waiting on the founder right now (Needs you or Failed), with why.
    pub waiting_on_you: Vec<AutopilotHeld>,
    /// Cards it skipped in the last pass, with why (cards that moved on since are dropped).
    pub held: Vec<AutopilotHeld>,
}

/// One unit of work a pass starts. Execute it off the engine, then finish it.
pub struct AutopilotWork {
    card: CardId,
    kind: WorkKind,
}

enum WorkKind {
    Run(PreparedRun),
    Prove(PreparedProving),
    Plan(PreparedPlan),
}

/// What [`AutopilotWork::execute`] produced, for [`Engine::autopilot_finish_work`].
pub enum AutopilotReport {
    Run(RunReport),
    Prove(ProvingReport),
    Plan(PlanReport),
}

impl AutopilotWork {
    pub fn card(&self) -> CardId {
        self.card
    }

    /// Run it. Touches no engine state; progress events go to `emit`.
    pub fn execute(&self, emit: &mut dyn FnMut(Event)) -> AutopilotReport {
        match &self.kind {
            WorkKind::Run(p) => AutopilotReport::Run(p.execute(emit)),
            WorkKind::Prove(p) => AutopilotReport::Prove(p.execute(emit)),
            WorkKind::Plan(p) => AutopilotReport::Plan(p.execute(emit)),
        }
    }
}

/// The state of one pass.
pub struct AutopilotPass {
    repo: String,
    active: bool,
    done: BTreeSet<(CardId, &'static str)>,
    did: Vec<AutopilotAction>,
    held: Vec<AutopilotHeld>,
    /// Events from the steps autopilot did itself (moves, notes, the pull request). Take them
    /// with [`AutopilotPass::take_events`] after each call.
    events: Vec<Event>,
}

impl AutopilotPass {
    pub fn take_events(&mut self) -> Vec<Event> {
        std::mem::take(&mut self.events)
    }
}

/// What a Proving card needs, read from its timeline: the order of the last move into Proving
/// and the last result decides whether the current build has been proved yet.
enum ProvingNeed {
    Run,
    Passed,
    Failed,
}

fn proving_need(state: &BoardState, card: &Card) -> ProvingNeed {
    let timeline = state.timelines.get(&card.id).map(Vec::as_slice).unwrap_or(&[]);
    let last_in = timeline.iter().rposition(|e| matches!(&e.kind, TimelineKind::Moved { to, .. } if *to == card.phase));
    let last_result =
        timeline.iter().rposition(|e| matches!(e.kind, TimelineKind::ProvingPassed | TimelineKind::ProvingFailed));
    match (last_in, last_result) {
        (_, None) => ProvingNeed::Run,
        (Some(i), Some(r)) if i > r => ProvingNeed::Run,
        (_, Some(r)) if timeline[r].kind == TimelineKind::ProvingPassed => ProvingNeed::Passed,
        _ => ProvingNeed::Failed,
    }
}

fn step_key(card: CardId, step: &str) -> String {
    format!("{card}:{step}")
}

enum Pick {
    /// Something was done in place; look again.
    Again,
    Work(AutopilotWork),
    Nothing,
}

impl Engine {
    /// Whether autopilot is on, and whether that came from the project file's default.
    fn autopilot_enabled(&self, repo: Option<&str>) -> (bool, bool) {
        match self.state.autopilot.enabled {
            Some(b) => (b, false),
            None => {
                let from_file = repo
                    .or(self.state.autopilot.repo.as_deref())
                    .and_then(|r| self.project_config(r).ok())
                    .and_then(|c| c.limits.autopilot)
                    .unwrap_or(false);
                (from_file, from_file)
            }
        }
    }

    /// The checkout to tick, when autopilot is on and the board knows one. The shell asks this
    /// every 30 seconds.
    pub fn autopilot_target(&self) -> Option<String> {
        let repo = self.state.autopilot.repo.clone()?;
        self.autopilot_enabled(Some(&repo)).0.then_some(repo)
    }

    /// Autopilot's state for the UI: on or off, the last pass, what waits on the founder.
    pub fn autopilot_status(&self) -> AutopilotStatus {
        let a = &self.state.autopilot;
        let (enabled, from_config) = self.autopilot_enabled(None);
        let waiting_on_you = self
            .state
            .cards
            .iter()
            .filter(|c| c.kind != CardKind::Spec && matches!(c.status, Status::NeedsYou | Status::Failed))
            .map(|c| AutopilotHeld { card: c.id, title: c.title.clone(), reason: needs_you_reason(&self.state, c) })
            .collect();
        let held = a
            .held
            .iter()
            .filter(|h| {
                h.card == 0
                    || self
                        .state
                        .cards
                        .iter()
                        .any(|c| c.id == h.card && !matches!(c.status, Status::Running | Status::NeedsYou | Status::Failed) && !c.phase.is_done())
            })
            .cloned()
            .collect();
        AutopilotStatus {
            enabled,
            from_config,
            repo: a.repo.clone(),
            last_tick_at: a.last_tick_at,
            did: a.recent.clone(),
            waiting_on_you,
            held,
        }
    }

    /// `Command::SetAutopilot`. Turning it on needs a readable project file.
    pub(crate) fn set_autopilot(
        &self,
        next: &mut BoardState,
        repo: &str,
        enabled: bool,
    ) -> Result<Vec<Event>, EngineError> {
        if repo.trim().is_empty() {
            return Err(EngineError::Invalid("autopilot needs the local checkout folder. Fix: connect a project first.".into()));
        }
        if enabled {
            self.project_config(repo)?;
        }
        next.autopilot.enabled = Some(enabled);
        next.autopilot.repo = Some(repo.to_string());
        if !enabled {
            next.autopilot.held.clear();
        }
        Ok(vec![Event::AutopilotSet { enabled }])
    }

    /// Start a pass. An inactive pass (autopilot off) does nothing at every step.
    pub fn autopilot_begin(&mut self, repo: &str) -> Result<AutopilotPass, EngineError> {
        let active = self.autopilot_enabled(Some(repo)).0;
        if active && self.state.autopilot.repo.as_deref() != Some(repo) {
            let mut next = self.state.clone();
            next.autopilot.repo = Some(repo.to_string());
            self.commit(next)?;
        }
        Ok(AutopilotPass {
            repo: repo.to_string(),
            active,
            done: BTreeSet::new(),
            did: vec![],
            held: vec![],
            events: vec![],
        })
    }

    /// The next piece of work to start, or `None` when the pass has nothing more. Things
    /// autopilot does in place (moves, the pull request, the ready-for-review mark) happen inside
    /// this call; their events are in `pass.take_events()`.
    pub fn autopilot_next(&mut self, pass: &mut AutopilotPass) -> Result<Option<AutopilotWork>, EngineError> {
        if !pass.active {
            return Ok(None);
        }
        let config = match self.project_config(&pass.repo) {
            Ok(c) => c,
            Err(e) => {
                pass.held = vec![AutopilotHeld { card: 0, title: "Project file".into(), reason: e.to_string() }];
                return Ok(None);
            }
        };
        loop {
            match self.pick(pass, &config)? {
                Pick::Again => continue,
                Pick::Work(w) => return Ok(Some(w)),
                Pick::Nothing => {
                    pass.held = self.held_cards(config.limits.concurrency);
                    return Ok(None);
                }
            }
        }
    }

    /// Record a started piece of work. Saves the board and returns the closing events.
    pub fn autopilot_finish_work(
        &mut self,
        work: &AutopilotWork,
        report: AutopilotReport,
    ) -> Result<Vec<Event>, EngineError> {
        match (&work.kind, report) {
            (WorkKind::Run(p), AutopilotReport::Run(r)) => self.finish_run(p, r),
            (WorkKind::Prove(p), AutopilotReport::Prove(r)) => self.finish_proving(p, r),
            (WorkKind::Plan(p), AutopilotReport::Plan(r)) => self.finish_plan(p, r),
            _ => Err(EngineError::Invalid("autopilot work and its report do not match".into())),
        }
    }

    /// End a pass: remember when it ran, what it did and what it left. Nothing happens for an
    /// inactive pass.
    pub fn autopilot_end(&mut self, pass: AutopilotPass) -> Result<Vec<Event>, EngineError> {
        if !pass.active {
            return Ok(vec![]);
        }
        let mut next = self.state.clone();
        let a = &mut next.autopilot;
        a.last_tick_at = Some(self.ports.clock.now_unix());
        a.recent.extend(pass.did.iter().cloned());
        let excess = a.recent.len().saturating_sub(RECENT_KEPT);
        a.recent.drain(..excess);
        a.held = pass.held;
        self.commit(next)?;
        Ok(vec![Event::AutopilotTicked { did: pass.did.len() }])
    }

    /// `Command::AutopilotTick`: a whole pass in one blocking dispatch.
    pub(crate) fn autopilot_blocking(
        &mut self,
        repo: &str,
        emit: &mut dyn FnMut(&Event),
    ) -> Result<Vec<Event>, EngineError> {
        let mut pass = self.autopilot_begin(repo)?;
        let mut events: Vec<Event> = vec![];
        loop {
            let work = self.autopilot_next(&mut pass)?;
            for e in pass.take_events() {
                emit(&e);
                events.push(e);
            }
            let Some(work) = work else { break };
            let report = work.execute(&mut |e| {
                emit(&e);
                events.push(e);
            });
            for e in self.autopilot_finish_work(&work, report)? {
                emit(&e);
                events.push(e);
            }
        }
        for e in self.autopilot_end(pass)? {
            emit(&e);
            events.push(e);
        }
        Ok(events)
    }

    // --- one decision -----------------------------------------------------------------

    fn pick(&mut self, pass: &mut AutopilotPass, config: &crate::config::ProjectConfig) -> Result<Pick, EngineError> {
        let concurrency = config.limits.concurrency as usize;
        let cards: Vec<Card> = self.state.cards.iter().filter(|c| c.kind != CardKind::Spec).cloned().collect();
        let stage = |c: &Card| self.state.stage_of(c);
        let running = |stages: &[Stage]| {
            cards.iter().filter(|c| c.status == Status::Running && stages.contains(&stage(c))).count()
        };
        let slots = concurrency.saturating_sub(running(&[Stage::Build, Stage::Prove]));
        let plan_slots = concurrency.saturating_sub(running(&[Stage::Plan]));
        // Closed on GitHub: no step is taken on it, though a run already going still holds its slot.
        let cards: Vec<Card> = cards.into_iter().filter(|c| !issue_closed(&self.state, c.id)).collect();
        let stage = |c: &Card| self.state.stage_of(c);

        // 0. Runs the app lost by closing: put the card back to work.
        for c in cards.iter().filter(|c| c.status == Status::Failed && self.lost_by_closing(c.id)) {
            if self.tries_spent(c.id, "recover") || pass.done.contains(&(c.id, "recover")) {
                continue;
            }
            pass.done.insert((c.id, "recover"));
            self.recover_card(pass, c.id)?;
            return Ok(Pick::Again);
        }

        // 1. After the founder's send to review: open the draft pull request.
        for c in cards.iter().filter(|c| stage(c) == Stage::Review && matches!(c.kind, CardKind::Idea | CardKind::Ticket)) {
            if !self.todo(pass, c, "open_pr") || crate::pr::pull_request_of(&self.state, c.id).is_some() {
                continue;
            }
            if self.pr_blocker(c.id).is_some() {
                continue;
            }
            pass.done.insert((c.id, "open_pr"));
            return self.open_pr(pass, c.id);
        }

        // 1b. A rework the founder sent to review again: update its pull request.
        let stale = self.state.pull_requests.values().find(|pr| {
            cards.iter().any(|c| c.id == pr.lead && stage(c) == Stage::Review && self.todo(pass, c, "update_pr"))
                && !self.state.cards.iter().any(|c| c.id == pr.number && c.phase.is_done())
                && crate::pr::is_stale(&self.state, pr)
                && Self::require_in_review(&self.state, &pr.tickets).is_ok()
        });
        if let Some(lead) = stale.map(|pr| pr.lead) {
            pass.done.insert((lead, "update_pr"));
            return self.update_pr(pass, lead);
        }

        // 2. Proving cards: prove the new build, or stop at a pass.
        for c in cards.iter().filter(|c| stage(c) == Stage::Prove) {
            match proving_need(&self.state, c) {
                ProvingNeed::Passed => {
                    if !self.todo(pass, c, "ready") {
                        continue;
                    }
                    pass.done.insert((c.id, "ready"));
                    let next = self.state.next_dest(c);
                    if self.agent_refusal(&self.state, c, &next).is_none() {
                        let what = format!("moved this to {} because Proving passed", next.phase);
                        self.move_card(pass, c.id, next.phase, "advanced", &what)?;
                    } else if config.autopilot.open_pull_request && self.review_ends_in_pull_request(c, &next) {
                        self.send_passed_to_review(pass, c.id)?;
                    } else {
                        self.mark_ready(pass, c.id)?;
                    }
                    return Ok(Pick::Again);
                }
                ProvingNeed::Failed => {
                    // Stopped for the founder, and the project's Checks have since been edited
                    // (a broken one fixed, say): the same build is worth proving again.
                    let stopped = self.state.proving.get(&c.id).is_some_and(|p| p.stopped.is_some());
                    if !stopped
                        || c.status != Status::NeedsYou
                        || slots == 0
                        || pass.done.contains(&(c.id, "reprove"))
                        || !self.checks_changed(c, config)
                    {
                        continue;
                    }
                    pass.done.insert((c.id, "reprove"));
                    let mut next = self.state.clone();
                    if let Some(card) = next.cards.iter_mut().find(|x| x.id == c.id) {
                        card.status = Status::Idle;
                    }
                    self.commit(next)?;
                    return self.start_proving(pass, c.id);
                }
                ProvingNeed::Run => {
                    if !self.todo(pass, c, "prove") || slots == 0 || self.state.runs.get(&c.id).and_then(|r| r.worktree.as_ref()).is_none() {
                        continue;
                    }
                    pass.done.insert((c.id, "prove"));
                    return self.start_proving(pass, c.id);
                }
            }
        }

        // 3. Building cards that are idle: resume after a failed proving, or move a finished build on.
        for c in cards.iter().filter(|c| stage(c) == Stage::Build) {
            let run = self.state.runs.get(&c.id);
            let lost = run.is_some_and(|r| r.state == RunState::Failed && r.reason.as_deref() == Some(RECOVERED_TEXT));
            if lost && !c.waiting && self.todo(pass, c, "restart") {
                if slots == 0 {
                    continue;
                }
                pass.done.insert((c.id, "restart"));
                let resume = run.is_some_and(|r| r.worktree.is_some() && r.session_id.is_some());
                return self.start_build(pass, c.id, resume);
            }
            let feedback = self.state.proving.get(&c.id).is_some_and(|p| p.feedback.is_some());
            let rework = run.is_some_and(|r| r.rework);
            if (feedback || rework) && self.todo(pass, c, "rebuild") {
                if slots == 0 || !run.is_some_and(|r| r.worktree.is_some() && r.session_id.is_some()) {
                    continue;
                }
                pass.done.insert((c.id, "rebuild"));
                return self.start_build(pass, c.id, true);
            }
            if !feedback
                && !rework
                && self.todo(pass, c, "move_to_proving")
                && slots > 0
                && run.is_some_and(|r| r.state == RunState::Completed && r.worktree.is_some())
            {
                pass.done.insert((c.id, "move_to_proving"));
                let next = self.state.next_dest(c);
                if self.agent_refusal(&self.state, c, &next).is_none() {
                    self.move_to_proving(pass, c.id, next.phase)?;
                } else {
                    let text = format!(
                        "Autopilot stopped here: the build is done and {} needs you. Moving it on is your call.",
                        if next.phase.is_done() { "finishing it".to_string() } else { next.phase.to_string() }
                    );
                    self.stop_for_founder(pass, c.id, "build_done", text)?;
                }
                return Ok(Pick::Again);
            }
        }

        // 3b. Issues the founder marked ready: take them as written, so they queue for the builder.
        if config.autopilot.build_ready_issues {
            for c in cards.iter().filter(|c| self.marked_ready(c) && stage(c) == Stage::Inbox) {
                if !self.todo(pass, c, "take") {
                    continue;
                }
                pass.done.insert((c.id, "take"));
                self.take_as_written(pass, c.id)?;
                return Ok(Pick::Again);
            }
        }

        // 4. Ready cards, in the founder's order: the builder's rules.
        if slots > 0 {
            for c in ordered_waiting(&self.state).iter().filter(|c| c.kind != CardKind::Spec) {
                if self.todo(pass, c, "build") && !has_open_blocker(&self.state, c.id) && !issue_closed(&self.state, c.id) {
                    pass.done.insert((c.id, "build"));
                    return self.start_build(pass, c.id, false);
                }
            }
        }

        // 5. Tickets with no plan: draft one (an Inbox Ticket goes to Planning first, an agent edge).
        if plan_slots > 0 {
            let plans_first = |c: &Card| self.state.flow_of(c).is_some_and(|f| f.plan_phase().is_some());
            for c in cards.iter().filter(|c| {
                c.kind == CardKind::Ticket && (stage(c) == Stage::Plan || (stage(c) == Stage::Inbox && plans_first(c)))
            }) {
                let planned = self
                    .state
                    .plans
                    .get(&c.id)
                    .is_some_and(|p| !matches!(p.state, PlanState::Denied));
                if planned || !self.todo(pass, c, "plan") {
                    continue;
                }
                pass.done.insert((c.id, "plan"));
                if c.phase.is_inbox() {
                    let first = self.state.first_dest(c);
                    let what = format!("moved this to {} to draft its plan", first.phase);
                    self.move_card(pass, c.id, first.phase, "planned", &what)?;
                }
                return self.start_plan(pass, c.id);
            }
        }
        Ok(Pick::Nothing)
    }

    /// Whether the card's last run, planning or proving was cut off by the app closing.
    fn lost_by_closing(&self, card: CardId) -> bool {
        self.state
            .timelines
            .get(&card)
            .and_then(|t| t.iter().rev().find(|e| e.kind != TimelineKind::Autopilot))
            .is_some_and(|e| e.kind == TimelineKind::Recovered)
    }

    fn recover_card(&mut self, pass: &mut AutopilotPass, card: CardId) -> Result<(), EngineError> {
        let mut next = self.state.clone();
        *next.autopilot.tries.entry(step_key(card, "recover")).or_default() += 1;
        if let Some(c) = next.cards.iter_mut().find(|c| c.id == card) {
            c.status = Status::Idle;
        }
        self.note_in(&mut next, pass, card, "recovered", "Autopilot picked this up again: the app closed while it ran.".into());
        self.commit(next)?;
        pass.events.extend(self.notices());
        Ok(())
    }

    /// An open, unplanned issue labelled ready-for-agent that has acceptance criteria and nothing
    /// in its way.
    fn marked_ready(&self, c: &Card) -> bool {
        matches!(c.kind, CardKind::Idea | CardKind::Ticket)
            && !self.state.plans.contains_key(&c.id)
            && !has_open_blocker(&self.state, c.id)
            && self.label_conflict(c.id).is_none()
            && self.state.github.issue_labels.get(&c.id).is_some_and(|l| l.iter().any(|l| l.eq_ignore_ascii_case(READY_LABEL)))
            && self.state.github.issues.get(&c.id).is_some_and(|m| !crate::engine::parse_criteria(&m.body).is_empty())
    }

    fn take_as_written(&mut self, pass: &mut AutopilotPass, card: CardId) -> Result<(), EngineError> {
        let mut next = self.state.clone();
        let events = self.approve_as_written(&mut next, card, vec![], Mover::Agent)?;
        pass.events.extend(events);
        self.note_in(
            &mut next,
            pass,
            card,
            "taken",
            "Autopilot queued this for the builder: the issue is labelled ready-for-agent and has acceptance criteria.".into(),
        );
        self.commit(next)?;
        Ok(())
    }

    /// Whether `next` is an approval phase whose delivery is a pull request.
    fn review_ends_in_pull_request(&self, c: &Card, next: &crate::placement::Dest) -> bool {
        let Some(flow) = self.state.flow_of(c) else { return false };
        let Some(at) = flow.phases.iter().position(|p| p.name == next.phase.as_str()) else { return false };
        flow.phases[at].step == StepType::Approval && flow.phases.get(at + 1).is_some_and(|p| p.pull_request)
    }

    /// Send a card whose Proving passed to review. Nothing is approved on the founder's behalf:
    /// unproved criteria stay unproved and the pull request lists them as such.
    fn send_passed_to_review(&mut self, pass: &mut AutopilotPass, card: CardId) -> Result<(), EngineError> {
        let mut next = self.state.clone();
        let Some(found) = next.cards.iter().find(|c| c.id == card).cloned() else { return Ok(()) };
        let to = next.next_dest(&found);
        let from = found.phase.clone();
        next.put_card(card, &to);
        if let Some(record) = next.proving.get_mut(&card) {
            record.retries_used = 0;
            record.stopped = None;
        }
        let open = crate::proving::unproved_criteria(&next, card);
        let unproved = if open.is_empty() {
            String::new()
        } else {
            format!(
                " Criteria {} are not proved; check them before you merge.",
                open.iter().map(u32::to_string).collect::<Vec<_>>().join(", ")
            )
        };
        self.record(
            &mut next,
            card,
            TimelineKind::Moved { from: from.clone(), to: to.phase.clone(), by: Mover::Agent },
            format!("Moved from {from} to {}", to.phase),
        );
        self.note_in(
            &mut next,
            pass,
            card,
            "sent_to_review",
            format!("Autopilot sent this to review because Proving passed and the project file says to open the pull request.{unproved}"),
        );
        pass.events.push(Event::CardMoved { card, from, to: to.phase, by: Mover::Agent });
        self.commit(next)?;
        Ok(())
    }

    /// Whether the project's Checks differ from the ones the card's last Proving ran.
    fn checks_changed(&self, c: &Card, config: &crate::config::ProjectConfig) -> bool {
        let Some(phase) = self.state.flow_of(c).and_then(|f| f.phase(c.phase.as_str())) else { return false };
        let Some(last) = self.state.proving.get(&c.id).and_then(|p| p.runs.last()) else { return false };
        let database = self.state.runs.get(&c.id).and_then(|r| r.database.clone()).unwrap_or_default();
        let now: Vec<String> = config
            .checks
            .iter()
            .filter(|_| phase.project_checks)
            .map(|k| k.command.as_str())
            .chain(phase.commands.iter().map(String::as_str))
            .map(|command| crate::runs::expand(command, c.id, &database))
            .collect();
        !last.checks.is_empty() && !now.iter().eq(last.checks.iter().map(|k| &k.command))
    }

    /// Whether autopilot may still do `step` for an idle card in this pass.
    fn todo(&self, pass: &AutopilotPass, c: &Card, step: &'static str) -> bool {
        c.status == Status::Idle && !pass.done.contains(&(c.id, step)) && !self.tries_spent(c.id, step)
    }

    fn tries_spent(&self, card: CardId, step: &str) -> bool {
        self.state.autopilot.tries.get(&step_key(card, step)).is_some_and(|n| *n >= MAX_TRIES)
    }

    /// Why a card in Review cannot get its pull request yet, or `None` when it can.
    fn pr_blocker(&self, card: CardId) -> Option<String> {
        let tickets = Self::group_of(&self.state, card);
        if let Err(e) = Self::require_in_review(&self.state, &tickets) {
            let waiting: Vec<String> = tickets
                .iter()
                .filter(|t| self.state.cards.iter().any(|c| c.id == **t && self.state.stage_of(c) != Stage::Review))
                .map(|t| format!("#{t}"))
                .collect();
            return Some(if waiting.is_empty() { e.to_string() } else {
                format!("waiting for {} to reach Review: it ships in the same pull request", waiting.join(", "))
            });
        }
        if tickets.iter().any(|t| crate::pr::pull_request_of(&self.state, *t).is_some()) {
            return Some("a ticket in its group already ships in a pull request".into());
        }
        let ready = self.state.runs.get(&card).is_some_and(|r| r.worktree.is_some() && r.branch.is_some());
        (!ready).then(|| "it has no worktree and branch to push".to_string())
    }

    // --- steps --------------------------------------------------------------------------

    /// Save a timeline entry for autopilot and remember the action.
    fn note(&mut self, pass: &mut AutopilotPass, card: CardId, action: &str, text: String) -> Result<(), EngineError> {
        let mut next = self.state.clone();
        self.note_in(&mut next, pass, card, action, text);
        self.commit(next)?;
        Ok(())
    }

    fn note_in(&self, next: &mut BoardState, pass: &mut AutopilotPass, card: CardId, action: &str, text: String) {
        let at = self.ports.clock.now_unix();
        self.record(next, card, TimelineKind::Autopilot, text.clone());
        pass.did.push(AutopilotAction { at, card, action: action.into(), text: text.clone() });
        pass.events.push(Event::AutopilotActed { card, action: action.into(), text });
    }

    fn clear_tries(&mut self, card: CardId, step: &str) {
        self.state.autopilot.tries.remove(&step_key(card, step));
    }

    /// A step failed. Count it; at the limit give up, say so on the card and ask the founder.
    fn step_failed(
        &mut self,
        pass: &mut AutopilotPass,
        card: CardId,
        step: &'static str,
        error: String,
    ) -> Result<Pick, EngineError> {
        let mut next = self.state.clone();
        let tries = {
            let n = next.autopilot.tries.entry(step_key(card, step)).or_default();
            *n += 1;
            *n
        };
        if tries >= MAX_TRIES {
            if let Some(c) = next.cards.iter_mut().find(|c| c.id == card) {
                c.status = Status::NeedsYou;
            }
            self.note_in(
                &mut next,
                pass,
                card,
                "gave_up",
                format!(
                    "Autopilot gave up on {step} after {MAX_TRIES} tries and left this card for you. Last problem: {error}"
                ),
            );
        }
        self.commit(next)?;
        pass.events.extend(self.notices());
        Ok(Pick::Again)
    }

    fn update_pr(&mut self, pass: &mut AutopilotPass, card: CardId) -> Result<Pick, EngineError> {
        let mut next = self.state.clone();
        match self.update_pull_request(&mut next, card, &pass.repo.clone()) {
            Ok(events) => {
                pass.events.extend(events);
                self.note_in(
                    &mut next,
                    pass,
                    card,
                    "updated_pr",
                    "Autopilot updated the pull request because you sent the rework to review. Merging stays yours.".into(),
                );
                self.commit(next)?;
                Ok(Pick::Again)
            }
            Err(e) => self.step_failed(pass, card, "update_pr", format!("the pull request could not be updated: {e}")),
        }
    }

    fn open_pr(&mut self, pass: &mut AutopilotPass, card: CardId) -> Result<Pick, EngineError> {
        let mut next = self.state.clone();
        match self.open_pull_request(&mut next, card, &pass.repo.clone()) {
            Ok(events) => {
                let review = events.iter().find_map(|e| match e {
                    Event::PullRequestOpened { review, tickets, .. } => Some((*review, tickets.clone())),
                    _ => None,
                });
                if let Some((review, tickets)) = review {
                    let text = format!(
                        "Autopilot opened the draft pull request #{review} for the card in review. The board opens it (never the agent) as a draft; merging stays yours."
                    );
                    for t in &tickets {
                        self.note_in(&mut next, pass, *t, "opened_pull_request", text.clone());
                    }
                }
                self.commit(next)?;
                self.clear_tries(card, "open_pr");
                pass.events.extend(events);
                pass.events.extend(self.notices());
                Ok(Pick::Again)
            }
            Err(e) => self.step_failed(pass, card, "open_pr", format!("the pull request could not be opened: {e}")),
        }
    }

    fn mark_ready(&mut self, pass: &mut AutopilotPass, card: CardId) -> Result<(), EngineError> {
        let mut next = self.state.clone();
        if let Some(c) = next.cards.iter_mut().find(|c| c.id == card) {
            c.status = Status::NeedsYou;
        }
        let open = crate::proving::unproved_criteria(&next, card);
        let text = if open.is_empty() {
            "Autopilot stopped here: Proving passed and every criterion is proved. Sending it to review is your call.".to_string()
        } else {
            format!(
                "Autopilot stopped here: Proving passed, but criteria {} are not proved. Sending it to review (with your approval of the unproved criteria) is your call.",
                open.iter().map(u32::to_string).collect::<Vec<_>>().join(", ")
            )
        };
        self.note_in(&mut next, pass, card, "ready_for_review", text);
        self.commit(next)?;
        pass.events.extend(self.notices());
        Ok(())
    }

    fn move_card(
        &mut self,
        pass: &mut AutopilotPass,
        card: CardId,
        to: Phase,
        action: &str,
        what: &str,
    ) -> Result<(), EngineError> {
        let mut next = self.state.clone();
        // Through the ordinary move rules, as an agent: a gate or a skip would be refused.
        let events = self.apply(&mut next, Command::MoveCard { card, to, by: Mover::Agent })?;
        let moved = events.iter().any(|e| matches!(e, Event::CardMoved { .. }));
        pass.events.extend(events);
        if moved {
            self.note_in(&mut next, pass, card, action, format!("Autopilot {what}."));
        }
        self.commit(next)?;
        Ok(())
    }

    fn move_to_proving(&mut self, pass: &mut AutopilotPass, card: CardId, to: Phase) -> Result<(), EngineError> {
        let what = format!("moved this to {to} because the build finished cleanly");
        self.move_card(pass, card, to, "moved_to_proving", &what)
    }

    /// Stop on a card that needs a person to move it on, and say why.
    fn stop_for_founder(&mut self, pass: &mut AutopilotPass, card: CardId, action: &str, text: String) -> Result<(), EngineError> {
        let mut next = self.state.clone();
        if let Some(c) = next.cards.iter_mut().find(|c| c.id == card) {
            c.status = Status::NeedsYou;
        }
        self.note_in(&mut next, pass, card, action, text);
        self.commit(next)?;
        pass.events.extend(self.notices());
        Ok(())
    }

    fn start_proving(&mut self, pass: &mut AutopilotPass, card: CardId) -> Result<Pick, EngineError> {
        match self.prepare_proving(card, &pass.repo.clone()) {
            Ok(prepared) => {
                self.clear_tries(card, "prove");
                self.note(pass, card, "proving", "Autopilot started Proving: the Checks and Proof run on the finished build.".into())?;
                Ok(Pick::Work(AutopilotWork { card, kind: WorkKind::Prove(prepared) }))
            }
            Err(e) => self.step_failed(pass, card, "prove", format!("Proving could not start: {e}")),
        }
    }

    fn start_build(&mut self, pass: &mut AutopilotPass, card: CardId, resume: bool) -> Result<Pick, EngineError> {
        let step = if resume { "rebuild" } else { "build" };
        let moved_back = self.state.runs.get(&card).is_some_and(|r| r.rework);
        match self.prepare_run(card, &pass.repo.clone(), None, resume) {
            Ok(prepared) => {
                self.clear_tries(card, step);
                let (action, text) = if resume && moved_back {
                    ("rebuilding", "Autopilot resumed the agent: you moved this card back, so it works on it again with your comments.")
                } else if resume {
                    ("rebuilding", "Autopilot resumed the agent: Proving failed and sent this back, so it gets the failure text (retries are limited by the project file).")
                } else {
                    ("building", "Autopilot started the build: this card is approved and next in Ready, and there is a free slot.")
                };
                self.note(pass, card, action, text.into())?;
                Ok(Pick::Work(AutopilotWork { card, kind: WorkKind::Run(prepared) }))
            }
            Err(e) => self.step_failed(pass, card, step, format!("the run could not start: {e}")),
        }
    }

    fn start_plan(&mut self, pass: &mut AutopilotPass, card: CardId) -> Result<Pick, EngineError> {
        match self.prepare_plan(card, &pass.repo.clone()) {
            Ok(prepared) => {
                self.clear_tries(card, "plan");
                self.note(pass, card, "planned", "Autopilot started drafting a plan: this Ticket has none. The plan still needs your approval.".into())?;
                Ok(Pick::Work(AutopilotWork { card, kind: WorkKind::Plan(prepared) }))
            }
            Err(e) => self.step_failed(pass, card, "plan", format!("planning could not start: {e}")),
        }
    }

    // --- what was left alone ------------------------------------------------------------

    fn held_cards(&self, concurrency: u32) -> Vec<AutopilotHeld> {
        let state = &self.state;
        let mut out = vec![];
        for c in state.cards.iter().filter(|c| c.kind != CardKind::Spec && !c.phase.is_done()) {
            if matches!(c.status, Status::Running | Status::NeedsYou | Status::Failed) {
                continue;
            }
            if let Some(reason) = self.hold_reason(c, concurrency) {
                out.push(AutopilotHeld { card: c.id, title: c.title.clone(), reason });
            }
        }
        out
    }

    fn hold_reason(&self, c: &Card, concurrency: u32) -> Option<String> {
        let state = &self.state;
        let slot_words = format!("waiting for a free slot (the project file allows {concurrency} at a time)");
        if c.status == Status::Blocked {
            let open: Vec<String> = state
                .github
                .issues
                .get(&c.id)
                .map(|m| m.blocked_by.iter().map(|b| format!("#{b}")).collect())
                .unwrap_or_default();
            return Some(format!("blocked until {} closes", if open.is_empty() { "its dependency".into() } else { open.join(", ") }));
        }
        if issue_closed(state, c.id) {
            return Some("its issue is closed on GitHub: reopen it to have it worked on".into());
        }
        let tries = |step: &str| state.autopilot.tries.get(&step_key(c.id, step)).copied().unwrap_or(0);
        match state.stage_of(c) {
            Stage::Inbox if c.kind == CardKind::Idea => {
                Some("an Idea: promote it to a Ticket with acceptance criteria when you want it worked on".into())
            }
            Stage::Inbox if c.kind == CardKind::Ticket && state.flow_of(c).is_some_and(|f| f.plan_phase().is_none()) => {
                Some("this workflow has no planning phase: move it into the first phase when you want it worked on".into())
            }
            Stage::Inbox | Stage::Plan => {
                if tries("plan") > 0 {
                    Some(format!("planning failed to start ({} of {MAX_TRIES} tries)", tries("plan")))
                } else if state.plans.get(&c.id).is_some_and(|p| p.state == PlanState::Proposed) {
                    Some("its plan waits for your approval".into())
                } else if c.kind == CardKind::Ticket {
                    Some("waiting for a free planning slot".into())
                } else {
                    Some("needs acceptance criteria before it can be planned".into())
                }
            }
            Stage::Queued => Some(if tries("build") > 0 {
                format!("the run failed to start ({} of {MAX_TRIES} tries)", tries("build"))
            } else {
                slot_words
            }),
            Stage::Build => {
                let run = state.runs.get(&c.id);
                let sent_back = state.proving.get(&c.id).is_some_and(|p| p.feedback.is_some());
                match run.map(|r| r.state) {
                    Some(_) if run.is_some_and(|r| r.rework && r.session_id.is_none()) => {
                        Some("you moved this back, but the run has no stored session to resume: start a new run from the card".into())
                    }
                    Some(_) if run.is_some_and(|r| r.rework) => Some(format!("you moved this back; {slot_words} to resume it")),
                    Some(_) if sent_back && run.is_some_and(|r| r.session_id.is_none()) => {
                        Some("sent back from Proving, but the run has no stored session to resume: start a new run from the card".into())
                    }
                    Some(_) if sent_back => Some(format!("sent back from Proving; {slot_words} to resume it")),
                    Some(RunState::Stopped) => Some("you stopped this run: resume it when you want it to carry on".into()),
                    Some(RunState::Completed) => Some(if tries("move_to_proving") > 0 || tries("prove") > 0 {
                        "Proving failed to start; see the card".to_string()
                    } else {
                        format!("the build is done; {slot_words} to prove it")
                    }),
                    None => Some("in Building with no run: start it from the card".into()),
                    Some(_) => Some("waiting on you: see the card".into()),
                }
            }
            Stage::Prove => Some(match proving_need(state, c) {
                ProvingNeed::Run => {
                    if state.runs.get(&c.id).and_then(|r| r.worktree.as_ref()).is_none() {
                        "it has no worktree to prove in: build it first".to_string()
                    } else {
                        format!("proving not started yet; {slot_words}")
                    }
                }
                ProvingNeed::Passed => "Proving passed; sending it to review is yours".into(),
                ProvingNeed::Failed => "the last Proving run failed: move it back to Building or run proving again".into(),
            }),
            Stage::Review => Some(match crate::pr::pull_request_of(state, c.id) {
                Some(pr) => format!("pull request #{} is open: merging or sending it back is yours", pr.number),
                None => self.pr_blocker(c.id).unwrap_or_else(|| {
                    format!("the pull request could not be opened ({} of {MAX_TRIES} tries)", tries("open_pr"))
                }),
            }),
            Stage::Task => Some("a person's task: marking it done is yours".into()),
            Stage::Wait => Some("waiting for something from outside: a person marks it done, or its file appears".into()),
            Stage::Done | Stage::Lost => None,
        }
    }
}
