//! The Kanban shows one Workflow at a time: its own columns and only its own cards. Morning review
//! lists cards from every Workflow.

use factory_board_engine::fakes::Fakes;
use factory_board_engine::workflow::DEFAULT_WORKFLOW;
use factory_board_engine::{Command, Engine, Mover, Phase};

fn flow(name: &str, label: &str, first: &str) -> String {
    format!(
        "[workflows.{name}]\nlabels = [\"{label}\"]\n\
         [[workflows.{name}.phases]]\nname = \"{first}\"\nstep = \"agent\"\n\
         [[workflows.{name}.phases]]\nname = \"Sign-off\"\nstep = \"approval\"\n\
         [[workflows.{name}.phases]]\nname = \"Ship\"\nstep = \"deliver\"\npull_request = true\n"
    )
}

/// The built-in "software" Workflow plus "hotfix" and "docs".
fn board() -> (Fakes, Engine) {
    let fakes = Fakes::new();
    fakes.repo.put(
        "workflow.toml",
        &format!("{DEFAULT_WORKFLOW}\n{}\n{}", flow("hotfix", "hotfix", "Fixing"), flow("docs", "docs", "Writing")),
    );
    let mut engine = Engine::new(fakes.ports(100)).unwrap();
    engine.dispatch(Command::ConnectRepo { repo: "me/app".into() }).unwrap();
    (fakes, engine)
}

fn import(fakes: &Fakes, engine: &mut Engine, title: &str, labels: &[&str]) -> u64 {
    let n = fakes.github.file_issue(title, "Do it.\n\n## Acceptance criteria\n\n1. Works\n", labels);
    engine.dispatch(Command::Sync).unwrap();
    n
}

fn names(engine: &Engine, workflow: &str) -> Vec<String> {
    engine.kanban_of(workflow).columns.into_iter().map(|c| c.name).collect()
}

fn ids(engine: &Engine, workflow: &str) -> Vec<u64> {
    engine.kanban_of(workflow).columns.into_iter().flat_map(|c| c.cards).map(|c| c.id).collect()
}

#[test]
fn each_workflow_shows_its_own_columns_and_only_its_own_cards() {
    let (fakes, mut engine) = board();
    let plain = import(&fakes, &mut engine, "Plain", &["inbox"]);
    let urgent = import(&fakes, &mut engine, "Urgent", &["inbox", "hotfix"]);

    assert_eq!(names(&engine, "software"), ["Inbox", "Planning", "Building", "Proving", "Review", "Merge", "Done"]);
    assert_eq!(names(&engine, "hotfix"), ["Inbox", "Fixing", "Sign-off", "Ship", "Done"]);
    assert_eq!(ids(&engine, "software"), [plain]);
    assert_eq!(ids(&engine, "hotfix"), [urgent]);
    // The plain board is the default Workflow's.
    assert_eq!(engine.kanban().workflow, "software");
    assert_eq!(engine.kanban().workflows, ["software", "docs", "hotfix"]);
}

#[test]
fn a_card_that_moved_on_stays_in_its_workflows_columns() {
    let (fakes, mut engine) = board();
    let urgent = import(&fakes, &mut engine, "Urgent", &["inbox", "hotfix"]);
    engine.dispatch(Command::MoveCard { card: urgent, to: Phase::new("Fixing"), by: Mover::Founder }).unwrap();
    let fixing = engine.kanban_of("hotfix").columns.into_iter().find(|c| c.name == "Fixing").unwrap();
    assert_eq!(fixing.cards.iter().map(|c| c.id).collect::<Vec<_>>(), [urgent]);
    assert!(ids(&engine, "software").is_empty());
}

#[test]
fn a_board_with_one_workflow_lists_just_that_one() {
    let fakes = Fakes::new();
    let engine = Engine::new(fakes.ports(100)).unwrap();
    assert_eq!(engine.kanban().workflows, ["software"]);
}

#[test]
fn an_unknown_workflow_shows_the_default() {
    let (_fakes, engine) = board();
    assert_eq!(engine.kanban_of("gone").workflow, "software");
}

#[test]
fn a_card_matching_two_workflows_is_refused_naming_both_and_stays_visible() {
    let (fakes, mut engine) = board();
    let both = import(&fakes, &mut engine, "Both", &["inbox", "hotfix", "docs"]);

    let refused = engine
        .dispatch(Command::MoveCard { card: both, to: Phase::new("Planning"), by: Mover::Founder })
        .unwrap_err()
        .to_string();
    assert!(refused.contains("\"docs\"") && refused.contains("\"hotfix\""), "{refused}");
    assert_eq!(engine.state().cards[0].phase, Phase::inbox());

    for workflow in ["software", "hotfix", "docs"] {
        assert_eq!(ids(&engine, workflow), [both], "{workflow}");
    }
    let k = engine.kanban();
    assert_eq!(k.conflicts.len(), 1);
    assert_eq!(k.conflicts[0].card, both);
    assert!(k.conflicts[0].reason.contains("\"docs\"") && k.conflicts[0].reason.contains("\"hotfix\""));
}

#[test]
fn morning_review_lists_cards_from_every_workflow() {
    let (fakes, mut engine) = board();
    let plain = import(&fakes, &mut engine, "Plain", &["inbox"]);
    let urgent = import(&fakes, &mut engine, "Urgent", &["inbox", "hotfix"]);
    let mut listed: Vec<u64> = engine.morning_review().inbox_ideas.iter().map(|c| c.id).collect();
    listed.sort();
    assert_eq!(listed, [plain, urgent]);
}
