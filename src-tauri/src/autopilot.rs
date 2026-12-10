//! The shell's side of autopilot: one pass at a time, each piece of work executed without the
//! engine, and the switch.

use std::sync::atomic::{AtomicBool, Ordering};

use factory_board_engine::{AutopilotStatus, Command};
use tauri::{AppHandle, Emitter, Manager, State};

use crate::host::{publish, publish_all, AppEngine};

/// Set while a pass is looking for work, so two passes never overlap.
static BUSY: AtomicBool = AtomicBool::new(false);
/// Set when a pass was asked for, so a request made during one is not lost.
static AGAIN: AtomicBool = AtomicBool::new(false);

/// Ask for a pass. If one is already looking, it goes round once more instead.
pub fn run_pass(app: &AppHandle) {
    AGAIN.store(true, Ordering::SeqCst);
    while AGAIN.load(Ordering::SeqCst) && !BUSY.swap(true, Ordering::SeqCst) {
        while AGAIN.swap(false, Ordering::SeqCst) {
            pass(app);
        }
        BUSY.store(false, Ordering::SeqCst);
    }
}

/// One autopilot pass, off the UI thread and without holding the engine during a run: each
/// piece of work is prepared under the lock, executed without it, and recorded under it again.
/// Does nothing when autopilot is off. When a piece of work ends, another pass follows, so a
/// build flows on to Proving without waiting for the clock.
fn pass(app: &AppHandle) {
    let state = app.state::<AppEngine>();
    let Some(repo) = state.lock().autopilot_target() else { return };
    let Ok(mut pass) = state.lock().autopilot_begin(&repo) else { return };
    loop {
        let (next, events) = {
            let mut engine = state.lock();
            let next = engine.autopilot_next(&mut pass);
            (next, pass.take_events())
        };
        publish_all(app, &events);
        let Ok(Some(work)) = next else { break };
        let app = app.clone();
        std::thread::spawn(move || {
            let report = work.execute(&mut |e| publish(&app, &e));
            let finished = app.state::<AppEngine>().lock().autopilot_finish_work(&work, report);
            if let Ok(events) = finished {
                publish_all(&app, &events);
            }
            // The card moved on: look for what comes next.
            run_pass(&app);
        });
    }
    let ended = state.lock().autopilot_end(pass);
    if let Ok(events) = ended {
        publish_all(app, &events);
    }
    let status = state.lock().autopilot_status();
    let _ = app.emit("autopilot-status", &status);
}

/// Turn autopilot on or off for the project (`repo` is the local checkout). Returns its status.
#[tauri::command(async)]
pub fn set_autopilot(app: AppHandle, engine: State<AppEngine>, repo: String, enabled: bool) -> Result<AutopilotStatus, String> {
    let status = {
        let mut engine = engine.lock();
        engine.dispatch(Command::SetAutopilot { repo, enabled }).map_err(|e| e.to_string())?;
        engine.autopilot_status()
    };
    let _ = app.emit("autopilot-status", &status);
    if enabled {
        // Do a pass now instead of waiting for the next 30 seconds.
        let app = app.clone();
        std::thread::spawn(move || run_pass(&app));
    }
    Ok(status)
}

/// Autopilot's state: on or off, the last pass, what waits on the founder, what it held and why.
#[tauri::command(async)]
pub fn autopilot_status(engine: State<AppEngine>) -> AutopilotStatus {
    engine.lock().autopilot_status()
}
