//! Starting a Workflow from a Template: the list shows phases first, adding keeps what is there.

use factory_board_engine::fakes::Fakes;
use factory_board_engine::Engine;

fn engine() -> Engine {
    Engine::new(Fakes::new().ports(100)).unwrap()
}

const FILE: &str = r#"# Ours
version = 1
default = "software"

[workflows.software]
labels = ["feature"]

[[workflows.software.phases]]
name = "Building"
step = "agent"

[[workflows.software.phases]]
name = "Review"
step = "approval"
"#;

#[test]
fn the_software_workflow_is_a_template_that_shows_its_phases() {
    let e = engine();
    let t = e.workflow_templates();
    let software = t.iter().find(|t| t.id == "software").expect("software template");
    let names: Vec<_> = software.phases.iter().map(|p| p.name.as_str()).collect();
    assert_eq!(names, ["Planning", "Building", "Proving", "Review", "Merge"]);
    assert!(!software.summary.is_empty());
}

#[test]
fn every_template_parses_and_is_runnable() {
    let e = engine();
    for t in e.workflow_templates() {
        let added = e.add_workflow_from_template("", &t.id).unwrap();
        assert!(e.workflow_text_problems(&added.text).is_empty(), "{}: {:?}", t.id, e.workflow_text_problems(&added.text));
    }
}

#[test]
fn adding_to_a_file_keeps_it_and_picks_a_free_name() {
    let e = engine();
    let added = e.add_workflow_from_template(FILE, "software").unwrap();
    assert_eq!(added.workflow, "software-2");
    assert!(added.text.starts_with(FILE.trim_end()), "existing text untouched");
    let out = e.workflow_outline_of(&added.text);
    assert!(out.problems.is_empty(), "{:?}", out.problems);
    assert_eq!(out.workflows.len(), 2);
    let old = out.workflows.iter().find(|w| w.name == "software").unwrap();
    assert_eq!(old.phases.len(), 2);
    assert_eq!(old.labels, ["feature"]);
    assert!(old.is_default);
    let again = e.add_workflow_from_template(&added.text, "software").unwrap();
    assert_eq!(again.workflow, "software-3");
}

#[test]
fn a_file_that_is_not_toml_or_an_unknown_template_is_refused() {
    let e = engine();
    assert!(e.add_workflow_from_template("not = [", "software").is_err());
    assert!(e.add_workflow_from_template(FILE, "nope").unwrap_err().contains("nope"));
}

#[test]
fn an_empty_file_becomes_the_template_itself() {
    let e = engine();
    let added = e.add_workflow_from_template("  \n", "software").unwrap();
    assert_eq!(added.workflow, "software");
    assert_eq!(e.workflow_outline_of(&added.text).workflows[0].phases.len(), 5);
}
