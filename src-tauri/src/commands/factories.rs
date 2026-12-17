//! The Factories: listing them, and the new-factory flow. Every command goes through
//! `Factories::dispatch`; nothing here decides anything.

use factory_board_engine::{DraftView, FactoryCommand, FactoryEvent, FactorySummary};
use tauri::{AppHandle, Manager, State};

use crate::host::{publish, publish_all, AppEngine};

/// A command for the Factories seam: a step of the new-factory flow, which is the only way
/// Create is reached.
#[tauri::command(async)]
pub fn factory_dispatch(engine: State<AppEngine>, command: FactoryCommand) -> Result<Vec<FactoryEvent>, String> {
    engine.factories().dispatch(command).map_err(|e| e.to_string())
}

/// Start drafting the Workflow from words, over every Codebase. The agent runs on a thread of
/// its own with no engine held; progress and the end arrive as `run-event`s (`setup_*`). Stopping
/// it is `stop_setup`.
#[tauri::command(async)]
pub fn factory_draft_setup(app: AppHandle, engine: State<AppEngine>, words: String) -> Result<(), String> {
    let job = engine.factories().start_draft_setup(&words).map_err(|e| e.to_string())?;
    std::thread::spawn(move || {
        let report = job.execute(&mut |e| publish(&app, &e));
        let events = app.state::<AppEngine>().factories().finish_draft_setup(&job, report).unwrap_or_default();
        for event in events {
            if let FactoryEvent::Board(board) = event {
                publish_all(&app, &board);
            }
        }
    });
    Ok(())
}

/// The new Factory being made, read from its drafted files, or none.
#[tauri::command(async)]
pub fn factory_draft(engine: State<AppEngine>) -> Result<Option<DraftView>, String> {
    engine.factories().draft_view().map_err(|e| e.to_string())
}

/// Nothing is set up yet: the app opens the new-factory flow.
#[tauri::command(async)]
pub fn factory_first_visit(engine: State<AppEngine>) -> bool {
    engine.factories().first_visit()
}

/// The Factories, and which is open.
#[tauri::command(async)]
pub fn factories_list(engine: State<AppEngine>) -> (Vec<FactorySummary>, String) {
    let f = engine.factories();
    (f.list().to_vec(), f.open_id().to_string())
}
