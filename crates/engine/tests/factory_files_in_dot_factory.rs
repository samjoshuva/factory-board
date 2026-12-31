//! Blueprints and Orchestrator instructions are found in `.factory/`, with the old places
//! (`blueprint.toml`, `.claude/orchestrator/`) still read. Through the engine interface, with the fakes.

use factory_board_engine::fakes::Fakes;
use factory_board_engine::{gates, Command, Engine};

const REPO: &str = "/repo";
const CODEBASE: &str = "[repo]\nbase_branch = \"main\"\n";
const ONE_FLOW: &str = "version = 2\n\n[blueprints.Docs]\n\n[[blueprints.Docs.steps]]\nname = \"Writing\"\ndo = \"Write it.\"\n";

fn engine(fakes: &Fakes) -> Engine {
    fakes.repo.put("factory.toml", CODEBASE);
    Engine::new(fakes.ports(100)).unwrap()
}

fn names(engine: &Engine) -> Vec<String> {
    engine.project_blueprints(REPO).unwrap().blueprints.keys().cloned().collect()
}

#[test]
fn a_blueprint_in_dot_factory_is_the_one_the_board_runs() {
    let fakes = Fakes::new();
    fakes.repo.put(".factory/blueprint.toml", ONE_FLOW);
    assert_eq!(names(&engine(&fakes)), vec!["Docs"]);
}

#[test]
fn the_old_blueprint_file_at_the_root_is_still_read() {
    let fakes = Fakes::new();
    fakes.repo.put("blueprint.toml", ONE_FLOW);
    assert_eq!(names(&engine(&fakes)), vec!["Docs"]);
}

#[test]
fn dot_factory_wins_when_both_places_have_a_blueprint_file() {
    let fakes = Fakes::new();
    fakes.repo.put("blueprint.toml", &ONE_FLOW.replace("Docs", "Old"));
    fakes.repo.put(".factory/blueprint.toml", ONE_FLOW);
    assert_eq!(names(&engine(&fakes)), vec!["Docs"]);
}

fn save(engine: &mut Engine) {
    let previous = engine.blueprint_source(REPO).unwrap();
    let previous = previous.on_disk.then_some(previous.text);
    engine.dispatch(Command::SaveBlueprint { repo: REPO.into(), text: ONE_FLOW.into(), previous }).unwrap();
}

#[test]
fn a_saved_blueprint_goes_where_the_file_already_is() {
    let old = Fakes::new();
    old.repo.put("blueprint.toml", &ONE_FLOW.replace("Docs", "Old"));
    save(&mut engine(&old));
    assert_eq!(old.repo.get("blueprint.toml").as_deref(), Some(ONE_FLOW));
    assert!(old.repo.get(".factory/blueprint.toml").is_none());

    let new = Fakes::new();
    new.repo.put(".factory/blueprint.toml", &ONE_FLOW.replace("Docs", "Old"));
    save(&mut engine(&new));
    assert_eq!(new.repo.get(".factory/blueprint.toml").as_deref(), Some(ONE_FLOW));
}

#[test]
fn a_first_blueprint_goes_to_dot_factory_once_the_factory_has_a_file_and_to_the_old_place_before() {
    let before = Fakes::new();
    save(&mut engine(&before));
    assert!(before.repo.get("blueprint.toml").is_some(), "an old board keeps everything where it was");

    let after = Fakes::new();
    after.repo.put(".factory/factory.toml", "name = \"F\"\n");
    save(&mut engine(&after));
    assert!(after.repo.get(".factory/blueprint.toml").is_some());
    assert!(after.repo.get("blueprint.toml").is_none());
}

#[test]
fn a_change_to_a_factory_file_is_a_change_to_the_boards_rules() {
    for path in [".factory/factory.toml", ".factory/blueprint.toml"] {
        assert!(gates::is_rule_path(path), "{path}");
    }
}
