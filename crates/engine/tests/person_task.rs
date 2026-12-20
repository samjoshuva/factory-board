//! A phase can be a person's task: the board lists it with what needs you and the card moves on
//! only when a person marks it done. Neither the agent nor the Orchestrator ever does.

use factory_board_engine::fakes::{Attempt, Fakes, ScriptedRun};
use factory_board_engine::blueprint::{not_runnable, parse, StepType};
use factory_board_engine::{Command, CriterionPlan, Engine, Event, Mover, Phase, PlanDraft, ProofKind, TimelineKind};

const FACTORY_TOML: &str = r#"
[repo]
base_branch = "main"

[[checks]]
name = "tests"
command = "cargo test"

[limits]
cost_usd_per_card = 5.0
concurrency = 2
"#;

const WITH_TASK: &str = r#"
version = 1
default = "software"

[blueprints.software]

[[blueprints.software.phases]]
name = "Think"
step = "agent"
wait = true

[[blueprints.software.phases]]
name = "Make"
step = "agent"

[[blueprints.software.phases]]
name = "Get it signed"
step = "task"
prompt = "Get the contract signed by legal."

[[blueprints.software.phases]]
name = "Sign off"
step = "approval"

[[blueprints.software.phases]]
name = "Ship"
step = "deliver"
pull_request = true
"#;

const REPO: &str = "/repo";

/// A card that is built and waiting in the task phase.
fn at_the_task() -> (Fakes, Engine) {
    let fakes = Fakes::new();
    fakes.repo.put("factory.toml", FACTORY_TOML);
    fakes.repo.put("blueprint.toml", WITH_TASK);
    let mut engine = Engine::new(fakes.ports(100)).unwrap();
    engine.dispatch(Command::ConnectRepo { repo: "me/app".into() }).unwrap();
    fakes.github.file_issue("Contract", "Needs a contract.\n\n## Acceptance criteria\n\n1. Signed\n", &["inbox"]);
    engine.dispatch(Command::Sync).unwrap();
    engine.dispatch(Command::PromoteToTicket { card: 1, criteria: vec![] }).unwrap();
    fakes.agent.scripted.lock().unwrap().push(ScriptedRun::planning(
        "plan",
        PlanDraft {
            summary: "Draft it".into(),
            criteria: vec![CriterionPlan { number: 1, proof: ProofKind::None, recipe: None, page: None }],
            ..Default::default()
        },
    ));
    engine.dispatch(Command::PlanCard { card: 1, repo: REPO.into() }).unwrap();
    engine.dispatch(Command::ApprovePlan { card: 1 }).unwrap();
    fakes.agent.scripted.lock().unwrap().push(ScriptedRun::clean("build", &["Built"], 0.1, 3));
    engine.dispatch(Command::StartRun { card: 1, repo: REPO.into(), prompt: None }).unwrap();
    engine.dispatch(Command::MoveCard { card: 1, to: Phase::new("Get it signed"), by: Mover::Agent }).unwrap();
    (fakes, engine)
}

fn phase(engine: &Engine) -> Phase {
    engine.state().cards[0].phase.clone()
}

#[test]
fn a_blueprint_with_a_task_phase_is_accepted_and_the_card_waits_there() {
    assert!(parse(WITH_TASK).unwrap().blueprints["software"].phases[2].step == StepType::Task);
    assert!(not_runnable(&parse(WITH_TASK).unwrap()).is_empty());
    let (_fakes, engine) = at_the_task();
    assert_eq!(phase(&engine), Phase::new("Get it signed"));
}

#[test]
fn the_task_is_listed_with_what_needs_you_and_carries_its_instructions() {
    let (_fakes, engine) = at_the_task();
    let review = engine.morning_review();
    assert!(review.needs_you.iter().any(|c| c.id == 1));
    assert_eq!(engine.kanban().need_you, 1);
    let task = engine.card_page(1).unwrap().task.unwrap();
    assert_eq!(task.phase, Phase::new("Get it signed"));
    assert_eq!(task.instructions, "Get the contract signed by legal.");
}

#[test]
fn the_agent_cannot_move_a_card_out_of_a_task() {
    let (_fakes, mut engine) = at_the_task();
    let events = engine.dispatch(Command::MoveCard { card: 1, to: Phase::new("Sign off"), by: Mover::Agent }).unwrap();
    assert!(matches!(events[0], Event::MoveRefused { .. }));
    assert_eq!(phase(&engine), Phase::new("Get it signed"));
}

#[test]
fn the_orchestrator_never_completes_a_task() {
    let (fakes, mut engine) = at_the_task();
    engine.dispatch(Command::SetOrchestrator { repo: REPO.into(), enabled: true }).unwrap();
    let card = serde_json::json!({"card": 1, "brief": "Do it.", "feedback": "Do it."});
    let calls = ["read_board", "start_worker", "run_proving", "resume_worker", "draft_plan", "open_pull_request"]
        .map(|tool| Attempt::board(tool, card.clone()))
        .to_vec();
    fakes.agent.scripted.lock().unwrap().push(ScriptedRun::attempting("orch", calls));
    engine.dispatch(Command::WakeOrchestrator { repo: REPO.into() }).unwrap();
    assert_eq!(phase(&engine), Phase::new("Get it signed"));
    assert!(engine.morning_review().needs_you.iter().any(|c| c.id == 1));
}

#[test]
fn marking_it_done_moves_the_card_on_and_records_it() {
    let (_fakes, mut engine) = at_the_task();
    engine.dispatch(Command::CompleteTask { card: 1 }).unwrap();
    assert_eq!(phase(&engine), Phase::new("Sign off"));
    assert!(engine.timeline(1).iter().any(|e| matches!(e.kind, TimelineKind::TaskDone { .. })));
    assert!(engine.card_page(1).unwrap().task.is_none());
}

#[test]
fn only_a_card_in_a_task_phase_can_be_marked_done() {
    let (_fakes, mut engine) = at_the_task();
    engine.dispatch(Command::CompleteTask { card: 1 }).unwrap();
    assert!(engine.dispatch(Command::CompleteTask { card: 1 }).is_err());
}
