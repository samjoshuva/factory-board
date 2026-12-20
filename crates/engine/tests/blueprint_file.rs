//! The blueprint file: what a team may write, and what is refused.

use factory_board_engine::blueprint::{not_runnable, parse, PathKind, PathTo, StepType, DEFAULT_BLUEPRINT};

/// A blueprint for work with no repo: an article, from brief to published.
const ARTICLE: &str = r#"
version = 1
default = "article"

[blueprints.article]

[[blueprints.article.phases]]
name = "Research"
step = "agent"
tools = ["analytics"]
proof = ["sources.md"]

[[blueprints.article.phases]]
name = "Draft"
step = "agent"
prompt = "Write the article."
proof = ["draft.md"]

[[blueprints.article.phases]]
name = "Check"
step = "checks"
commands = ["wc -w draft.md"]
checklist = "style.md"
on_fail = { back_to = "Draft", retries = 2 }

[[blueprints.article.phases]]
name = "Publish"
step = "deliver"
commands = ["./publish.sh draft.md"]
"#;

fn refused(from: &str, to: &str) -> String {
    assert!(ARTICLE.contains(from), "{from}");
    parse(&ARTICLE.replacen(from, to, 1)).unwrap_err().join("\n")
}

#[test]
fn the_default_blueprint_is_one_the_board_can_run() {
    let file = parse(DEFAULT_BLUEPRINT).unwrap();
    assert!(not_runnable(&file).is_empty());
    assert_eq!(file.for_labels(&[]).unwrap().0, "software");
    let merge = file.blueprints["software"].phases.last().unwrap();
    assert!(merge.step == StepType::Deliver && merge.waits());
}

#[test]
fn work_without_a_repo_can_be_described_but_not_run_yet() {
    let file = parse(ARTICLE).unwrap();
    assert!(file.blueprints["article"].phases[3].waits());
    let why = not_runnable(&file).join("\n");
    assert!(why.contains("skip a person") && !why.contains("proof"), "{why}");
}

#[test]
fn no_file_can_deliver_without_a_person_or_switch_off_the_guard() {
    assert!(refused("step = \"deliver\"", "step = \"deliver\"\nwait = false").contains("always waits"));
    assert!(refused("default = \"article\"", "default = \"article\"\nguard = false").contains("unknown field"));
    // An agent step has no way to deliver.
    assert!(refused("tools = [\"analytics\"]", "pull_request = true").contains("deliver step"));
}

#[test]
fn mistakes_are_named() {
    assert!(refused("back_to = \"Draft\"", "back_to = \"Publish\"").contains("earlier phase"));
    assert!(refused("name = \"Draft\"", "name = \"Research\"").contains("two phases"));
    assert!(refused("commands = [\"wc -w draft.md\"]\nchecklist = \"style.md\"\n", "").contains("nothing to check"));
    assert!(refused("default = \"article\"", "default = \"blog\"").contains("not a blueprint"));
}

/// Every route out of a phase is a path to another phase or to Done, read from today's file: the
/// next phase, and for the way back, `on_fail` or else the nearest agent phase before.
#[test]
fn paths_are_derived_from_the_phases_of_todays_file() {
    let file = parse(DEFAULT_BLUEPRINT).unwrap();
    let flow = &file.blueprints[&file.default];
    let names: Vec<&str> = flow.phases.iter().map(|p| p.name.as_str()).collect();
    assert_eq!(names, ["Planning", "Building", "Proving", "Review", "Merge"]);

    let at = |name: &str| flow.index_of(name).unwrap();
    let path = |kind, to| factory_board_engine::blueprint::Path { kind, to, when: None };

    assert_eq!(flow.paths_from(at("Planning")), vec![path(PathKind::Next, PathTo::Phase(1))]);
    assert_eq!(flow.paths_from(at("Building")), vec![path(PathKind::Next, PathTo::Phase(2))]);
    assert_eq!(
        flow.paths_from(at("Proving")),
        vec![path(PathKind::Next, PathTo::Phase(3)), path(PathKind::Fail, PathTo::Phase(1))]
    );
    // The delivery is the board's own act: the path out of Review ends at Done.
    assert_eq!(
        flow.paths_from(at("Review")),
        vec![path(PathKind::Next, PathTo::Done), path(PathKind::Fail, PathTo::Phase(1))]
    );
}
