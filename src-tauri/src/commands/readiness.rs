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

/// Ask for a fix to what is not ready: a Setup draft is made in the background from what failed.
/// Nothing is written before the person accepts it.
#[tauri::command(async)]
pub fn ask_for_fix(app: AppHandle, engine: State<AppEngine>, repo: String, items: Vec<String>) -> Result<(), String> {
    let job = engine.lock().start_fix(&repo, &items).map_err(|e| e.to_string())?;
    jobs::spawn(app, job);
    Ok(())
}

/// Make a Ticket that repairs a Check failing on the base branch. A person's: in a Project
/// connected to GitHub it makes an issue.
#[tauri::command(async)]
pub fn make_repair_ticket(app: AppHandle, engine: State<AppEngine>, repo: String, item: String) -> Result<(), String> {
    engine.lock().dispatch(Command::MakeRepairTicket { repo, item }).map_err(|e| e.to_string())?;
    jobs::settle(&app);
    Ok(())
}

/// Start a held Card although the Project is not ready. The note is kept on its timeline.
#[tauri::command(async)]
pub fn start_anyway(app: AppHandle, engine: State<AppEngine>, card: u64, note: String) -> Result<(), String> {
    engine.lock().dispatch(Command::StartAnyway { card, note }).map_err(|e| e.to_string())?;
    jobs::settle(&app);
    Ok(())
}
