//! The workflow file: what a team may write, and what is refused.

use factory_board_engine::workflow::{not_runnable, parse, StepType, DEFAULT_WORKFLOW};

/// A workflow for work with no repo: an article, from brief to published.
const ARTICLE: &str = r#"
version = 1
default = "article"

[workflows.article]

[[workflows.article.phases]]
name = "Research"
step = "agent"
tools = ["analytics"]
proof = ["sources.md"]

[[workflows.article.phases]]
name = "Draft"
step = "agent"
prompt = "Write the article."
proof = ["draft.md"]

[[workflows.article.phases]]
name = "Check"
step = "checks"
commands = ["wc -w draft.md"]
checklist = "style.md"
on_fail = { back_to = "Draft", retries = 2 }

[[workflows.article.phases]]
name = "Publish"
step = "deliver"
commands = ["./publish.sh draft.md"]
"#;

fn refused(from: &str, to: &str) -> String {
    assert!(ARTICLE.contains(from), "{from}");
    parse(&ARTICLE.replacen(from, to, 1)).unwrap_err().join("\n")
}

#[test]
fn the_default_workflow_is_one_the_board_can_run() {
    let file = parse(DEFAULT_WORKFLOW).unwrap();
    assert!(not_runnable(&file).is_empty());
    assert_eq!(file.for_labels(&[]).unwrap().0, "software");
    let merge = file.workflows["software"].phases.last().unwrap();
    assert!(merge.step == StepType::Deliver && merge.waits());
}

#[test]
fn work_without_a_repo_can_be_described_but_not_run_yet() {
    let file = parse(ARTICLE).unwrap();
    assert!(file.workflows["article"].phases[3].waits());
    let why = not_runnable(&file).join("\n");
    assert!(why.contains("show named proof files") && why.contains("skip a person"), "{why}");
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
    assert!(refused("default = \"article\"", "default = \"blog\"").contains("not a workflow"));
}
