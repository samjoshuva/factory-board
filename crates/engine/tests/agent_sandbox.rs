//! Agent runs in a Docker Sandbox (ADR 0012): the project file asks for it, and only runs that
//! write go into one. Through `dispatch`, with the fakes.

use factory_board_engine::fakes::{Fakes, ScriptedRun};
use factory_board_engine::ports::RunOutcome;
use factory_board_engine::{
    Card, CardKind, Command, Engine, IssueMirror, Mover, Phase, Plan, PlanState, Status, LOCAL_ID_BASE,
};

const CARD: u64 = LOCAL_ID_BASE + 1;
const BASE: &str = "[repo]\nbase_branch = \"main\"\n\n[[checks]]\nname = \"tests\"\ncommand = \"cargo test\"\n";
const DOCKER: &str = "\n[sandbox]\nagent = \"docker\"\n";

fn board(fakes: &Fakes, extra: &str) -> Engine {
    fakes.repo.put("factory.toml", &format!("{BASE}{extra}"));
    {
        let mut state = fakes.store.saved.lock().unwrap();
        state.github.local_cards.push(CARD);
        state.github.issues.insert(
            CARD,
            IssueMirror { body: "## Acceptance criteria\n1. It works\n".into(), ..Default::default() },
        );
        state.cards.push(Card {
            id: CARD,
            title: "Fix the greeting".into(),
            phase: Phase::new("Build"),
            waiting: true,
            status: Status::Idle,
            kind: CardKind::Ticket,
            created_at: 0, origin: Default::default(),
        });
        state.plans.insert(
            CARD,
            Plan {
                summary: "Fix it".into(),
                proof_kinds: vec![],
                criteria: Default::default(),
                split: Default::default(),
                decisions: vec![], pr_group: vec![],
                state: PlanState::Approved,
                notes: vec![],
                approved_at: Some(1),
            },
        );
    }
    fakes.agent.reviewer_finds_nothing();
    Engine::new(fakes.ports(100)).unwrap()
}

fn built(fakes: &Fakes, extra: &str) -> Engine {
    let mut engine = board(fakes, extra);
    fakes.agent.scripted.lock().unwrap().push(ScriptedRun::clean("s", &["Built it"], 0.1, 3));
    engine.dispatch(Command::StartRun { card: CARD, repo: "/repo".into(), prompt: None }).unwrap();
    engine
}

#[test]
fn a_run_stays_on_the_host_unless_the_project_asks_for_a_sandbox() {
    let fakes = Fakes::new();
    built(&fakes, "");
    assert!(!fakes.agent.requests.lock().unwrap()[0].sandbox);
}

#[test]
fn a_project_that_asks_gets_its_build_run_in_a_sandbox_and_reading_runs_do_not() {
    let fakes = Fakes::new();
    let mut engine = built(&fakes, DOCKER);
    engine.dispatch(Command::MoveCard { card: CARD, to: Phase::new("Checks"), by: Mover::Agent }).unwrap();
    engine.dispatch(Command::RunProving { card: CARD, repo: "/repo".into() }).unwrap();

    let requests = fakes.agent.requests.lock().unwrap();
    assert!(requests[0].sandbox, "the build run writes, so it is sandboxed");
    assert!(requests.iter().filter(|r| r.gate.read_only).all(|r| !r.sandbox));
}

#[test]
fn tearing_a_card_down_releases_its_sandbox() {
    let fakes = Fakes::new();
    let mut engine = built(&fakes, DOCKER);
    assert!(fakes.agent.released().is_empty());
    engine.dispatch(Command::TeardownRun { card: CARD, repo: "/repo".into() }).unwrap();
    assert_eq!(fakes.agent.released(), vec![CARD]);
}

#[test]
fn an_unknown_sandbox_is_refused_before_anything_runs() {
    let fakes = Fakes::new();
    let mut engine = board(&fakes, "\n[sandbox]\nagent = \"podman\"\n");
    assert!(engine.dispatch(Command::StartRun { card: CARD, repo: "/repo".into(), prompt: None }).is_err());
    assert!(fakes.agent.requests.lock().unwrap().is_empty());
}

#[test]
fn a_sandboxed_run_is_given_the_projects_setup_and_the_host_still_runs_it() {
    let setup = "\n[worktree]\nsetup = [\"npm ci\", \"createdb {db}\"]\n";
    let fakes = Fakes::new();
    built(&fakes, &format!("{DOCKER}{setup}"));
    let request = fakes.agent.requests.lock().unwrap()[0].clone();
    assert_eq!(request.setup, vec!["npm ci".to_string(), format!("createdb factory_card_{CARD}")]);
    // Checks and Proof run in the worktree on the host, so it is set up too.
    let on_host: Vec<String> = request.setup.iter().map(|c| format!("/fake/worktrees/card-L-1: {c}")).collect();
    assert_eq!(fakes.worktrees.commands(), on_host);

    let fakes = Fakes::new();
    built(&fakes, setup);
    assert!(fakes.agent.requests.lock().unwrap()[0].setup.is_empty(), "a host run has its setup already");
}

#[test]
fn a_sandbox_can_have_its_own_setup_in_place_of_the_hosts() {
    let extra = "setup = [\"npm ci\", \"echo {db}\"]\n\n[worktree]\nsetup = [\"createdb {db}\"]\n";
    let fakes = Fakes::new();
    built(&fakes, &format!("{DOCKER}{extra}"));
    let request = fakes.agent.requests.lock().unwrap()[0].clone();
    assert_eq!(request.setup, vec!["npm ci".to_string(), format!("echo factory_card_{CARD}")]);
    assert_eq!(fakes.worktrees.commands(), vec![format!("/fake/worktrees/card-L-1: createdb factory_card_{CARD}")]);

    let fakes = Fakes::new();
    built(&fakes, &format!("{DOCKER}setup = []\n\n[worktree]\nsetup = [\"createdb {{db}}\"]\n"));
    assert!(fakes.agent.requests.lock().unwrap()[0].setup.is_empty(), "an empty list runs nothing inside");
}

#[test]
fn the_runner_is_told_when_a_build_run_begins_and_ends_so_a_stop_is_not_lost() {
    let fakes = Fakes::new();
    built(&fakes, DOCKER);
    let calls = fakes.agent.calls();
    let expected = ["starting", "canary", "run", "finished"].map(|c| format!("{c} {CARD}"));
    assert_eq!(calls[..4], expected);
}

#[test]
fn a_run_stopped_before_the_agent_had_a_session_can_be_started_again() {
    let fakes = Fakes::new();
    let mut engine = board(&fakes, DOCKER);
    let stopped = ScriptedRun { messages: vec![], outcome: RunOutcome::Stopped, attempts: vec![] };
    fakes.agent.scripted.lock().unwrap().push(stopped);
    let start = || Command::StartRun { card: CARD, repo: "/repo".into(), prompt: None };
    engine.dispatch(start()).unwrap();
    assert!(!engine.card_page(CARD).unwrap().run.unwrap().resumable, "there is nothing to resume");

    fakes.agent.scripted.lock().unwrap().push(ScriptedRun::clean("s", &["Built it"], 0.1, 3));
    engine.dispatch(start()).unwrap();
    assert_eq!(fakes.agent.requests.lock().unwrap().len(), 2);
}
