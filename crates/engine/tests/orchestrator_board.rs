//! The Orchestrator choosing across the whole board: order, overlap and lessons.

use factory_board_engine::fakes::{Attempt, Fakes, ScriptedRun};
use factory_board_engine::{
    Card, CardKind, Command, Engine, Phase, Plan, PlanState, ProofKind, Status,
};
use serde_json::json;

const BODY: &str = "Do it.\n\n## Acceptance criteria\n\n1. It works\n";

fn ready_card(fakes: &Fakes, id: u64) {
    let mut state = fakes.store.saved.lock().unwrap();
    state.cards.push(Card {
        id,
        title: format!("card {id}"),
        phase: Phase::new("Build"),
        waiting: true,
        status: Status::Idle,
        kind: CardKind::Ticket,
        created_at: 0,
        origin: Default::default(),
    });
    state.github.issues.entry(id).or_default().body = BODY.into();
    state.plans.insert(
        id,
        Plan {
            summary: "Plan".into(),
            proof_kinds: vec![ProofKind::None],
            criteria: Default::default(),
            split: Default::default(),
            decisions: vec![], pr_group: vec![],
            state: PlanState::Approved,
            notes: vec![],
            approved_at: Some(1),
        },
    );
    state.waiting_order.push(id);
}

fn engine_on(fakes: &Fakes, limits: &str) -> Engine {
    fakes.repo.put("factory.toml", &format!("[repo]\nbase_branch = \"main\"\n\n[limits]\n{limits}\n"));
    let mut engine = Engine::new(fakes.ports(100)).unwrap();
    engine.dispatch(Command::ConnectFolder { folder: "/repo".into() }).unwrap();
    engine
}

fn tool(name: &str, args: serde_json::Value) -> Attempt {
    Attempt::board(name, args)
}

fn start(card: u64) -> Attempt {
    tool("start_worker", json!({"card": card, "brief": "Go."}))
}

/// One Orchestrator turn making `calls`; returns the board's answers to them.
fn turn(fakes: &Fakes, engine: &mut Engine, calls: Vec<Attempt>) -> Vec<(String, bool)> {
    let before = fakes.agent.replies().len();
    fakes.agent.scripted.lock().unwrap().push(ScriptedRun::attempting("orch", calls));
    engine.dispatch(Command::WakeOrchestrator { repo: "/repo".into() }).unwrap();
    fakes.agent.replies()[before..].iter().map(|r| (r.text.clone(), r.is_error)).collect()
}

fn runs_of(fakes: &Fakes, card: u64) -> usize {
    fakes.agent.requests.lock().unwrap().iter().filter(|r| r.card == card).count()
}

#[test]
fn independent_cards_run_together_up_to_the_limit() {
    let fakes = Fakes::new();
    for id in 1..=3 {
        ready_card(&fakes, id);
    }
    let mut engine = engine_on(&fakes, "concurrency = 2");

    let answers = turn(&fakes, &mut engine, vec![start(1), start(2), start(3)]);

    assert!(!answers[0].1 && !answers[1].1, "{answers:?}");
    assert!(answers[2].1 && answers[2].0.contains("concurrency"));
    assert_eq!((runs_of(&fakes, 1), runs_of(&fakes, 2), runs_of(&fakes, 3)), (1, 1, 0));
}
