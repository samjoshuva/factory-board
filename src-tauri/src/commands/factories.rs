//! The Factories: listing them, and the new-factory flow. Every command goes through
//! `Factories::dispatch`; nothing here decides anything.

use factory_board_engine::{BundleImportView, DraftView, FactoryCommand, FactoryEvent, FactorySummary};
use tauri::{AppHandle, Manager, State};

use crate::host::{publish, publish_all, AppEngine};
use crate::{jobs, sync};

/// A command for the Factories seam: a step of the new-factory flow, which is the only way
/// Create is reached.
#[tauri::command(async)]
pub fn factory_dispatch(engine: State<AppEngine>, command: FactoryCommand) -> Result<Vec<FactoryEvent>, String> {
    engine.factories().dispatch(command).map_err(|e| e.to_string())
}

/// Start drafting the Blueprint from words, over every Codebase. The agent runs on a thread of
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

/// Draft what each Codebase owns, as a job: the engine hands out the job, it runs here with
/// `Factories` not held (an agent reads each folder), and the engine records how it ended.
/// `names` empty drafts every Codebase that has no sentence yet.
#[tauri::command]
pub async fn factory_draft_owns(engine: State<'_, AppEngine>, names: Vec<String>) -> Result<Vec<FactoryEvent>, String> {
    let job = engine.factories().prepare_owns(names).map_err(|e| e.to_string())?;
    let Some(job) = job else {
        return Ok(vec![FactoryEvent::OwnsDrafted { drafted: vec![], failed: vec![] }]);
    };
    let report = tauri::async_runtime::spawn_blocking(move || job.execute()).await.map_err(|e| e.to_string())?;
    engine.factories().finish_owns(report).map_err(|e| e.to_string())
}

/// What adding a Bundle (a whole Factory, or only a Blueprint) would do. Writes nothing.
#[tauri::command(async)]
pub fn factory_preview_bundle(engine: State<AppEngine>, text: String) -> BundleImportView {
    engine.factories().preview_bundle(&text)
}

/// The open Factory as one Bundle file's text.
#[tauri::command(async)]
pub fn factory_export(engine: State<AppEngine>) -> Result<String, String> {
    engine.factories().export_factory().map_err(|e| e.to_string())
}

/// Take a Factory off the app (its board and proof the app stored; never its folders, repos or
/// the work it was reading). Refused while work or a pull is running, as a switch is, because
/// both finish into whichever Factory is open. Removing the open one opens the first left.
#[tauri::command(async)]
pub fn factory_remove(app: AppHandle, engine: State<AppEngine>, id: String) -> Result<(), String> {
    if jobs::working() || sync::pass_running() {
        return Err("Work is running in this Factory. Fix: wait for it to finish (or stop it), then remove.".into());
    }
    let was_open = id == engine.factories().open_id();
    engine.factories().dispatch(FactoryCommand::RemoveFactory { id }).map_err(|e| e.to_string())?;
    if was_open {
        sync::announce_open_factory(&app);
        std::thread::spawn(move || {
            sync::run_sync_pass(&app, false);
            jobs::settle(&app);
        });
    }
    Ok(())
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
