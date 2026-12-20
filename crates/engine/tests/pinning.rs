//! A Card keeps the version of its Blueprint it started with. Editing the file does not disturb work
//! in progress; a person moves the Card to the new version when they choose.

use factory_board_engine::fakes::{Fakes, ScriptedRun};
use factory_board_engine::{Command, CriterionPlan, Engine, Phase, PlanDraft, ProofKind};

const REPO: &str = "/repo";
const FACTORY_TOML: &str = "[repo]\nbase_branch = \"main\"\n\n[[checks]]\nname = \"tests\"\ncommand = \"cargo test\"\n";

/// A `software` blueprint; the second phase is called `build`, and `extra` is more TOML.
fn file(build: &str, extra: &str) -> String {
    format!(
        r#"version = 1
default = "software"

[blueprints.software]

[[blueprints.software.phases]]
name = "Planning"
step = "agent"
wait = true

[[blueprints.software.phases]]
name = "{build}"
step = "agent"

[[blueprints.software.phases]]
name = "Proving"
step = "checks"
project_checks = true
on_fail = {{ back_to = "{build}" }}

[[blueprints.software.phases]]
name = "Review"
step = "approval"

[[blueprints.software.phases]]
name = "Merge"
step = "deliver"
pull_request = true
{extra}"#
    )
}

const BUG_FLOW: &str = r#"
[blueprints.bugs]
labels = ["bug"]

[[blueprints.bugs.phases]]
name = "Fixing"
step = "agent"

[[blueprints.bugs.phases]]
name = "Check"
step = "checks"
project_checks = true

[[blueprints.bugs.phases]]
name = "Sign off"
step = "approval"

[[blueprints.bugs.phases]]
name = "Ship"
step = "deliver"
pull_request = true
"#;

fn board(text: &str) -> (Fakes, Engine) {
    let fakes = Fakes::new();
    fakes.repo.put("factory.toml", FACTORY_TOML);
    fakes.repo.put("blueprint.toml", text);
    let mut engine = Engine::new(fakes.ports(100)).unwrap();
    engine.dispatch(Command::ConnectRepo { repo: "me/app".into() }).unwrap();
    fakes.github.file_issue("Export", "Export.\n\n## Acceptance criteria\n\n1. Writes a file\n", &["inbox"]);
    engine.dispatch(Command::Sync).unwrap();
    // Name the project folder, as the app's commands do, so the file is read before cards are placed.
    edit_file(&fakes, &mut engine, text);
    (fakes, engine)
}

/// Promote card 1 and draft its plan, so it sits in the plan phase.
fn start(fakes: &Fakes, engine: &mut Engine) {
    engine.dispatch(Command::PromoteToTicket { card: 1, criteria: vec![] }).unwrap();
    fakes.agent.scripted.lock().unwrap().push(ScriptedRun::planning(
        "plan",
        PlanDraft {
            summary: "Write it".into(),
            criteria: vec![CriterionPlan { number: 1, proof: ProofKind::None, recipe: None, page: None }],
            ..Default::default()
        },
    ));
    engine.dispatch(Command::PlanCard { card: 1, repo: REPO.into() }).unwrap();
}

fn edit_file(fakes: &Fakes, engine: &mut Engine, text: &str) {
    let previous = fakes.repo.get("blueprint.toml");
    engine.dispatch(Command::SaveBlueprint { repo: REPO.into(), text: text.into(), previous }).unwrap();
}

fn phase(engine: &Engine) -> String {
    engine.placement(1).unwrap().phase
}

#[test]
fn a_started_card_follows_the_version_it_started_with_when_a_phase_is_renamed() {
    let (fakes, mut engine) = board(&file("Building", ""));
    start(&fakes, &mut engine);
    edit_file(&fakes, &mut engine, &file("Making", ""));
    engine.dispatch(Command::ApprovePlan { card: 1 }).unwrap();
    assert_eq!(phase(&engine), "Building", "the old name, not the renamed one");
    assert!(engine.card_page(1).unwrap().blueprint_update.is_some());
}

#[test]
fn a_started_card_follows_its_version_when_its_phase_is_removed() {
    let (fakes, mut engine) = board(&file("Building", ""));
    start(&fakes, &mut engine);
    engine.dispatch(Command::ApprovePlan { card: 1 }).unwrap();
    assert_eq!(phase(&engine), "Building");
    let removed = file("Building", "").replace("name = \"Building\"\nstep = \"agent\"\n", "name = \"Other\"\nstep = \"agent\"\n").replace("back_to = \"Building\"", "back_to = \"Other\"");
    edit_file(&fakes, &mut engine, &removed);
    // Still in the old Building phase, with its old step type: it can still be sent on.
    assert_eq!(phase(&engine), "Building");
    engine
        .dispatch(Command::MoveCard { card: 1, to: Phase::new("Proving"), by: factory_board_engine::Mover::Founder })
        .unwrap();
    assert_eq!(phase(&engine), "Proving");
}

#[test]
fn a_relabelled_card_in_progress_does_not_switch_blueprint() {
    let (fakes, mut engine) = board(&file("Building", BUG_FLOW));
    start(&fakes, &mut engine);
    assert_eq!(engine.placement(1).unwrap().blueprint, "software");
    fakes.github.edit(1, |i| i.labels.push("bug".into()));
    engine.dispatch(Command::Sync).unwrap();
    engine.dispatch(Command::ApprovePlan { card: 1 }).unwrap();
    assert_eq!(engine.placement(1).unwrap().blueprint, "software");
    assert_eq!(phase(&engine), "Building");
}

#[test]
fn a_card_not_yet_started_takes_the_current_version() {
    let (fakes, mut engine) = board(&file("Building", ""));
    edit_file(&fakes, &mut engine, &file("Making", ""));
    start(&fakes, &mut engine);
    engine.dispatch(Command::ApprovePlan { card: 1 }).unwrap();
    assert_eq!(phase(&engine), "Making");
    assert!(engine.card_page(1).unwrap().blueprint_update.is_none());
}

#[test]
fn the_card_page_says_where_the_card_will_land_and_moving_takes_it_there() {
    let (fakes, mut engine) = board(&file("Building", ""));
    start(&fakes, &mut engine);
    engine.dispatch(Command::ApprovePlan { card: 1 }).unwrap();
    assert!(engine.card_page(1).unwrap().blueprint_update.is_none(), "no newer version yet");

    edit_file(&fakes, &mut engine, &file("Making", ""));
    let update = engine.card_page(1).unwrap().blueprint_update.expect("a newer version exists");
    assert_eq!(update.blueprint, "software");
    assert_eq!(update.lands_in, Phase::new("Making"), "its renamed phase has the same step type and place");

    engine.dispatch(Command::UseCurrentBlueprint { card: 1 }).unwrap();
    assert_eq!(phase(&engine), "Making");
    assert!(engine.placement(1).unwrap().waiting, "still queued to start");
    assert!(engine.card_page(1).unwrap().blueprint_update.is_none());
    engine.dispatch(Command::Sync).unwrap();
    assert_eq!(phase(&engine), "Making");
}

#[test]
fn a_card_with_a_phase_the_new_version_lacks_lands_in_a_phase_of_the_same_kind() {
    let (fakes, mut engine) = board(&file("Building", ""));
    start(&fakes, &mut engine);
    engine.dispatch(Command::ApprovePlan { card: 1 }).unwrap();
    // Building is gone; a different agent phase takes its place in the list.
    let text = file("Building", "").replacen("name = \"Building\"", "name = \"Writing\"", 1).replace("back_to = \"Building\"", "back_to = \"Writing\"");
    edit_file(&fakes, &mut engine, &text);
    assert_eq!(engine.card_page(1).unwrap().blueprint_update.unwrap().lands_in, Phase::new("Writing"));
}

#[test]
fn an_older_version_can_never_loosen_the_safety_floor() {
    let (fakes, mut engine) = board(&file("Building", ""));
    start(&fakes, &mut engine);
    engine.dispatch(Command::ApprovePlan { card: 1 }).unwrap();
    drop(engine);

    // A kept version that delivers without a person saying so is not honoured when the board loads.
    let mut saved = fakes.store.saved.lock().unwrap().clone();
    let pinned = saved.placements.get_mut(&1).unwrap().pinned.as_mut().expect("the card kept its version");
    pinned.phases.retain(|p| p.name != "Review");
    *fakes.store.saved.lock().unwrap() = saved;

    let mut engine = Engine::new(fakes.ports(100)).unwrap();
    engine.dispatch(Command::Sync).unwrap();
    let kept = engine.placement(1).unwrap().pinned.unwrap();
    assert!(kept.phases.iter().any(|p| p.name == "Review"), "a delivery still waits for an approval");
}
