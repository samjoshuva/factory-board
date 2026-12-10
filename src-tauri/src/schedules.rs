//! The shell's schedule clock: asks the engine for the Cards that are due. No behaviour here.

use factory_board_engine::Command;
use tauri::{AppHandle, Manager};

use crate::host::{publish_all, AppEngine};

/// One tick. Does nothing until a Project is known.
pub fn tick(app: &AppHandle) {
    let state = app.state::<AppEngine>();
    let Some(repo) = state.lock().schedule_target() else { return };
    let events = state.lock().dispatch(Command::RunSchedules { repo });
    if let Ok(events) = events {
        publish_all(app, &events);
    }
}
