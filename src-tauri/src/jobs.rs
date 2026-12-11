//! Long work in the background. Every job has the engine's three steps: prepare (under the
//! lock, by the caller), execute (without it), record (under it again).

use factory_board_engine::{Engine, EngineError, Event, PreparedProving, PreparedRun};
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
            prove_and_rebuild(&app, card, &repo, None);
        }
        // A Worker may have asked the Orchestrator something.
        crate::orchestrator::wake_if_wanted(&app);
    });
}

/// Proving in the background; a failure that sends the card back resumes the build.
pub fn spawn_proving(app: AppHandle, prepared: PreparedProving, card: u64, repo: String) {
    std::thread::spawn(move || prove_and_rebuild(&app, card, &repo, Some(prepared)));
}

/// Prove, rebuild on failure, prove again, until the card passes or the engine stops it (the
/// retry limit, a Check that fails on the base, or anything that needs the founder).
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
