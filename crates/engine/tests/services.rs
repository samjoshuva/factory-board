//! The board makes sure what a project runs on is up before a build and before Proving, and a
//! service that is not there is never taken for bad work.

use factory_board_engine::fakes::{Fakes, ScriptedRun};
use factory_board_engine::{
    Card, Command, CriterionPlan, Engine, FailureClass, Mover, Phase, Plan, PlanState, ProofKind, ResultStatus, RunState,
    Status, TimelineKind,
};

const SERVICE: &str = "[[services]]\nname = \"postgres\"\nready = \"pg_isready -h localhost\"\nstart = \"docker start pg\"\n\n";
const REST: &str = "[[checks]]\nname = \"build\"\ncommand = \"cargo build\"\n\n[proof.behaviour]\ntest = \"cargo test {files}\"\ntest_paths = [\"tests/**\"]\n\n[limits]\nretries = 2\n";
const REFUSED: &str = "psql: error: connection to server at \"localhost\" (::1), port 5432 failed: Connection refused\n\tIs the server running on that host and accepting TCP/IP connections?";

fn engine(fakes: &Fakes, services: &str) -> Engine {
    fakes.repo.put("factory.toml", &format!("[repo]\nbase_branch = \"main\"\n\n[worktree]\nsetup = [\"createdb {{db}}\"]\n\n{services}{REST}"));
    fakes.worktrees.set_changed_files(&["tests/plan.rs"]);
    {
        let mut state = fakes.store.saved.lock().unwrap();
        state.cards.push(Card { id: 7, title: "Plan steps".into(), phase: Phase::new("Build"), waiting: true, status: Status::Idle, kind: Default::default(), created_at: 0 , origin: Default::default()});
        state.github.issues.entry(7).or_default().body = "Body\n\n## Acceptance criteria\n\n1. A step is refused\n".into();
        state.plans.insert(
            7,
            Plan {
                summary: "x".into(),
                proof_kinds: vec![ProofKind::BehaviourOrData],
                criteria: vec![CriterionPlan { number: 1, proof: ProofKind::BehaviourOrData, ..Default::default() }],
                split: vec![],
                decisions: vec![], pr_group: vec![],
                state: PlanState::Approved,
                notes: vec![],
                approved_at: Some(1),
            },
        );
    }
    fakes.agent.scripted.lock().unwrap().push(ScriptedRun::clean("s", &["built"], 0.1, 1));
    Engine::new(fakes.ports(100)).unwrap()
}

fn build(engine: &mut Engine) {
    engine.dispatch(Command::StartRun { card: 7, repo: "/repo".into(), prompt: None }).unwrap();
}

fn prove(engine: &mut Engine) -> factory_board_engine::ProvingRecord {
    engine.dispatch(Command::MoveCard { card: 7, to: Phase::new("Checks"), by: Mover::Agent }).unwrap();
    engine.dispatch(Command::RunProving { card: 7, repo: "/repo".into() }).unwrap();
    engine.card_page(7).unwrap().proving.unwrap()
}

#[test]
fn services_are_brought_up_in_the_projects_folder_before_setup_and_before_the_checks() {
    let fakes = Fakes::new();
    let mut e = engine(&fakes, SERVICE);
    build(&mut e);
    assert_eq!(fakes.worktrees.commands()[..2], ["/repo: service postgres", "/fake/worktrees/card-7: createdb factory_card_7"]);
    let before = fakes.worktrees.commands().len();
    prove(&mut e);
    assert_eq!(fakes.worktrees.commands()[before..][..2], ["/repo: service postgres", "/fake/worktrees/card-7: cargo build"]);
}

#[test]
fn the_worker_is_told_to_use_the_boards_services_and_not_its_own() {
    let fakes = Fakes::new();
    let mut e = engine(&fakes, SERVICE);
    build(&mut e);
    let prompt = fakes.agent.requests.lock().unwrap()[0].prompt.clone();
    assert!(prompt.contains("postgres (checked with `pg_isready -h localhost`)") && prompt.contains("do not start your own"), "{prompt}");
}

#[test]
fn a_service_command_sees_nothing_of_the_card_and_is_not_sandboxed() {
    let fakes = Fakes::new();
    let mut e = engine(&fakes, SERVICE);
    build(&mut e);
    let (_, env) = fakes.worktrees.full_envs().into_iter().find(|(c, _)| c == "docker start pg").unwrap();
    assert!(env.sandbox.is_none());
    assert!(env.vars.iter().all(|(k, _)| !k.starts_with("FACTORY_")), "{:?}", env.vars);
}

#[test]
fn a_service_that_will_not_start_stops_proving_with_the_reason_and_no_retry() {
    let fakes = Fakes::new();
    let mut e = engine(&fakes, SERVICE);
    build(&mut e);
    fakes.worktrees.service_down("postgres");
    let record = prove(&mut e);
    let run = &record.runs[0];
    assert_eq!(run.failure, Some(FailureClass::Environment));
    assert!(run.checks.iter().all(|c| c.status == ResultStatus::Skipped));
    assert!(run.proofs.is_empty());
    assert_eq!(record.retries_used, 0);
    let stopped = record.stopped.unwrap();
    assert!(stopped.contains("\"postgres\"") && stopped.contains("docker is not running"), "{stopped}");
    assert_eq!(e.state().cards.iter().find(|c| c.id == 7).unwrap().status, Status::NeedsYou);
    assert!(e.timeline(7).iter().any(|t| t.kind == TimelineKind::EnvironmentProblem));
}

#[test]
fn a_build_does_not_start_an_agent_when_a_service_will_not_start() {
    let fakes = Fakes::new();
    fakes.worktrees.service_down("postgres");
    let mut e = engine(&fakes, SERVICE);
    build(&mut e);
    let run = e.state().runs[&7].clone();
    assert_eq!(run.state, RunState::Failed);
    assert!(run.reason.unwrap().contains("\"postgres\""));
    assert!(fakes.agent.requests.lock().unwrap().is_empty());
}

#[test]
fn a_test_refused_a_connection_on_both_sides_is_the_environment_and_spends_no_retry() {
    let fakes = Fakes::new();
    let mut e = engine(&fakes, "");
    build(&mut e);
    fakes.worktrees.script_on_base("cargo test", false, REFUSED);
    fakes.worktrees.script_check("cargo test", false, REFUSED);
    let record = prove(&mut e);
    assert_eq!(record.runs[0].failure, Some(FailureClass::Environment));
    assert_eq!(record.retries_used, 0);
    assert!(record.stopped.unwrap().contains("[[services]]"));
}

#[test]
fn a_connection_refused_only_with_the_change_is_the_works_own_failure() {
    let fakes = Fakes::new();
    let mut e = engine(&fakes, "");
    build(&mut e);
    fakes.worktrees.script_on_base("cargo test", false, "assertion failed");
    fakes.worktrees.script_check("cargo test", false, REFUSED);
    let record = prove(&mut e);
    assert_eq!(record.runs[0].failure, Some(FailureClass::Wrong));
    assert_eq!(record.retries_used, 1);
}
