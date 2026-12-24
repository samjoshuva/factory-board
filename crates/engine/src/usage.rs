//! Claude's usage limit: pause everything, lose nothing, carry on by itself.
//!
//! Whichever agent run meets the limit first pauses the whole board, because every run spends from
//! the same account. The work it cut short is held in [`UsageState::held`] and is not a failure: no
//! retry is spent and nobody is asked for anything. Work asked for during the pause is held the
//! same way. Once the limit has reset the shell takes it up with [`Engine::resume_held_work`].

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use crate::placement::Stage;
use crate::ports::UsageLimit;
use crate::{
    BoardState, CardId, CardKind, Engine, EngineError, Event, Phase, PreparedPlan, PreparedProving, PreparedRetro, PreparedRun,
    RunState, Status, TimelineKind,
};

/// Waited past the reset Claude names, so the first run back is not a second too early.
const MARGIN: u64 = 30;
/// How long to wait when no reset time is known, longer each time in a row. The last one repeats:
/// a run that meets the limit costs nothing.
const UNKNOWN_WAIT: [u64; 3] = [15 * 60, 30 * 60, 60 * 60];
/// A reset further away than the weekly limit allows is not believed.
const LONGEST: u64 = 8 * 86_400;

/// What a person reads on a card the limit stopped.
pub(crate) const HELD_TEXT: &str = "Paused: Claude's usage limit was reached. It carries on by itself when the limit resets.";
const REFUSED: &str = "Claude's usage limit is reached, so no agent can start until it resets.";
const CONTINUE: &str = "Claude's usage limit stopped you before you finished. Your work so far is still here: look at what is done, \
then carry on from there. This is what you were asked to do:\n\n";

/// The board's pause at the usage limit and the work it holds.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct UsageState {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pause: Option<UsagePause>,
    /// Cards the limit stopped, or that were to start during the pause, and what each goes on with.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub held: BTreeMap<CardId, HeldWork>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct UsagePause {
    pub since: u64,
    /// When agents may start again.
    pub until: u64,
    /// Claude said when the limit resets. When false, `until` is only when the board tries again.
    pub exact: bool,
    /// Pauses in a row with no known reset.
    #[serde(default)]
    pub tries: u32,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct HeldWork {
    pub at: u64,
    pub repo: String,
    /// Where the card was. Moving it is a person's decision, and drops the held work.
    pub phase: Phase,
    pub kind: HeldKind,
    /// The Project's items this Card waits for, when the wait is for the Project and not for the
    /// usage limit. It goes on once they are ready.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub waits: Vec<String>,
    /// Waiting for its turn after a person's go-ahead, not stopped by the limit.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub queued: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum HeldKind {
    Build { prompt: Option<String>, resume: bool, brief: Option<String>, by_orchestrator: bool },
    Plan,
    Proving,
    DoneCheck,
    Retro,
}

/// What a client shows of the pause.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct UsageView {
    /// `None` when agents may start.
    pub pause: Option<UsagePause>,
    /// Cards that go on by themselves, now or after the pause.
    pub held: Vec<CardId>,
}

/// Held work that has been prepared again. The shell executes it like any other job of its kind.
pub struct ResumedWork {
    pub card: CardId,
    pub repo: String,
    pub job: ResumedJob,
}

pub enum ResumedJob {
    Build(PreparedRun),
    Plan(PreparedPlan),
    Proving(PreparedProving),
    Retro(PreparedRetro),
    /// Prepare it with [`Engine::prepare_step_check`], which every check loop starts with.
    DoneCheck,
}

/// Claude's own words for the limit, as it ends a run: "You've hit your 5-hour limit · resets
/// 6:40pm". Not a spend cap, a login problem or a server that is overloaded.
pub fn says_usage_limit(text: &str) -> bool {
    let t = text.to_lowercase().replace('\u{2019}', "'");
    t.contains("usage limit reached") || ["you've hit your ", "you have hit your "].iter().any(|start| t.split(start).skip(1).any(|rest| rest.split([',', '.', '\u{b7}', '\n']).next().is_some_and(|r| r.contains("limit"))))
}

impl BoardState {
    /// The pause that stops agents starting at `now`.
    pub(crate) fn usage_paused(&self, now: u64) -> Option<UsagePause> {
        self.usage.pause.filter(|p| now < p.until + if p.exact { MARGIN } else { 0 })
    }

    /// Held work stands only while its card is where the limit left it: a person who moved it, put
    /// it in Later or started it by hand has decided otherwise.
    pub(crate) fn drop_stale_holds(&mut self) {
        let cards = &self.cards;
        self.usage.held.retain(|id, h| cards.iter().any(|c| c.id == *id && c.status == Status::Idle && c.phase == h.phase));
    }
}

impl Engine {
    pub(crate) fn usage_paused(&self) -> bool {
        self.state.usage_paused(self.ports.clock.now_unix()).is_some()
    }

    pub(crate) fn usage_view(&self) -> UsageView {
        let pause = self.state.usage_paused(self.ports.clock.now_unix());
        let held = self.state.usage.held.iter().filter(|(_, h)| pause.is_some() || !h.queued).map(|(id, _)| *id).collect();
        UsageView { pause, held }
    }

    /// A run met the limit: stop agents starting until it resets. The event is given once a pause,
    /// however many running agents meet the same limit.
    pub(crate) fn pause_for_usage(&self, next: &mut BoardState, limit: UsageLimit) -> Option<Event> {
        let now = self.ports.clock.now_unix();
        let current = next.usage_paused(now);
        let known = limit.resets_at.filter(|at| *at > now && *at <= now + LONGEST);
        let (until, exact, tries) = match (known, current) {
            (Some(at), Some(p)) if p.exact => (at.max(p.until), true, 0),
            (Some(at), _) => (at, true, 0),
            (None, Some(p)) => (p.until, p.exact, p.tries),
            (None, None) => {
                // A pause long over says nothing about this one.
                let recent = next.usage.pause.filter(|p| !p.exact && now < p.until + UNKNOWN_WAIT[2]);
                let tries = recent.map(|p| p.tries + 1).unwrap_or(0);
                (now + UNKNOWN_WAIT[(tries as usize).min(UNKNOWN_WAIT.len() - 1)], false, tries)
            }
        };
        next.usage.pause = Some(UsagePause { since: current.map_or(now, |p| p.since), until, exact, tries });
        current.is_none().then_some(Event::UsagePaused { until, exact })
    }

    /// Keep a card's work for after the pause. The card rests: nothing about it has failed.
    pub(crate) fn hold_work(&self, next: &mut BoardState, card: CardId, repo: &str, kind: HeldKind) {
        let Some(c) = next.cards.iter_mut().find(|c| c.id == card) else { return };
        c.status = Status::Idle;
        let held = HeldWork { at: self.ports.clock.now_unix(), repo: repo.to_string(), phase: c.phase.clone(), kind, waits: vec![], queued: false };
        next.usage.held.insert(card, held);
    }

    /// The folder of the open Project, for a client that starts a turn.
    pub fn open_folder(&self) -> Option<String> {
        self.home_folder(&self.state)
    }

    /// The folder of the open Project.
    pub(crate) fn home_folder(&self, state: &BoardState) -> Option<String> {
        state.project.as_ref().map(|p| p.folder.clone()).or_else(|| state.orchestrator.repo.clone()).or_else(|| self.project_folder.clone())
    }

    /// Work sent back goes on in the agent's session, without anyone pressing Start.
    pub(crate) fn go_on(&self, next: &mut BoardState, card: CardId) {
        if next.cards.iter().any(|c| c.id == card && next.stage_of(c) == Stage::Build) {
            let resume = next.runs.get(&card).is_some_and(|r| r.worktree.is_some() && r.session_id.is_some());
            self.queue_work(next, card, HeldKind::Build { prompt: None, resume, brief: None, by_orchestrator: false });
        }
    }

    /// A Ticket in its plan step gets its plan drafted, unless it may be built as written.
    pub(crate) fn draft_missing_plan(&self, next: &mut BoardState, card: CardId) {
        let lacks = next.cards.iter().any(|c| {
            c.id == card
                && c.kind == CardKind::Ticket
                && next.stage_of(c) == Stage::Plan
                && !next.plans.contains_key(&card)
                && !crate::plans::has_open_blocker(next, card)
                && !self.as_written_allowed(next, c)
        });
        if lacks {
            self.queue_work(next, card, HeldKind::Plan);
        }
    }

    /// Queue work that [`Engine::take_ready_jobs`] starts when its turn comes.
    fn queue_work(&self, next: &mut BoardState, card: CardId, kind: HeldKind) {
        let in_spec = next.spec_of(card).is_some_and(|(spec, _)| next.spec_runs.contains_key(&spec));
        if in_spec || !next.cards.iter().any(|c| c.id == card && c.status == Status::Idle) {
            return;
        }
        let Some(repo) = next.codebase_folder_of(card).map(String::from).or_else(|| self.home_folder(next)) else { return };
        self.hold_work(next, card, &repo, kind);
        if let Some(h) = next.usage.held.get_mut(&card) {
            h.queued = true;
        }
    }

    /// Refuse an agent run during the pause, and hold it so that it starts by itself afterwards.
    pub(crate) fn hold_if_paused(&mut self, card: CardId, repo: &str, kind: HeldKind) -> Result<(), EngineError> {
        if !self.usage_paused() {
            return Ok(());
        }
        let mut next = self.state.clone();
        // What it was already going to do wins over a plainer request for the same card.
        if !next.usage.held.contains_key(&card) {
            self.hold_work(&mut next, card, repo, kind);
            self.record(&mut next, card, TimelineKind::UsageLimit, "Claude's usage limit is reached, so this waits. It starts by itself when the limit resets.");
            self.commit(next)?;
        }
        Err(EngineError::Invalid(format!("{REFUSED} Card #{card} is kept and starts by itself then.")))
    }

    /// The refusal for agent work that has no card to hold.
    pub(crate) fn refuse_if_paused(&self, then: &str) -> Result<(), EngineError> {
        if self.usage_paused() { Err(EngineError::Invalid(format!("{REFUSED} {then}"))) } else { Ok(()) }
    }

    /// What a build cut short by the limit goes on with.
    pub(crate) fn interrupted_build(prompt: &str, session: bool, asked: &HeldKind) -> HeldKind {
        match asked {
            // The session may have ended before it read a word of this prompt, so it gets it again.
            HeldKind::Build { by_orchestrator, .. } if session => HeldKind::Build {
                prompt: Some(format!("{CONTINUE}{}", prompt.strip_prefix(CONTINUE).unwrap_or(prompt))),
                resume: true,
                brief: None,
                by_orchestrator: *by_orchestrator,
            },
            other => other.clone(),
        }
    }

    /// The founder says the limit no longer applies: they added usage or changed account.
    pub(crate) fn end_usage_pause(&self, next: &mut BoardState) -> Vec<Event> {
        if next.usage.pause.take().is_some() { vec![Event::UsageResumed] } else { vec![] }
    }

    /// Prepare the work the limit stopped, oldest first, as far as the project's concurrency limit
    /// allows; the rest follows on later calls. Nothing during the pause. Run on the shell's clock.
    pub(crate) fn resume_held_work(&mut self) -> (Vec<ResumedWork>, Vec<Event>) {
        let (mut resumed, mut events) = (vec![], vec![]);
        if self.usage_paused() {
            return (resumed, events);
        }
        // Kept while it has no known reset, so the next wait can be longer.
        if self.state.usage.pause.is_some_and(|p| p.exact) {
            let mut next = self.state.clone();
            events = self.end_usage_pause(&mut next);
            if self.commit(next).is_err() {
                return (resumed, vec![]);
            }
        }
        let mut held: Vec<(CardId, HeldWork)> = self.state.usage.held.clone().into_iter().collect();
        held.sort_by_key(|(id, h)| (h.queued, h.at, *id));
        for (card, work) in held {
            let Ok(config) = self.project_config(&work.repo) else { continue };
            let running = self.state.cards.iter().filter(|c| c.status == Status::Running).count();
            // Drafting a plan a person asked for does not wait for a build slot.
            if running >= config.limits.concurrency as usize && !(work.queued && work.kind == HeldKind::Plan) {
                continue;
            }
            // A Card that waits for the Project goes on only once the Project is ready.
            if self.still_waits_for_project(card, &work) {
                continue;
            }
            let repo = work.repo.clone();
            let job = match work.kind {
                HeldKind::Build { prompt, resume, brief, by_orchestrator } => {
                    self.prepare_run_as(card, &repo, prompt, resume, brief.as_deref(), by_orchestrator).map(ResumedJob::Build)
                }
                HeldKind::Plan => self.prepare_plan(card, &repo).map(ResumedJob::Plan),
                HeldKind::Proving => self.prepare_proving(card, &repo).map(ResumedJob::Proving),
                HeldKind::Retro => self.prepare_held_retro(card, &repo).map(ResumedJob::Retro),
                HeldKind::DoneCheck => self.release(card).map(|_| ResumedJob::DoneCheck),
            };
            match job {
                Ok(job) => resumed.push(ResumedWork { card, repo, job }),
                // It was kept back again for the Project, and goes on once that is ready.
                Err(_) if self.state.usage.held.get(&card).is_some_and(|h| !h.waits.is_empty()) => {}
                Err(e) => {
                    let mut next = self.state.clone();
                    if let Some(c) = next.cards.iter_mut().find(|c| c.id == card) {
                        c.status = Status::NeedsYou;
                    }
                    self.record(&mut next, card, TimelineKind::EnvironmentProblem, format!("This was to start by itself and could not: {e}"));
                    let _ = self.commit(next);
                    events.extend(self.notices());
                }
            }
        }
        (resumed, events)
    }

    fn release(&mut self, card: CardId) -> Result<(), EngineError> {
        let mut next = self.state.clone();
        next.usage.held.remove(&card);
        self.commit(next)
    }

    /// Cards and a turn that a version without this pause recorded as failed at the limit. Returns
    /// whether there were any.
    pub(crate) fn recover_limited(&self, next: &mut BoardState) -> bool {
        let repo = self.home_folder(next);
        let mut found = false;
        if next.orchestrator.failure.as_deref().is_some_and(says_usage_limit) {
            next.orchestrator.failure = None;
            next.orchestrator.failures = 0;
            self.wake_for(next, TURN_STOPPED.into(), false);
            found = true;
        }
        let Some(repo) = repo else { return found };
        let cards: Vec<_> = next.cards.iter().filter(|c| c.kind != CardKind::Spec).cloned().collect();
        for c in cards {
            let kind = match (c.status, next.stage_of(&c)) {
                (Status::NeedsYou, Stage::Prove) => next
                    .proving
                    .get_mut(&c.id)
                    .filter(|p| p.stopped.as_deref().is_some_and(says_usage_limit))
                    .map(|p| {
                        p.stopped = None;
                        HeldKind::Proving
                    }),
                (Status::Failed, Stage::Build) => next
                    .runs
                    .get_mut(&c.id)
                    .filter(|r| r.state == RunState::Failed && r.session_id.is_some() && r.reason.as_deref().is_some_and(says_usage_limit))
                    .map(|r| {
                        r.state = RunState::Stopped;
                        r.reason = Some(HELD_TEXT.into());
                        HeldKind::Build {
                            prompt: Some("Claude's usage limit stopped you before you finished. Look at what is done, then carry on from there.".into()),
                            resume: true,
                            brief: None,
                            by_orchestrator: r.brief.is_some(),
                        }
                    }),
                _ => None,
            };
            if let Some(kind) = kind {
                self.hold_work(next, c.id, &repo, kind);
                self.record(next, c.id, TimelineKind::UsageLimit, "Claude's usage limit stopped this, which is not a failure. It carries on by itself.");
                found = true;
            }
        }
        found
    }
}

/// What the Orchestrator is told when a turn of its own met the limit.
pub(crate) const TURN_STOPPED: &str = "Claude's usage limit stopped your last turn before it finished. Look at the board and carry on.";
