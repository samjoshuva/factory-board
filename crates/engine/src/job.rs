//! Jobs: the long work the board does without a person (see Job in GLOSSARY.md).
//!
//! A client holds the engine only to take a [`Job`] and to record how it ended. In between it
//! runs [`Job::execute`] with no engine held. [`Engine::finish_job`] records the report and says
//! which jobs follow: after a build the done check, then proving, and back to the build while
//! either sends it back. Nothing outside this module decides that order.
//!
//! The same lifecycle has two drivers: [`Engine::drive`] runs a job and everything that follows
//! it inside `dispatch` (the blocking Commands, and the tests), and the shell runs each job on
//! a thread of its own.

use crate::auto_merge::{AutoMergeReport, PreparedAutoMerge};
use crate::done_check::{DoneReport, PreparedDoneCheck};
use crate::merge::{MergeReport, PreparedMerge};
use crate::readiness::{PreparedReadiness, ReadinessReport};
use crate::setup::{PreparedSetup, SetupReport};
use crate::{
    CardId, Command, Engine, EngineError, Event, PlanReport, PreparedPlan, PreparedProving, PreparedRetro, PreparedRun, PreparedTurn,
    PreparedWork, ProvingReport, RetroReport, RunReport, Status, TimelineKind, TurnReport, WorkReport,
};

/// The most jobs one chain runs. Done check and proving have their own retry limits; this stops
/// anything that stays ready through a fault from spinning.
pub(crate) const CHAIN_CAP: u32 = 200;

pub(crate) enum Kind {
    Run(PreparedRun),
    DoneCheck(PreparedDoneCheck),
    Proving(PreparedProving),
    Plan(PreparedPlan),
    Retro(PreparedRetro),
    Setup(PreparedSetup),
    Readiness(PreparedReadiness),
    Work(PreparedWork),
    Turn(PreparedTurn),
    Merge(PreparedMerge),
    AutoMerge(PreparedAutoMerge),
}

/// One piece of long work, prepared and marked running, ready to execute without the engine.
pub struct Job {
    kind: Kind,
    /// The Project the job works in, for the jobs that follow it.
    repo: String,
    /// How many jobs the chain it belongs to has run before it.
    step: u32,
}

/// What [`Job::execute`] produced, for [`Engine::finish_job`].
pub enum JobReport {
    Run(RunReport),
    DoneCheck(DoneReport),
    Proving(ProvingReport),
    Plan(PlanReport),
    Retro(RetroReport),
    Setup(SetupReport),
    Readiness(ReadinessReport),
    Work(WorkReport),
    Turn(TurnReport),
    Merge(MergeReport),
    AutoMerge(AutoMergeReport),
}

/// What recording a job brought: its events, and the jobs that follow it, already marked
/// running. Nothing follows when the chain has ended; ask [`Engine::take_ready_jobs`] what the
/// board can do now.
pub struct Finished {
    pub events: Vec<Event>,
    pub next: Vec<Job>,
}

/// What [`Engine::take_ready_jobs`] found: the jobs, and the events of ending a usage pause.
pub struct Ready {
    pub jobs: Vec<Job>,
    pub events: Vec<Event>,
}

impl Job {
    pub(crate) fn new(kind: impl Into<Kind>, repo: &str) -> Self {
        Self { kind: kind.into(), repo: repo.to_string(), step: 0 }
    }

    /// The card this job works on, if it is a card's.
    pub fn card(&self) -> Option<CardId> {
        match &self.kind {
            Kind::Run(p) => Some(p.card),
            Kind::DoneCheck(p) => Some(p.card),
            Kind::Proving(p) => Some(p.card),
            Kind::Work(p) => Some(p.card()),
            Kind::Plan(p) => Some(p.card),
            Kind::Retro(p) => Some(p.card),
            Kind::Setup(_) | Kind::Readiness(_) | Kind::Turn(_) | Kind::Merge(_) | Kind::AutoMerge(_) => None,
        }
    }

    /// Run it. Touches no engine state; progress goes to `emit`. `call` answers the board tool
    /// calls an Orchestrator turn makes; no other job calls it. Never fails: problems are in the
    /// report.
    pub fn execute(&self, emit: &mut dyn FnMut(Event), call: &mut dyn FnMut(Command) -> Vec<Event>) -> JobReport {
        match &self.kind {
            Kind::Run(p) => JobReport::Run(p.execute(emit)),
            Kind::DoneCheck(p) => JobReport::DoneCheck(p.execute(emit)),
            Kind::Proving(p) => JobReport::Proving(p.execute(emit)),
            Kind::Plan(p) => JobReport::Plan(p.execute(emit)),
            Kind::Retro(p) => JobReport::Retro(p.execute(emit)),
            Kind::Setup(p) => JobReport::Setup(p.execute(emit)),
            Kind::Readiness(p) => JobReport::Readiness(p.execute(&p.stop)),
            Kind::Work(p) => JobReport::Work(p.execute(emit)),
            Kind::Turn(p) => JobReport::Turn(p.execute(emit, call)),
            Kind::Merge(p) => JobReport::Merge(p.execute()),
            Kind::AutoMerge(p) => JobReport::AutoMerge(p.execute()),
        }
    }
}

impl std::fmt::Debug for Job {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let kind = match self.kind {
            Kind::Run(_) => "run",
            Kind::DoneCheck(_) => "done check",
            Kind::Proving(_) => "proving",
            Kind::Plan(_) => "plan",
            Kind::Retro(_) => "retro",
            Kind::Setup(_) => "setup",
            Kind::Readiness(_) => "readiness",
            Kind::Work(_) => "work",
            Kind::Turn(_) => "turn",
            Kind::Merge(_) => "merge",
            Kind::AutoMerge(_) => "merge by rule",
        };
        write!(f, "Job({kind} for {:?})", self.card())
    }
}

macro_rules! kind_from {
    ($($t:ty => $k:ident),*) => {$(impl From<$t> for Kind { fn from(p: $t) -> Self { Kind::$k(p) } })*};
}
kind_from!(PreparedRun => Run, PreparedDoneCheck => DoneCheck, PreparedProving => Proving, PreparedPlan => Plan,
    PreparedRetro => Retro, PreparedSetup => Setup, PreparedReadiness => Readiness, PreparedWork => Work, PreparedTurn => Turn, PreparedMerge => Merge, PreparedAutoMerge => AutoMerge);

impl Engine {
    /// Record how a job ended and prepare the jobs that follow it.
    ///
    /// A job that cannot be recorded, or a follow-up that cannot start, stops its card at Needs
    /// you with the reason on the card: nothing is dropped silently.
    pub fn finish_job(&mut self, job: &Job, report: JobReport) -> Result<Finished, EngineError> {
        self.finish_job_as(job, report, true, true)
    }

    /// [`Engine::finish_job`]; without `chain`, no job follows a card's (the Commands that start
    /// one job and nothing more). The Orchestrator's turn is still followed by its work, prepared
    /// at once when `eager` (each on a thread of its own) and otherwise left to the caller to prepare
    /// one at a time, so that the usage limit one hits is seen by the next.
    pub(crate) fn finish_job_as(&mut self, job: &Job, report: JobReport, chain: bool, eager: bool) -> Result<Finished, EngineError> {
        let events = match self.record_job(job, report) {
            Ok(events) => events,
            Err(e) => {
                if let Some(card) = job.card() {
                    self.stall(card, &format!("what it did could not be recorded: {e}"));
                }
                return Err(e);
            }
        };
        let mut next = vec![];
        if job.step + 1 >= CHAIN_CAP {
            if let Some(card) = job.card() {
                self.stall(card, &format!("it went through {CHAIN_CAP} jobs in a row without settling"));
            }
        } else {
            for kind in self.follow(job, chain, eager) {
                next.push(Job { kind, repo: job.repo.clone(), step: job.step + 1 });
            }
        }
        Ok(Finished { events, next })
    }

    fn record_job(&mut self, job: &Job, report: JobReport) -> Result<Vec<Event>, EngineError> {
        match (&job.kind, report) {
            (Kind::Run(p), JobReport::Run(r)) => self.finish_run(p, r),
            (Kind::DoneCheck(p), JobReport::DoneCheck(r)) => self.finish_done_check(p, r),
            (Kind::Proving(p), JobReport::Proving(r)) => self.finish_proving(p, r),
            (Kind::Plan(p), JobReport::Plan(r)) => self.finish_plan(p, r),
            (Kind::Retro(p), JobReport::Retro(r)) => self.finish_retro(p, r),
            (Kind::Setup(p), JobReport::Setup(r)) => self.finish_setup(p, r),
            (Kind::Readiness(_), JobReport::Readiness(r)) => self.finish_readiness(r),
            (Kind::Work(p), JobReport::Work(r)) => self.finish_work(p, r),
            (Kind::Turn(_), JobReport::Turn(r)) => self.finish_turn(r),
            (Kind::Merge(p), JobReport::Merge(r)) => self.finish_merge(p, r),
            (Kind::AutoMerge(p), JobReport::AutoMerge(r)) => self.finish_auto_merge(p, r),
            _ => Err(EngineError::Invalid("that report is not for this job".into())),
        }
    }

    /// The jobs that follow a finished one. A card's chain is: the build, its done check where
    /// the Blueprint has no checks phase, its proving where it has, and back to the build while
    /// either sends it back. A Worker's result is the Orchestrator's to judge, so its chain
    /// stops after the done check. The Orchestrator's turn is followed by the work it asked for.
    fn follow(&mut self, job: &Job, chain: bool, eager: bool) -> Vec<Kind> {
        let repo = job.repo.as_str();
        let Some(card) = job.card() else {
            return if eager && matches!(job.kind, Kind::Turn(_)) { self.workers_asked() } else { vec![] };
        };
        if !chain {
            return vec![];
        }
        match &job.kind {
            Kind::Run(_) => self.after_build(card, repo, true),
            // A Worker the Orchestrator started is proved by it, unless the rules do that.
            Kind::Work(w) if w.is_run() => self.after_build(card, repo, self.routine_by_rules()),
            Kind::DoneCheck(_) => match self.prepare_rebuild(card, repo) {
                Ok(Some(rebuild)) => vec![Kind::Run(rebuild)],
                Ok(None) => self.after_check(card, repo, true),
                Err(e) => self.cannot_go_on(card, &e),
            },
            Kind::Proving(_) if !self.directed_by_orchestrator(card) => match self.prepare_rebuild(card, repo) {
                Ok(rebuild) => rebuild.map(Kind::Run).into_iter().collect(),
                Err(e) => self.cannot_go_on(card, &e),
            },
            _ => vec![],
        }
    }

    fn cannot_go_on(&mut self, card: CardId, why: &EngineError) -> Vec<Kind> {
        self.stall(card, &format!("it could not go on to its next step: {why}"));
        vec![]
    }

    /// After a build: its done check if one is due, else on to proving.
    fn after_build(&mut self, card: CardId, repo: &str, then_prove: bool) -> Vec<Kind> {
        match self.prepare_done_check(card, repo) {
            Ok(Some(check)) => vec![Kind::DoneCheck(check)],
            Ok(None) => self.after_check(card, repo, then_prove),
            Err(e) => self.cannot_go_on(card, &e),
        }
    }

    /// The work is checked or needs none: proving follows, unless the Orchestrator judges it.
    fn after_check(&mut self, card: CardId, repo: &str, then_prove: bool) -> Vec<Kind> {
        if !then_prove || self.directed_by_orchestrator(card) {
            return vec![];
        }
        match self.prepare_follow_up(card, repo) {
            Ok(proving) => proving.map(Kind::Proving).into_iter().collect(),
            Err(e) => self.cannot_go_on(card, &e),
        }
    }

    /// The work the Orchestrator's last turn asked for, each prepared now.
    fn workers_asked(&mut self) -> Vec<Kind> {
        let starts = self.take_workers();
        starts.iter().filter_map(|s| self.prepare_worker(s).ok().map(Kind::Work)).collect()
    }

    /// Run a job and everything that follows it, one after another, with the engine held. The
    /// blocking Commands are this; a client that must not hold the engine runs [`Job::execute`]
    /// itself and calls [`Engine::finish_job`].
    pub(crate) fn drive(&mut self, first: Job, chain: bool, emit: &mut dyn FnMut(&Event)) -> Result<Vec<Event>, EngineError> {
        enum Item {
            Job(Job),
            /// Work the Orchestrator asked for, prepared when its turn comes.
            Asked(crate::WorkerStart, String),
        }
        let mut events = vec![];
        let mut queue = std::collections::VecDeque::from([Item::Job(first)]);
        while let Some(item) = queue.pop_front() {
            let job = match item {
                Item::Job(job) => job,
                Item::Asked(start, repo) => match self.prepare_worker(&start) {
                    Ok(work) => Job::new(work, &repo),
                    Err(_) => continue,
                },
            };
            let mut calls = vec![];
            let report = {
                let mut during = vec![];
                let report = job.execute(
                    &mut |e| {
                        emit(&e);
                        during.push(e);
                    },
                    &mut |command| match self.dispatch(command) {
                        Ok(answered) => {
                            calls.extend(answered.clone());
                            answered
                        }
                        Err(_) => vec![],
                    },
                );
                events.extend(during);
                report
            };
            events.extend(calls);
            let finished = self.finish_job_as(&job, report, chain, false)?;
            for e in finished.events {
                emit(&e);
                events.push(e);
            }
            // What follows a job goes before what was already waiting: one card's chain at a time.
            let asked = if matches!(job.kind, Kind::Turn(_)) { self.take_workers() } else { vec![] };
            for start in asked.into_iter().rev() {
                queue.push_front(Item::Asked(start, job.repo.clone()));
            }
            for next in finished.next.into_iter().rev() {
                queue.push_front(Item::Job(next));
            }
        }
        Ok(events)
    }

    /// Start a card's agent run (or resume it). Marks the card running; its chain follows.
    pub fn start_build(&mut self, card: CardId, repo: &str, prompt: Option<String>, resume: bool) -> Result<Job, EngineError> {
        Ok(Job::new(self.prepare_run(card, repo, prompt, resume)?, repo))
    }

    /// Start the planning agent on a card in its plan step.
    pub fn start_plan(&mut self, card: CardId, repo: &str) -> Result<Job, EngineError> {
        Ok(Job::new(self.prepare_plan(card, repo)?, repo))
    }

    /// Start Checks and Proof for a card in Proving.
    pub fn start_proving(&mut self, card: CardId, repo: &str) -> Result<Job, EngineError> {
        Ok(Job::new(self.prepare_proving(card, repo)?, repo))
    }

    /// Start a Retro. `None` when `only_if_due` and none is.
    pub fn start_retro(&mut self, repo: &str, only_if_due: bool) -> Result<Option<Job>, EngineError> {
        Ok(self.prepare_retro(repo, only_if_due)?.map(|p| Job::new(p, repo)))
    }

    /// Start making a Retro's approved changes: the card that carries them, and its build.
    pub fn start_ship(&mut self, retro: CardId, repo: &str) -> Result<(CardId, Job), EngineError> {
        let (ticket, run) = self.prepare_ship(retro, repo)?;
        Ok((ticket, Job::new(run, repo)))
    }

    /// Start drafting how a Project works from what its person said.
    pub fn start_setup(&mut self, repo: &str, words: &str) -> Result<Job, EngineError> {
        Ok(Job::new(self.prepare_setup(repo, words)?, repo))
    }

    /// Start drafting a fix to the items that are not ready, as a Setup draft.
    pub fn start_fix(&mut self, repo: &str, items: &[String]) -> Result<Job, EngineError> {
        let words = self.fix_words(repo, items)?;
        self.start_setup(repo, &words)
    }

    /// Start one Orchestrator turn. Refused while it is off, working, or over its limit.
    pub fn start_turn(&mut self, repo: &str) -> Result<Job, EngineError> {
        Ok(Job::new(self.prepare_turn(repo)?, repo))
    }

    /// Start the work the Orchestrator asked for (see [`Engine::take_workers`]). Work that cannot
    /// start puts its card in front of the founder with the reason.
    pub fn job_for_worker(&mut self, start: &crate::WorkerStart) -> Result<Job, EngineError> {
        let repo = self.state.orchestrator.repo.clone().unwrap_or_default();
        Ok(Job::new(self.prepare_worker(start)?, &repo))
    }

    /// The Proving that follows a build that finished cleanly, moving the card to its checks.
    /// `None` unless the card is idle after a completed run and its next phase is one.
    pub fn start_follow_up(&mut self, card: CardId, repo: &str) -> Result<Option<Job>, EngineError> {
        Ok(self.prepare_follow_up(card, repo)?.map(|p| Job::new(p, repo)))
    }

    /// The agent going back to work with what a failed Proving or done check found. `None` when
    /// there is nothing to rebuild.
    pub fn start_rebuild(&mut self, card: CardId, repo: &str) -> Result<Option<Job>, EngineError> {
        Ok(self.prepare_rebuild(card, repo)?.map(|p| Job::new(p, repo)))
    }

    /// The check of finished work against its done-when. `None` when none is due.
    pub fn start_done_check(&mut self, card: CardId, repo: &str) -> Result<Option<Job>, EngineError> {
        Ok(self.prepare_done_check(card, repo)?.map(|p| Job::new(p, repo)))
    }

    /// Record a job and nothing more: no job follows it, and the work a turn asked for is left
    /// in [`Engine::take_workers`]. For a client that schedules the follow-ups itself.
    pub fn finish_job_alone(&mut self, job: &Job, report: JobReport) -> Result<Vec<Event>, EngineError> {
        Ok(self.finish_job_as(job, report, false, false)?.events)
    }

    /// What follows a founder's answer to a question on a card: the agent goes back to work if
    /// the done check was waiting on it, and the chain goes on from there.
    pub fn jobs_after_answer(&mut self, card: CardId) -> Vec<Job> {
        let Some(repo) = self.state.project.as_ref().map(|p| p.folder.clone()) else { return vec![] };
        let kinds = match self.prepare_rebuild(card, &repo) {
            Ok(Some(rebuild)) => vec![Kind::Run(rebuild)],
            Ok(None) => self.after_check(card, &repo, true),
            Err(e) => self.cannot_go_on(card, &e),
        };
        kinds.into_iter().map(|kind| Job { kind, repo: repo.clone(), step: 0 }).collect()
    }

    /// Everything the board can start now, each marked running: work the usage limit held once
    /// it has reset, what the running Specs are ready for, and an Orchestrator turn when
    /// something it should hear about has happened. Cheap to ask and safe to ask twice. A
    /// client asks wherever the board may have moved on: a job ended, an answer, a clock tick.
    pub fn take_ready_jobs(&mut self) -> Ready {
        let (resumed, events) = self.resume_held_work();
        let mut jobs = vec![];
        for work in resumed {
            let repo = work.repo.clone();
            let kinds = match work.job {
                crate::ResumedJob::Build(p) => vec![Kind::Run(p)],
                crate::ResumedJob::Plan(p) => vec![Kind::Plan(p)],
                crate::ResumedJob::Proving(p) => vec![Kind::Proving(p)],
                crate::ResumedJob::Retro(p) => vec![Kind::Retro(p)],
                crate::ResumedJob::DoneCheck => self.after_build(work.card, &repo, true),
            };
            jobs.extend(kinds.into_iter().map(|kind| Job { kind, repo: repo.clone(), step: 0 }));
        }
        // Cards waiting for the Project to be tried: try it, with no engine held.
        if let Some(repo) = self.wants_a_try() {
            jobs.extend(self.start_try(&repo));
        }
        if let Some(repo) = self.state.project.as_ref().map(|p| p.folder.clone()).or_else(|| self.project_folder.clone()) {
            for work in self.prepare_spec_work(&repo) {
                jobs.push(match work {
                    crate::SpecWork::Build(_, p) => Job::new(p, &repo),
                    crate::SpecWork::Prove(_, p) => Job::new(p, &repo),
                    crate::SpecWork::Plan(p) => Job::new(p, &repo),
                });
            }
        }
        // By the rules: what the Orchestrator's turn would only have started or proved.
        if let Some(repo) = self.state.orchestrator.repo.clone().filter(|_| self.routine_by_rules()) {
            for card in self.awaiting_proving(&self.state) {
                if let Ok(Some(proving)) = self.prepare_follow_up(card, &repo) {
                    jobs.push(Job::new(proving, &repo));
                }
            }
            for start in self.start_by_rules() {
                if let Ok(work) = self.prepare_worker(&start) {
                    jobs.push(Job::new(work, &repo));
                }
            }
        }
        jobs.extend(self.take_auto_merges());
        if self.orchestrator_wanted() {
            if let Some(repo) = self.state.orchestrator.repo.clone() {
                jobs.extend(self.start_turn(&repo).ok());
            }
        }
        Ready { jobs, events }
    }

    /// Put a card in front of the founder because the board could not go on with it. Not for a
    /// card that is running, or one waiting for Claude's usage limit to reset.
    pub(crate) fn stall(&mut self, card: CardId, why: &str) {
        if self.state.usage.held.contains_key(&card) {
            return;
        }
        let mut next = self.state.clone();
        if let Some(c) = next.cards.iter_mut().find(|c| c.id == card && c.status != Status::Running) {
            c.status = Status::NeedsYou;
            self.record(&mut next, card, TimelineKind::EnvironmentProblem, format!("The board could not go on with this: {why}"));
            let _ = self.commit(next);
        }
    }
}
