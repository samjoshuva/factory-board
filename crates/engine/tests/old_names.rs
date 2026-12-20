//! A project written when a Blueprint was called a Workflow keeps working.

use factory_board_engine::fakes::Fakes;
use factory_board_engine::{Command, Engine};

const REPO: &str = "acme/app";
const OLD: &str = "version = 1\ndefault = \"writing\"\n\n# keep me\n[[workflows.writing.phases]]\nname = \"Draft\"\nstep = \"agent\"\ngoal = \"Write it.\"\n\n[[workflows.writing.phases]]\nname = \"Review\"\nstep = \"approval\"\n";

#[test]
fn an_old_workflow_file_is_read_as_the_blueprint() {
    let fakes = Fakes::new();
    fakes.repo.put("workflow.toml", OLD);
    let engine = Engine::new(fakes.ports(100)).unwrap();
    let outline = engine.blueprint_outline(REPO);
    assert!(outline.problems.is_empty(), "{:?}", outline.problems);
    assert_eq!(outline.blueprints[0].name, "writing");
}

#[test]
fn a_change_is_written_to_the_old_file_with_the_new_tables() {
    let fakes = Fakes::new();
    fakes.repo.put(".factory/workflow.toml", OLD);
    let mut engine = Engine::new(fakes.ports(100)).unwrap();
    let before = engine.blueprint_source(REPO).unwrap().text;
    let text = before.replace("Write it.", "Write it well.");
    engine.dispatch(Command::SaveBlueprint { repo: REPO.into(), text, previous: Some(before) }).unwrap();
    let saved = fakes.repo.get(".factory/workflow.toml").unwrap();
    assert!(saved.contains("[[blueprints.writing.phases]]") && saved.contains("# keep me") && saved.contains("Write it well."), "{saved}");
    assert!(fakes.repo.get(".factory/blueprint.toml").is_none() && fakes.repo.get("blueprint.toml").is_none());
}
