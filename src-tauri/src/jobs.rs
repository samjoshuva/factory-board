//! Long work in the background. Every job has the engine's three steps: prepare (under the
//! lock, by the caller), execute (without it), record (under it again).

use factory_board_engine::done_check::PreparedDoneCheck;
use factory_board_engine::{Engine, EngineError, Event, PreparedPlan, PreparedProving, PreparedRetro, PreparedRun, PreparedWork, ResumedJob, SpecWork};
use tauri::{AppHandle, Manager};

use crate::host::{publish, publish_all, AppEngine};

/// Execute prepared work off the engine and record what it produced. Returns the closing
/// events, already published, or nothing if recording failed.
fn run<J, R>(
    app: &AppHandle,
    job: &J,
    execute: fn(&J, &mut dyn FnMut(Event)) -> R,
    finish: fn(&mut Engine, &J, R) -> Result<Vec<Event>, EngineError>,
) -> Option<Vec<Event>> {
    let report = execute(job, &mut |e| publish(app, &e));
    let events = finish(&mut app.state::<AppEngine>().lock(), job, report).ok()?;
    publish_all(app, &events);
    Some(events)
}

/// [`run`] on its own thread.
pub fn spawn<J: Send + 'static, R: 'static>(
    app: AppHandle,
    job: J,
    execute: fn(&J, &mut dyn FnMut(Event)) -> R,
    finish: fn(&mut Engine, &J, R) -> Result<Vec<Event>, EngineError>,
) {
    std::thread::spawn(move || {
        run(&app, &job, execute, finish);
    });
}

/// An agent build in the background, followed by Proving if it ended cleanly.
pub fn spawn_build(app: AppHandle, prepared: PreparedRun, card: u64, repo: String) {
    std::thread::spawn(move || {
        if run(&app, &prepared, PreparedRun::execute, Engine::finish_run).is_some() {
            check_until_done(&app, card, &repo);
            after_build(&app, card, &repo);
        }
        // A Worker may have asked the Orchestrator something.
        crate::orchestrator::wake_if_wanted(&app);
    });
}

/// A Worker's result is the Orchestrator's to judge: it was woken by the run ending. Any other
/// finished build goes on to Proving.
fn after_build(app: &AppHandle, card: u64, repo: &str) {
    if directed(app, card) {
        crate::orchestrator::wake_if_wanted(app);
    } else {
        prove_and_rebuild(app, card, repo, None);
    }
}

/// The card's run is a Worker's and the Orchestrator is on (the engine decides).
fn directed(app: &AppHandle, card: u64) -> bool {
    app.state::<AppEngine>().lock().directed_by_orchestrator(card)
}

/// Work the Orchestrator asked for (a Worker's run or Proving), then wake it for the result.
pub fn spawn_work(app: AppHandle, prepared: PreparedWork) {
    std::thread::spawn(move || {
        let report = prepared.execute(&mut |e| publish(&app, &e));
        let finished = app.state::<AppEngine>().lock().finish_work(&prepared, report);
        if let Ok(events) = finished {
            publish_all(&app, &events);
        }
        // A Worker's finished work is checked like any other.
        let repo = app.state::<AppEngine>().lock().state().project.as_ref().map(|p| p.folder.clone());
        if let Some(repo) = repo {
            check_until_done(&app, prepared.card(), &repo);
        }
        crate::orchestrator::wake_if_wanted(&app);
    });
}

/// Start what the running Specs are ready for. Called wherever the board may have moved on;
/// the engine marks each job running as it prepares it, so calling twice starts nothing twice.
pub fn drive_specs(app: &AppHandle) {
    let (work, repo) = {
        let state = app.state::<AppEngine>();
        let mut engine = state.lock();
        let Some(repo) = engine.state().project.as_ref().map(|p| p.folder.clone()) else { return };
        (engine.prepare_spec_work(&repo), repo)
    };
    for job in work {
        match job {
            SpecWork::Build(card, build) => spawn_build(app.clone(), build, card, repo.clone()),
            SpecWork::Prove(card, proving) => spawn_proving(app.clone(), proving, card, repo.clone()),
            SpecWork::Plan(plan) => spawn_then_wake(app.clone(), plan, PreparedPlan::execute, Engine::finish_plan),
        }
    }
}

/// Take up the work Claude's usage limit stopped, once the limit has reset. Run on the shell's
/// clock: the engine says what is due, and each job then goes on as one a person started.
pub fn resume_held_work(app: &AppHandle) {
    let (resumed, events) = app.state::<AppEngine>().lock().resume_held_work();
    publish_all(app, &events);
    for work in resumed {
        let (app, card, repo) = (app.clone(), work.card, work.repo);
        match work.job {
            ResumedJob::Build(build) => spawn_build(app, build, card, repo),
            ResumedJob::Plan(plan) => spawn_then_wake(app, plan, PreparedPlan::execute, Engine::finish_plan),
            ResumedJob::Retro(retro) => spawn(app, retro, PreparedRetro::execute, Engine::finish_retro),
            // A Worker's result is the Orchestrator's to judge; a build a person started goes back
            // to the agent by itself when it fails.
            ResumedJob::Proving(proving) if directed(&app, card) => {
                spawn_then_wake(app, proving, PreparedProving::execute, Engine::finish_proving)
            }
            ResumedJob::Proving(proving) => spawn_proving(app, proving, card, repo),
            ResumedJob::DoneCheck => {
                std::thread::spawn(move || {
                    check_until_done(&app, card, &repo);
                    after_build(&app, card, &repo);
                });
            }
        }
    }
}

/// [`spawn`], and the Orchestrator hears of the result at once.
fn spawn_then_wake<J: Send + 'static, R: 'static>(
    app: AppHandle,
    job: J,
    execute: fn(&J, &mut dyn FnMut(Event)) -> R,
    finish: fn(&mut Engine, &J, R) -> Result<Vec<Event>, EngineError>,
) {
    std::thread::spawn(move || {
        run(&app, &job, execute, finish);
        crate::orchestrator::wake_if_wanted(&app);
    });
}

/// What an answered phase question held back: a build the founder started goes on to Proving. The
/// engine does nothing for any other card, and a Worker's is the Orchestrator's.
pub fn follow_up_after_answer(app: AppHandle, card: u64) {
    let repo = app.state::<AppEngine>().lock().state().project.as_ref().map(|p| p.folder.clone());
    let Some(repo) = repo else { return };
    std::thread::spawn(move || {
        // An answer to the done check sends the agent back to work.
        let rebuild = app.state::<AppEngine>().lock().prepare_rebuild(card, &repo);
        if let Ok(Some(build)) = rebuild {
            if run(&app, &build, PreparedRun::execute, Engine::finish_run).is_some() {
                check_until_done(&app, card, &repo);
            }
        }
        if !directed(&app, card) {
            prove_and_rebuild(&app, card, &repo, None);
        }
    });
}

/// Proving in the background; a failure that sends the card back resumes the build.
pub fn spawn_proving(app: AppHandle, prepared: PreparedProving, card: u64, repo: String) {
    std::thread::spawn(move || {
        prove_and_rebuild(&app, card, &repo, Some(prepared));
        drive_specs(&app);
    });
}

/// Prove, rebuild on failure, prove again, until the card passes or the engine stops it (the
/// retry limit, a Check that fails on the base, or anything that needs the founder).
/// Check finished work against its done-when and set the agent on what is missing, until it
/// passes, a person is needed or the engine stops it. Does nothing where no check is due.
fn check_until_done(app: &AppHandle, card: u64, repo: &str) {
    loop {
        let job = app.state::<AppEngine>().lock().prepare_done_check(card, repo);
        let Ok(Some(job)) = job else { return };
        if run(app, &job, PreparedDoneCheck::execute, Engine::finish_done_check).is_none() {
            return;
        }
        let rebuild = app.state::<AppEngine>().lock().prepare_rebuild(card, repo);
        let Ok(Some(build)) = rebuild else { return };
        if run(app, &build, PreparedRun::execute, Engine::finish_run).is_none() {
            return;
        }
    }
}

fn prove_and_rebuild(app: &AppHandle, card: u64, repo: &str, mut proving: Option<PreparedProving>) {
    loop {
        // A refusal (no project file, say) leaves the card where "Run proving" says why.
        let job = match proving.take() {
            Some(job) => job,
            None => match app.state::<AppEngine>().lock().prepare_follow_up(card, repo) {
                Ok(Some(job)) => job,
                _ => return,
            },
        };
        if run(app, &job, PreparedProving::execute, Engine::finish_proving).is_none() {
            return;
        }
        let rebuild = app.state::<AppEngine>().lock().prepare_rebuild(card, repo);
        let Ok(Some(build)) = rebuild else { return };
        if run(app, &build, PreparedRun::execute, Engine::finish_run).is_none() {
            return;
        }
    }
}
