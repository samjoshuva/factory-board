//! The Factories: listing them, and the new-factory flow. Every command goes through
//! `Factories::dispatch`; nothing here decides anything.

use factory_board_engine::{DraftView, FactoryCommand, FactoryEvent, FactorySummary};
use tauri::State;

use crate::host::AppEngine;

/// A command for the Factories seam: a step of the new-factory flow, which is the only way
/// Create is reached.
#[tauri::command(async)]
pub fn factory_dispatch(engine: State<AppEngine>, command: FactoryCommand) -> Result<Vec<FactoryEvent>, String> {
    engine.factories().dispatch(command).map_err(|e| e.to_string())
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
