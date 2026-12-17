//! The Factories: listing them, and the new-factory flow. Every command goes through
//! `Factories::dispatch`; nothing here decides anything.

use factory_board_engine::{DraftView, FactoryCommand, FactoryEvent, FactorySummary};
use tauri::{AppHandle, State};

use crate::host::AppEngine;
use crate::{jobs, sync};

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

/// Open another Factory. Only the open Factory runs: its sync, Orchestrator and jobs are the
/// shell's, and they finish into whichever engine is open, so the switch is refused while work
/// or a pull is running. Once open it pulls from its Source at once, rather than waiting for the
/// minute (a Factory not open was not syncing). See "Background Factories" in the engine README.
#[tauri::command(async)]
pub fn factory_open(app: AppHandle, engine: State<AppEngine>, id: String) -> Result<(), String> {
    if id == engine.factories().open_id() {
        return Ok(());
    }
    if jobs::working() || sync::pass_running() {
        return Err("Work is running in this Factory. Fix: wait for it to finish (or stop it), then switch.".into());
    }
    engine.factories().dispatch(FactoryCommand::OpenFactory { id }).map_err(|e| e.to_string())?;
    // The sidebar's sync row now describes the Factory that is open.
    sync::announce_open_factory(&app);
    std::thread::spawn(move || {
        sync::run_sync_pass(&app, false);
        jobs::settle(&app);
    });
    Ok(())
}
