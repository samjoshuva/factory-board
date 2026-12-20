//! Blueprints and Orchestrator instructions are found in `.factory/`, with the old places
//! (`blueprint.toml`, `.claude/orchestrator/`) still read. Through the engine interface, with the fakes.

use factory_board_engine::fakes::Fakes;
use factory_board_engine::{gates, Command, Engine};

const REPO: &str = "/repo";
const CODEBASE: &str = "[repo]\nbase_branch = \"main\"\n";
const ONE_FLOW: &str = "version = 1\ndefault = \"Docs\"\n\n[blueprints.Docs]\nlabels = []\n\n[[blueprints.Docs.phases]]\nname = \"Writing\"\nstep = \"agent\"\nprompt = \"Write it.\"\n\n[[blueprints.Docs.phases]]\nname = \"Review\"\nstep = \"approval\"\n";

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

fn first_blueprint(engine: &Engine) -> String {
    engine.orchestrator_instructions(REPO).unwrap()[0].blueprint.clone()
}

fn write_instructions(engine: &mut Engine, text: &str) {
    let blueprint = first_blueprint(engine);
    engine
        .dispatch(Command::SaveOrchestratorInstructions { repo: REPO.into(), blueprint, text: text.into(), previous: None })
        .unwrap();
}

#[test]
fn instructions_in_dot_factory_are_read_and_so_are_the_old_ones() {
    let fakes = Fakes::new();
    let e = engine(&fakes);
    let name = first_blueprint(&e);
    let file = factory_board_engine::orchestrator::instructions::path_for(&name);
    let stem = file.rsplit('/').next().unwrap().to_string();

    fakes.repo.put(&file, "old words");
    assert_eq!(e.orchestrator_instructions(REPO).unwrap()[0].content.as_deref(), Some("old words"));

    fakes.repo.put(&format!(".factory/orchestrator/{stem}"), "new words");
    let found = &e.orchestrator_instructions(REPO).unwrap()[0];
    assert_eq!(found.content.as_deref(), Some("new words"));
    assert_eq!(found.path, format!(".factory/orchestrator/{stem}"));
}

#[test]
fn new_instructions_go_to_dot_factory_only_once_the_factory_has_a_file() {
    let old = Fakes::new();
    write_instructions(&mut engine(&old), "words");
    assert!(old.repo.list_all().iter().any(|p| p.starts_with(".claude/orchestrator/")));

    let new = Fakes::new();
    new.repo.put(".factory/factory.toml", "name = \"F\"\n");
    write_instructions(&mut engine(&new), "words");
    assert!(new.repo.list_all().iter().any(|p| p.starts_with(".factory/orchestrator/")), "{:?}", new.repo.list_all());
    assert!(!new.repo.list_all().iter().any(|p| p.starts_with(".claude/orchestrator/")));
}

#[test]
fn a_change_to_a_factory_file_is_a_change_to_the_boards_rules() {
    for path in [".factory/factory.toml", ".factory/blueprint.toml", ".factory/orchestrator/build.md"] {
        assert!(gates::is_rule_path(path), "{path}");
    }
}
