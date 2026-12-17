//! The shell's side of GitHub sync: the once-a-minute pull, Sync now, and what the sidebar
//! shows. The engine is not held while GitHub answers.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Mutex;

use factory_board_engine::ports::SourceAccount;
use factory_board_engine::{Engine, ImportFilter, RepoLabel, SourceChoice, SyncStatus};
use tauri::{AppHandle, Emitter, Manager, State};

use crate::host::{publish_all, AppEngine};

/// What the sidebar shows about sync. Kept outside the engine lock so it can be read while a
/// pass is running (a pass holds the engine for as long as GitHub takes to answer).
#[derive(Clone, serde::Serialize)]
pub struct SyncSnapshot {
    status: SyncStatus,
    syncing: bool,
    /// The connected repo, or none (the sidebar then says Not connected).
    repo: Option<String>,
    filter: ImportFilter,
    /// Where the work comes from, and what is written back to it. Never a token.
    source: SourceChoice,
    status_writes: bool,
    results: bool,
}

#[derive(Default)]
pub struct SyncShared(Mutex<Option<SyncSnapshot>>);

impl SyncShared {
    pub fn new(snapshot: SyncSnapshot) -> Self {
        Self(Mutex::new(Some(snapshot)))
    }
}

static SYNC_BUSY: AtomicBool = AtomicBool::new(false);

pub fn snapshot_of(engine: &Engine, syncing: bool) -> SyncSnapshot {
    let github = &engine.state().github;
    SyncSnapshot {
        status: engine.sync_status(),
        syncing,
        repo: github.repo.clone(),
        filter: github.import_filter.clone(),
        source: github.source.clone(),
        status_writes: !github.status_writes_off,
        results: !github.results_off,
    }
}

fn announce_sync(app: &AppHandle, snapshot: SyncSnapshot) {
    *app.state::<SyncShared>().0.lock().unwrap() = Some(snapshot.clone());
    let _ = app.emit("sync-status", snapshot);
}

/// One pull through the same path as the `Sync` command (failures are recorded in the board by
/// the engine), then tell the UI. The background loop and `sync_now` both come here. A pass
/// already running is not doubled; its snapshot comes back instead.
pub fn run_sync_pass(app: &AppHandle, fresh: bool) -> SyncSnapshot {
    let shared = app.state::<SyncShared>();
    if SYNC_BUSY.swap(true, Ordering::SeqCst) {
        let current = shared.0.lock().unwrap().clone();
        return current.unwrap_or_else(|| snapshot_of(&app.state::<AppEngine>().lock(), true));
    }
    let last = shared.0.lock().unwrap().clone();
    if let Some(mut s) = last {
        s.syncing = true;
        announce_sync(app, s);
    }
    let snapshot = pull(app, fresh);
    SYNC_BUSY.store(false, Ordering::SeqCst);
    announce_sync(app, snapshot.clone());
    snapshot
}

/// Whether a pull is running now. The shell asks this before it switches Factory.
pub fn pass_running() -> bool {
    SYNC_BUSY.load(Ordering::SeqCst)
}

/// A different Factory is open: say what its sync row shows, from its own board.
pub fn announce_open_factory(app: &AppHandle) {
    let snapshot = snapshot_of(&app.state::<AppEngine>().lock(), false);
    announce_sync(app, snapshot);
}

/// How often a read the board overtook is done again before it is finished as it is.
const READS: u32 = 3;

/// Prepare under the lock, read GitHub without it, record under it again. A failure is
/// recorded in the board by the engine. `fresh` reads everything, not only what changed.
fn pull(app: &AppHandle, fresh: bool) -> SyncSnapshot {
    let engine = app.state::<AppEngine>();
    for read in 1..=READS {
        let prepared = {
            let mut engine = engine.lock();
            match engine.can_sync() {
                true if fresh => engine.prepare_fresh_sync().ok(),
                true => engine.prepare_sync().ok(),
                false => None,
            }
        };
        let Some(prepared) = prepared else { break };
        let fetched = prepared.execute();
        let mut held = engine.lock();
        if read < READS && held.overtaken(&prepared) {
            continue;
        }
        let finished = held.finish_sync(prepared, fetched);
        drop(held);
        if let Ok(events) = finished {
            publish_all(app, &events);
        }
        break;
    }
    let mut engine = engine.lock();
    // Cards waiting for a file move on once it is in their folder: a quick look, no network.
    if let Ok(events) = engine.dispatch(factory_board_engine::Command::CheckWaits) {
        publish_all(app, &events);
    }
    snapshot_of(&engine, false)
}

#[tauri::command(async)]
pub fn sync_status(engine: State<AppEngine>, shared: State<SyncShared>) -> SyncSnapshot {
    if let Some(s) = shared.0.lock().unwrap().clone() {
        return s;
    }
    snapshot_of(&engine.lock(), false)
}

/// Run one pull now, off the UI thread, and return how it went. It reads everything from GitHub
/// again. A pass already running may not, so it is waited for first.
#[tauri::command]
pub async fn sync_now(app: AppHandle) -> Result<SyncSnapshot, String> {
    tauri::async_runtime::spawn_blocking(move || {
        while SYNC_BUSY.load(Ordering::SeqCst) {
            std::thread::sleep(std::time::Duration::from_millis(200));
        }
        run_sync_pass(&app, true)
    })
    .await.map_err(|e| e.to_string())
}

/// The Projects a dpaperwork token can open, before it is saved. The engine is not held while
/// the address answers.
#[tauri::command(async)]
pub fn source_projects(engine: State<AppEngine>, address: String, token: String) -> Result<SourceAccount, String> {
    let address = factory_board_engine::check_address(&address).map_err(|e| e.to_string())?;
    let sources = engine.lock().sources();
    sources.account(&address, token.trim()).map_err(|e| e.to_string())
}

/// Read the sync status again after a choice about the Source changed it.
#[tauri::command(async)]
pub fn refresh_sync_status(app: AppHandle) -> SyncSnapshot {
    let snapshot = snapshot_of(&app.state::<AppEngine>().lock(), SYNC_BUSY.load(Ordering::SeqCst));
    announce_sync(&app, snapshot.clone());
    snapshot
}

/// Labels of the repo with open issue counts, from the last full pull (no network).
#[tauri::command(async)]
pub fn repo_labels(engine: State<AppEngine>) -> Vec<RepoLabel> {
    engine.lock().repo_labels()
}

/// How many new cards a filter would import, from the last full pull (no network).
#[tauri::command(async)]
pub fn import_preview(engine: State<AppEngine>, filter: ImportFilter) -> Option<usize> {
    engine.lock().import_preview(&filter)
}
