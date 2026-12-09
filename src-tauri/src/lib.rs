//! Thin Tauri shell. It owns no behaviour: it holds one `Engine` and exposes
//! `dispatch` and `board_state` to the UI. Real adapters replace the fakes here
//! as later tickets land.

use std::sync::Mutex;

use factory_board_engine::fakes::Fakes;
use factory_board_engine::{BoardState, Command, Engine, Event};
use tauri::State;

struct AppEngine(Mutex<Engine>);

#[tauri::command]
fn dispatch(engine: State<AppEngine>, command: Command) -> Result<Vec<Event>, String> {
    engine.0.lock().unwrap().dispatch(command).map_err(|e| e.to_string())
}

#[tauri::command]
fn board_state(engine: State<AppEngine>) -> BoardState {
    engine.0.lock().unwrap().state().clone()
}

pub fn run() {
    // Scaffold: fakes until the real adapters exist.
    let engine = Engine::new(Fakes::new().ports(0)).expect("engine starts");
    tauri::Builder::default()
        .manage(AppEngine(Mutex::new(engine)))
        .invoke_handler(tauri::generate_handler![dispatch, board_state])
        .run(tauri::generate_context!())
        .expect("error while running Factory Board");
}
