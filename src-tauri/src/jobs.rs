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
        if run(&app, &prepared, PreparedRun::execute, Engine::finish_run).is_none() {
            return;
        }
        // A refusal (no project file, say) leaves the card in Proving, where "Run proving"
        // says why.
        let next = app.state::<AppEngine>().lock().prepare_follow_up(card, &repo);
        if let Ok(Some(proving)) = next {
            run(&app, &proving, PreparedProving::execute, Engine::finish_proving);
        }
    });
}
