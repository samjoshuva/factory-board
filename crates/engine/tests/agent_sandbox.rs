//! Agent runs in a Docker Sandbox (ADR 0012): the project file asks for it, and only runs that
//! write go into one. Through `dispatch`, with the fakes.

use factory_board_engine::fakes::{Fakes, ScriptedRun};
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
            phase: Phase::new("Building"),
            waiting: true,
            status: Status::Idle,
            kind: CardKind::Ticket,
            created_at: 0,
        });
        state.plans.insert(
            CARD,
            Plan {
                summary: "Fix it".into(),
                proof_kinds: vec![],
                criteria: Default::default(),
                split: Default::default(),
                pr_group: vec![],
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
    engine.dispatch(Command::MoveCard { card: CARD, to: Phase::new("Proving"), by: Mover::Agent }).unwrap();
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
