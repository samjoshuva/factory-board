//! Boards written by released versions still open. Real boards are private, so they are not in the
//! repo: point `FACTORY_SAVED_BOARDS` at a folder of `*.board.json` copies to check them.

use factory_board_engine::fakes::Fakes;
use factory_board_engine::{BoardState, Engine};

#[test]
fn copies_of_real_boards_open_and_lose_no_card() {
    let Ok(folder) = std::env::var("FACTORY_SAVED_BOARDS") else { return };
    let mut read = 0;
    for entry in std::fs::read_dir(folder).unwrap().flatten() {
        let path = entry.path();
        if !path.to_string_lossy().ends_with(".board.json") {
            continue;
        }
        let text = std::fs::read_to_string(&path).unwrap();
        let raw: serde_json::Value = serde_json::from_str(&text).unwrap();
        let state: BoardState = serde_json::from_str(&text).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
        let fakes = Fakes::new();
        *fakes.store.saved.lock().unwrap() = state;
        let engine = Engine::new(fakes.ports(1_800_000_000)).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
        let ids = |v: &serde_json::Value| v["cards"].as_array().unwrap().iter().map(|c| c["id"].as_u64().unwrap()).collect::<Vec<_>>();
        let now = serde_json::to_value(engine.state()).unwrap();
        assert_eq!(ids(&raw), ids(&now), "{}", path.display());
        for id in ids(&raw) {
            engine.card_page(id).unwrap_or_else(|_| panic!("{}: card {id} has no page", path.display()));
        }
        read += 1;
    }
    assert!(read > 0, "no *.board.json in the folder");
}
