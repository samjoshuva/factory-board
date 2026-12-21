//! What a step is comes from where it stands, not from its name: a Blueprint that names its steps
//! differently behaves like the built-in one.

use factory_board_engine::fakes::{Attempt, Fakes, ScriptedRun};
use factory_board_engine::blueprint::StepType;
use factory_board_engine::{
    Command, CriterionPlan, Engine, Event, Mover, Phase, PlanDraft, ProofKind, Status, TimelineKind,
};

const FACTORY_TOML: &str = r#"
[repo]
base_branch = "main"

[[checks]]
name = "tests"
command = "cargo test"

[limits]
cost_usd_per_card = 5.0
concurrency = 2
retries = 1
"#;

/// The built-in shape with every step renamed.
const RENAMED: &str = r#"
version = 2

[blueprints.software]
deliver = "pull request"

[[blueprints.software.steps]]
name = "Think"
do = "Plan small."
approve = true

[[blueprints.software.steps]]
name = "Make"
do = "Ship small."
"#;

const REPO: &str = "/repo";

fn renamed_board() -> (Fakes, Engine) {
    let fakes = Fakes::new();
    fakes.repo.put("factory.toml", FACTORY_TOML);
    fakes.repo.put("blueprint.toml", RENAMED);
    let mut engine = Engine::new(fakes.ports(100)).unwrap();
    engine.dispatch(Command::ConnectRepo { repo: "me/app".into() }).unwrap();
    fakes.github.file_issue("Export", "Export the board.\n\n## Acceptance criteria\n\n1. Writes a file\n", &["inbox"]);
    engine.dispatch(Command::Sync).unwrap();
    engine.dispatch(Command::PromoteToTicket { card: 1, criteria: vec![] }).unwrap();
    (fakes, engine)
}

fn plan(engine: &mut Engine, fakes: &Fakes) {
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

fn prompts(fakes: &Fakes) -> Vec<String> {
    fakes.agent.requests.lock().unwrap().iter().map(|r| r.prompt.clone()).collect()
}

fn where_is(engine: &Engine) -> (Phase, String, Option<StepType>) {
    let p = engine.placement(1).unwrap();
    (engine.state().cards[0].phase.clone(), p.phase, p.step)
}

#[test]
fn a_run_takes_its_goal_from_the_agent_phase_whatever_it_is_called() {
    let (fakes, mut engine) = renamed_board();
    plan(&mut engine, &fakes);
    engine.dispatch(Command::ApprovePlan { card: 1 }).unwrap();
    fakes.agent.scripted.lock().unwrap().push(ScriptedRun::clean("build", &["Built"], 0.1, 3));
    engine.dispatch(Command::StartRun { card: 1, repo: REPO.into(), prompt: None }).unwrap();

    let prompts = prompts(&fakes);
    assert!(prompts[0].contains("Plan small."), "{}", prompts[0]);
    assert!(prompts[1].contains("Ship small."), "{}", prompts[1]);
    assert_eq!(where_is(&engine), (Phase::new("Make"), "Make".into(), Some(StepType::Agent)));
}

#[test]
fn a_planning_run_in_a_renamed_phase_still_cannot_edit_anything() {
    let (fakes, mut engine) = renamed_board();
    fakes.agent.scripted.lock().unwrap().push(ScriptedRun::attempting(
        "p",
        vec![
            Attempt::tool("Write", serde_json::json!({ "file_path": "src/lib.rs" })),
            Attempt::bash("git push"),
            Attempt::tool("Read", serde_json::json!({ "file_path": "src/lib.rs" })),
        ],
    ));
    let events = engine.dispatch(Command::PlanCard { card: 1, repo: REPO.into() }).unwrap();
    let progress = events.iter().filter(|e| matches!(e, Event::RunProgress { .. })).count();
    assert_eq!(progress, 1);
}

#[test]
fn a_failed_proof_returns_the_card_to_the_agent_phase_and_the_retry_limit_stops_it() {
    let (fakes, mut engine) = renamed_board();
    plan(&mut engine, &fakes);
    engine.dispatch(Command::ApprovePlan { card: 1 }).unwrap();
    fakes.agent.scripted.lock().unwrap().push(ScriptedRun::clean("build", &["Built"], 0.1, 3));
    engine.dispatch(Command::StartRun { card: 1, repo: REPO.into(), prompt: None }).unwrap();
    engine.dispatch(Command::MoveCard { card: 1, to: Phase::new("Checks"), by: Mover::Agent }).unwrap();
    assert_eq!(where_is(&engine), (Phase::new("Checks"), "Checks".into(), Some(StepType::Checks)));
    fakes.worktrees.script_check("cargo test", false, "FAILED");

    engine.dispatch(Command::RunProving { card: 1, repo: REPO.into() }).unwrap();
    assert_eq!(where_is(&engine), (Phase::new("Make"), "Make".into(), Some(StepType::Agent)));

    // The Project allows one retry; the second failure stops the card and asks.
    engine.dispatch(Command::MoveCard { card: 1, to: Phase::new("Checks"), by: Mover::Agent }).unwrap();
    engine.dispatch(Command::RunProving { card: 1, repo: REPO.into() }).unwrap();
    assert_eq!(engine.state().cards[0].status, Status::NeedsYou);
    assert_eq!(engine.state().cards[0].phase, Phase::new("Checks"));
}

#[test]
fn the_orchestrator_builds_and_proves_in_renamed_phases_and_stops_at_the_approval_step() {
    let (fakes, mut engine) = renamed_board();
    plan(&mut engine, &fakes);
    engine.dispatch(Command::ApprovePlan { card: 1 }).unwrap();
    engine.dispatch(Command::SetOrchestrator { repo: REPO.into(), enabled: true }).unwrap();
    let turn = |calls: Vec<Attempt>| fakes.agent.scripted.lock().unwrap().push(ScriptedRun::attempting("orch", calls));
    turn(vec![Attempt::board("start_worker", serde_json::json!({"card": 1, "brief": "Build it."}))]);
    fakes.agent.scripted.lock().unwrap().push(ScriptedRun::clean("build", &["Built"], 0.1, 3));
    turn(vec![Attempt::board("run_proving", serde_json::json!({"card": 1}))]);
    turn(vec![Attempt::board("read_board", serde_json::json!({}))]);

    for _ in 0..4 {
        if engine.dispatch(Command::WakeOrchestrator { repo: REPO.into() }).is_err() || !engine.orchestrator_wanted() {
            break;
        }
    }

    // It built and proved the card, and left the approval step to the founder.
    assert_eq!(where_is(&engine), (Phase::new("Checks"), "Checks".into(), Some(StepType::Checks)));
    assert!(!engine.timeline(1).iter().any(|e| matches!(&e.kind, TimelineKind::Moved { to, .. } if *to == "Review")));
}

#[test]
fn a_blocked_card_is_not_started_in_a_renamed_blueprint() {
    let (fakes, mut engine) = renamed_board();
    plan(&mut engine, &fakes);
    engine.dispatch(Command::ApprovePlan { card: 1 }).unwrap();
    fakes.github.block(1, 40);
    engine.dispatch(Command::Sync).unwrap();
    let before = prompts(&fakes).len();
    engine.dispatch(Command::SetOrchestrator { repo: REPO.into(), enabled: true }).unwrap();
    let calls = vec![Attempt::board("start_worker", serde_json::json!({"card": 1, "brief": "Build it."}))];
    fakes.agent.scripted.lock().unwrap().push(ScriptedRun::attempting("orch", calls));

    engine.dispatch(Command::WakeOrchestrator { repo: REPO.into() }).unwrap();

    assert_eq!(prompts(&fakes).len(), before + 1, "only the Orchestrator's own turn ran");
    let waiting = &engine.state().cards[0];
    assert_eq!((waiting.phase.as_str(), waiting.waiting), ("Make", true));
}
