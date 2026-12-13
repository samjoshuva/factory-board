//! Setting a project up by saying how you work. Drafting from a Template, accepting and
//! discarding go through `dispatch`; only the agent's run needs a thread of its own.

use std::sync::Arc;

use factory_board_engine::{Engine, PreparedSetup, SetupView, WayOfWorking, SETUP_RUN};
use tauri::{AppHandle, State};

use crate::claude_runner::ClaudeRunner;
use crate::host::AppEngine;
use crate::jobs;

/// The draft to read before accepting it, or none.
#[tauri::command(async)]
pub fn setup_view(engine: State<AppEngine>, folder: String) -> Option<SetupView> {
    engine.lock().setup_view(folder.trim())
}

/// How the project works now, read from its files.
#[tauri::command(async)]
pub fn way_of_working(engine: State<AppEngine>, folder: String) -> WayOfWorking {
    engine.lock().way_of_working(folder.trim())
}

/// Start drafting in the background. Progress and the end arrive as `run-event`s.
#[tauri::command(async)]
pub fn draft_setup(app: AppHandle, engine: State<AppEngine>, folder: String, words: String) -> Result<(), String> {
    let prepared = engine.lock().prepare_setup(folder.trim(), &words).map_err(|e| e.to_string())?;
    jobs::spawn(app, prepared, PreparedSetup::execute, Engine::finish_setup);
    Ok(())
}

/// Stop the agent that is drafting. False when none is.
#[tauri::command]
pub fn stop_setup(runner: State<Arc<ClaudeRunner>>) -> bool {
    runner.stop(SETUP_RUN)
}
