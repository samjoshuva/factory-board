//! The workflow file: what a team may write, and what is refused.

use factory_board_engine::workflow::{parse, StepType, DEFAULT_WORKFLOW};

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
fn the_default_workflow_is_valid_and_a_label_picks_the_spec_one() {
    let file = parse(DEFAULT_WORKFLOW).unwrap();
    assert_eq!(file.for_labels(&[]).0, "software");
    assert_eq!(file.for_labels(&["Spec".into()]).0, "spec");
    let merge = file.workflows["software"].phases.last().unwrap();
    assert!(merge.step == StepType::Deliver && merge.waits());
}

#[test]
fn work_without_a_repo_can_be_described() {
    let file = parse(ARTICLE).unwrap();
    assert!(file.workflows["article"].phases[3].waits());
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
