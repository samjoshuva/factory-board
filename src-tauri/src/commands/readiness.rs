//! Trying the Project and what waits for it. The try runs as a job, so the window stays usable.

use factory_board_engine::{Command, ProjectReadiness};
use tauri::{AppHandle, State};

use crate::host::AppEngine;
use crate::jobs;

/// The last try, the one running now, and the Cards held for the Project.
#[tauri::command(async)]
pub fn project_readiness(engine: State<AppEngine>, repo: String) -> ProjectReadiness {
    engine.lock().project_readiness(&repo)
}

/// "Try the Project": start a try in the background. Does nothing while one runs.
#[tauri::command(async)]
pub fn try_project(app: AppHandle, engine: State<AppEngine>, repo: String) -> Result<(), String> {
    let job = engine.lock().start_try(&repo);
    if let Some(job) = job {
        jobs::spawn(app, job);
    }
    Ok(())
}

/// Stop the try after the item it is at. Returns whether one was running.
#[tauri::command(async)]
pub fn stop_try(engine: State<AppEngine>) -> bool {
    engine.lock().stop_try()
}

/// Start a held Card although the Project is not ready. The note is kept on its timeline.
#[tauri::command(async)]
pub fn start_anyway(app: AppHandle, engine: State<AppEngine>, card: u64, note: String) -> Result<(), String> {
    engine.lock().dispatch(Command::StartAnyway { card, note }).map_err(|e| e.to_string())?;
    jobs::settle(&app);
    Ok(())
}
