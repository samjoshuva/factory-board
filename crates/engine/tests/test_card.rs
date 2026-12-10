//! A test Card tries a Workflow end to end and delivers nothing.

use factory_board_engine::fakes::{Fakes, ScriptedRun};
use factory_board_engine::{Command, CriterionPlan, CriterionState, Engine, Event, Mover, Phase, PlanDraft, ProofKind};

const REPO: &str = "/repo";
const FACTORY_TOML: &str = "[repo]\nbase_branch = \"main\"\n\n[[checks]]\nname = \"tests\"\ncommand = \"cargo test\"\n";

fn board() -> (Fakes, Engine) {
    let fakes = Fakes::new();
    fakes.repo.put("factory.toml", FACTORY_TOML);
    let mut engine = Engine::new(fakes.ports(100)).unwrap();
    engine.dispatch(Command::ConnectRepo { repo: "me/app".into() }).unwrap();
    (fakes, engine)
}

fn start(engine: &mut Engine) -> u64 {
    let events = engine.dispatch(Command::StartTestCard { repo: REPO.into(), workflow: "software".into() }).unwrap();
    match &events[0] {
        Event::TestCardStarted { card, .. } => card.id,
        other => panic!("{other:?}"),
    }
}

fn mv(engine: &mut Engine, card: u64, to: &str) {
    engine.dispatch(Command::MoveCard { card, to: Phase::new(to), by: Mover::Founder }).unwrap();
}

#[test]
fn a_test_card_walks_every_phase_and_delivers_nothing() {
    let (fakes, mut engine) = board();
    let card = start(&mut engine);
    assert!(engine.state().test_cards.contains_key(&card));

    fakes.agent.scripted.lock().unwrap().push(ScriptedRun::planning(
        "plan",
        PlanDraft {
            summary: "Try it".into(),
            criteria: vec![CriterionPlan { number: 1, proof: ProofKind::None, recipe: None }],
            ..Default::default()
        },
    ));
    mv(&mut engine, card, "Planning");
    engine.dispatch(Command::PlanCard { card, repo: REPO.into() }).unwrap();
    engine.dispatch(Command::ApprovePlan { card }).unwrap();
    mv(&mut engine, card, "Building");
    mv(&mut engine, card, "Proving");
    engine
        .dispatch(Command::SetCriterion { card, number: 1, state: CriterionState::NotApplicable, evidence: None })
        .unwrap();
    engine.dispatch(Command::SendToReview { card, approve_unproved: true }).unwrap();

    // Delivery is skipped, and the Card ends in Done.
    let events = engine.dispatch(Command::OpenPullRequest { card, repo: REPO.into() }).unwrap();
    assert!(events.iter().any(|e| matches!(e, Event::DeliverySkipped { .. })));
    assert!(engine.state().cards.iter().find(|c| c.id == card).unwrap().phase.is_done());
    assert!(fakes.github.pushes().is_empty(), "nothing pushed");
    assert!(fakes.github.pull_requests().is_empty(), "no pull request");
    assert!(engine.state().github.outbox.is_empty());
}

#[test]
fn merging_a_test_card_before_its_approval_phase_is_refused() {
    let (_fakes, mut engine) = board();
    let card = start(&mut engine);
    mv(&mut engine, card, "Planning");
    assert!(engine.dispatch(Command::MergePullRequest { card, repo: REPO.into() }).is_err());
}

#[test]
fn a_test_card_is_left_out_of_activity_and_sends_nothing_to_github() {
    let (_fakes, mut engine) = board();
    let card = start(&mut engine);
    assert!(engine.activity().cards.iter().all(|c| c.card != card));
    assert!(engine.dispatch(Command::SetBody { card, body: "x".into() }).is_err());
    assert!(engine.dispatch(Command::AddLabel { card, label: "bug".into() }).is_err());
}

#[test]
fn removing_a_test_card_cleans_up_everything_it_created() {
    let (fakes, mut engine) = board();
    let card = start(&mut engine);
    mv(&mut engine, card, "Planning");
    engine.dispatch(Command::RemoveTestCard { card, repo: REPO.into() }).unwrap();
    assert!(engine.state().cards.iter().all(|c| c.id != card));
    assert!(engine.state().test_cards.is_empty());
    assert!(!engine.state().timelines.contains_key(&card));
    assert!(!engine.state().placements.contains_key(&card));
    assert!(fakes.worktrees.worktrees().is_empty());
}

#[test]
fn only_a_test_card_can_be_removed_this_way() {
    let (fakes, mut engine) = board();
    fakes.github.file_issue("Real", "x", &["inbox"]);
    engine.dispatch(Command::Sync).unwrap();
    assert!(engine.dispatch(Command::RemoveTestCard { card: 1, repo: REPO.into() }).is_err());
    assert_eq!(engine.state().cards.len(), 1);
}

#[test]
fn a_sync_leaves_a_test_card_alone() {
    let (fakes, mut engine) = board();
    let card = start(&mut engine);
    engine.dispatch(Command::Sync).unwrap();
    assert!(engine.state().cards.iter().any(|c| c.id == card));
    assert!(fakes.github.writes().is_empty());
}

#[test]
fn an_unknown_workflow_is_refused_with_a_fix() {
    let (_fakes, mut engine) = board();
    let err = engine.dispatch(Command::StartTestCard { repo: REPO.into(), workflow: "nope".into() }).unwrap_err();
    assert!(err.to_string().contains("Fix"));
}

const DELIVERING: &str = r#"
version = 1
default = "writing"

[workflows.writing]

[[workflows.writing.phases]]
name = "Draft"
step = "agent"

[[workflows.writing.phases]]
name = "Sign off"
step = "approval"

[[workflows.writing.phases]]
name = "Publish"
step = "deliver"
commands = ["./publish.sh draft.md"]
secrets = ["PUBLISH_TOKEN"]
"#;

#[test]
fn a_test_card_moved_to_done_runs_no_delivery_command_and_reads_no_secret() {
    let fakes = Fakes::new();
    fakes.repo.put("factory.toml", FACTORY_TOML);
    fakes.repo.put("workflow.toml", DELIVERING);
    let mut engine = Engine::new(fakes.ports(100)).unwrap();
    engine.dispatch(Command::ConnectRepo { repo: "me/app".into() }).unwrap();
    engine
        .dispatch(Command::ApproveCommands {
            repo: REPO.into(),
            workflow: "writing".into(),
            phase: "Publish".into(),
            commands: vec!["./publish.sh draft.md".into()],
        })
        .unwrap();
    engine
        .dispatch(Command::SetSecret { repo: REPO.into(), name: "PUBLISH_TOKEN".into(), value: factory_board_engine::Secret("hunter2".into()) })
        .unwrap();
    let events = engine.dispatch(Command::StartTestCard { repo: REPO.into(), workflow: "writing".into() }).unwrap();
    let Event::TestCardStarted { card, .. } = &events[0] else { panic!("{events:?}") };
    let card = card.id;
    mv(&mut engine, card, "Draft");
    mv(&mut engine, card, "Sign off");

    let events = engine.dispatch(Command::MoveCard { card, to: Phase::done(), by: Mover::Founder }).unwrap();

    assert!(events.iter().any(|e| matches!(e, Event::DeliverySkipped { .. })), "{events:?}");
    assert!(engine.state().cards.iter().find(|c| c.id == card).unwrap().phase.is_done());
    assert!(!fakes.worktrees.commands().iter().any(|c| c.contains("publish.sh")), "no delivery command ran");
    assert!(fakes.worktrees.command_envs().iter().all(|(_, e)| e.iter().all(|(k, v)| k != "PUBLISH_TOKEN" && v != "hunter2")));
}
