//! Thin Tauri shell. It owns no behaviour: it holds one `Engine` and exposes
//! `dispatch`, `board_state` and `morning_review` to the UI. Real adapters replace the
//! fakes here as later tickets land (store is real; GitHub is a local stand-in).

mod file_store;
mod gh_cli;
mod repo_files;

use std::sync::{Arc, Mutex};

use factory_board_engine::fakes::Fakes;
use factory_board_engine::{
    BoardState, CardPage, Command, Engine, Event, Kanban, MorningReview, SpecProgress, TimelineEntry,
};
use tauri::{Manager, State};

use file_store::{FileStore, LocalIssues};
use gh_cli::GhCli;

struct AppEngine(Mutex<Engine>);

#[tauri::command]
fn dispatch(engine: State<AppEngine>, command: Command) -> Result<Vec<Event>, String> {
    engine.0.lock().unwrap().dispatch(command).map_err(|e| e.to_string())
}

#[tauri::command]
fn board_state(engine: State<AppEngine>) -> BoardState {
    engine.0.lock().unwrap().state().clone()
}

#[tauri::command]
fn morning_review(engine: State<AppEngine>) -> MorningReview {
    engine.0.lock().unwrap().morning_review()
}

#[tauri::command]
fn specs(engine: State<AppEngine>) -> Vec<SpecProgress> {
    engine.0.lock().unwrap().specs()
}

#[tauri::command]
fn kanban(engine: State<AppEngine>) -> Kanban {
    engine.0.lock().unwrap().kanban()
}

#[tauri::command]
fn timeline(engine: State<AppEngine>, card: u64) -> Vec<TimelineEntry> {
    engine.0.lock().unwrap().timeline(card).to_vec()
}

#[tauri::command]
fn card_page(engine: State<AppEngine>, card: u64) -> Result<CardPage, String> {
    engine.0.lock().unwrap().card_page(card).map_err(|e| e.to_string())
}

#[tauri::command]
fn pending_comments(engine: State<AppEngine>, card: u64) -> Vec<TimelineEntry> {
    engine.0.lock().unwrap().pending_comments(card)
}

pub fn run() {
    tauri::Builder::default()
        .setup(|app| {
            let dir = app.path().app_data_dir()?;
            let mut ports = Fakes::new().ports(0);
            ports.store = Arc::new(FileStore::new(dir.join("board.json")));
            ports.github = Arc::new(GhCli::new(LocalIssues::new(dir.join("issue-counter"))));
            ports.repo = Arc::new(repo_files::FsRepoFiles);
            ports.clock = Arc::new(SystemClock);
            app.manage(AppEngine(Mutex::new(Engine::new(ports)?)));
            // Pull loop: once a minute, sync if a repo is connected. Errors surface on the
            // next manual Sync; nothing is retried faster than the interval.
            let handle = app.handle().clone();
            std::thread::spawn(move || loop {
                std::thread::sleep(std::time::Duration::from_secs(60));
                let engine = handle.state::<AppEngine>();
                let mut engine = engine.0.lock().unwrap();
                if engine.state().github.repo.is_some() {
                    let _ = engine.dispatch(Command::Sync);
                }
            });
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            dispatch,
            board_state,
            morning_review,
            specs,
            kanban,
            timeline,
            card_page,
            pending_comments
        ])
        .run(tauri::generate_context!())
        .expect("error while running Factory Board");
}

struct SystemClock;
impl factory_board_engine::ports::Clock for SystemClock {
    fn now_unix(&self) -> u64 {
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_secs())
            .unwrap_or(0)
    }
}
