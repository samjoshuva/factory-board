//! Settings the board used to have: a schedule, a phase's one-line `skill` and the project's
//! `build_skill`. A file that still has one is told the fix, and a board saved with them loads.

use factory_board_engine::fakes::Fakes;
use factory_board_engine::blueprint::{parse, Blueprint, DEFAULT_BLUEPRINT};
use factory_board_engine::{config, BoardState, Engine, Placement};

fn problems(text: &str) -> String {
    parse(text).unwrap_err().join("\n")
}

#[test]
fn a_blueprint_file_with_a_schedule_is_told_to_remove_it() {
    let why = problems(&format!("{DEFAULT_BLUEPRINT}\n[blueprints.software.schedule]\nevery = \"weekly\"\ntitle = \"Article\"\n"));
    assert!(why.contains("no longer has") && why.contains("[blueprints.software.schedule]"), "{why}");
}

#[test]
fn a_phase_with_the_one_line_skill_is_told_to_use_the_projects_skills() {
    let why = problems(&DEFAULT_BLUEPRINT.replacen("name = \"Building\"\n", "name = \"Building\"\nskill = \"team:build\"\n", 1));
    assert!(why.contains("\"Building\"") && why.contains("skills = ["), "{why}");
    let why = problems(&format!("{DEFAULT_BLUEPRINT}\n[blueprints.bugs]\nbase = \"software\"\n[blueprints.bugs.override.Building]\nskill = \"fix\"\n"));
    assert!(why.contains("\"bugs\"") && why.contains("skills = ["), "{why}");
}

#[test]
fn a_project_file_with_a_build_skill_is_told_to_remove_the_line() {
    let why = config::parse("[repo]\nbase_branch = \"main\"\n\n[agent]\nbuild_skill = \"team:build\"\n").unwrap_err();
    assert!(why[0].line == Some(5) && why[0].to_string().contains("no longer a setting"), "{why:?}");
}

/// A card keeps its Blueprint inside the saved board, with every setting written out, empty ones too.
#[test]
fn a_board_saved_with_the_old_settings_still_loads_and_its_card_keeps_its_version() {
    let flow = parse(DEFAULT_BLUEPRINT).unwrap().blueprints.remove("software").unwrap();
    let mut saved = serde_json::to_value(&flow).unwrap();
    assert!(saved.get("schedule").is_none() && saved["phases"][0].get("skill").is_none(), "never written again");
    saved["schedule"] = serde_json::Value::Null;
    for phase in saved["phases"].as_array_mut().unwrap() {
        phase["skill"] = serde_json::Value::Null;
    }
    let same: Blueprint = serde_json::from_value(saved.clone()).unwrap();
    assert_eq!(same, flow);

    saved["phases"][1]["skill"] = "team:build".into();
    let board = serde_json::json!({
        "version": 2,
        "cards": [{ "id": 1, "title": "Export", "phase": "Building", "status": "idle", "kind": "ticket", "created_at": 1 }],
        "placements": { "1": { "blueprint": "software", "phase": "Building", "step": "agent", "pinned": saved } },
        "test_cards": {}, "schedules": {}, "scheduled_cards": {}
    });
    let state: BoardState = serde_json::from_value(board).unwrap();
    let fakes = Fakes::new();
    factory_board_engine::ports::Store::save(fakes.store.as_ref(), &state).unwrap();
    let engine = Engine::new(fakes.ports(100)).unwrap();
    let at: Placement = engine.placement(1).unwrap().clone();
    assert_eq!((at.phase.as_str(), at.pinned.is_some()), ("Building", true));
}
