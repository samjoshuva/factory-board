//! The Orchestrator choosing across the whole board: order, overlap and lessons.

use factory_board_engine::fakes::{Attempt, Fakes, ScriptedRun};
use factory_board_engine::{
    Card, CardKind, Command, Engine, Phase, Plan, PlanState, ProofKind, Status, TimelineKind,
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
            pr_group: vec![],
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

#[test]
fn starting_out_of_the_founders_order_needs_a_reason_and_keeps_it() {
    let fakes = Fakes::new();
    ready_card(&fakes, 1);
    ready_card(&fakes, 2);
    let mut engine = engine_on(&fakes, "");

    let answers = turn(&fakes, &mut engine, vec![start(2)]);
    assert!(answers[0].1 && answers[0].0.contains("#1"), "{answers:?}");
    assert_eq!(runs_of(&fakes, 2), 0);

    let answers = turn(
        &fakes,
        &mut engine,
        vec![tool("start_worker", json!({"card": 2, "brief": "Go.", "reason": "Card 1 needs the module this builds."}))],
    );
    assert!(!answers[0].1, "{answers:?}");
    assert_eq!(runs_of(&fakes, 2), 1);
    let kept = engine.timeline(2).iter().any(|e| e.kind == TimelineKind::Decision && e.text.contains("Card 1 needs the module"));
    assert!(kept, "{:?}", engine.timeline(2));
}

#[test]
fn the_first_in_the_founders_order_starts_without_a_reason() {
    let fakes = Fakes::new();
    ready_card(&fakes, 1);
    ready_card(&fakes, 2);
    let mut engine = engine_on(&fakes, "concurrency = 2");
    let answers = turn(&fakes, &mut engine, vec![start(1), start(2)]);
    assert!(answers.iter().all(|a| !a.1), "{answers:?}");
}

#[test]
fn a_card_can_be_held_back_behind_a_running_one_with_the_reason_on_its_timeline() {
    let fakes = Fakes::new();
    ready_card(&fakes, 1);
    ready_card(&fakes, 2);
    let mut engine = engine_on(&fakes, "");

    let answers = turn(
        &fakes,
        &mut engine,
        vec![
            start(1),
            tool("hold_back", json!({"card": 2, "behind": 1, "reason": "Both edit the export module."})),
            tool("hold_back", json!({"card": 2, "behind": 2, "reason": "Itself."})),
            tool("hold_back", json!({"card": 2, "behind": 1, "reason": ""})),
        ],
    );

    assert!(!answers[0].1 && !answers[1].1, "{answers:?}");
    assert!(answers[2].1 && answers[3].1);
    let held = engine.timeline(2).iter().any(|e| e.kind == TimelineKind::Decision && e.text.contains("#1") && e.text.contains("Both edit the export module"));
    assert!(held, "{:?}", engine.timeline(2));
}

#[test]
fn its_notes_are_one_page_it_rewrites_and_is_given_in_every_turn_also_after_a_restart() {
    let fakes = Fakes::new();
    ready_card(&fakes, 1);
    let mut engine = engine_on(&fakes, "");
    let keep = |text: &str| tool("keep_notes", json!({ "notes": text }));

    let answers = turn(&fakes, &mut engine, vec![keep("Watching card 1."), keep(&"long ".repeat(1000))]);
    assert!(!answers[0].1 && answers[1].1, "{answers:?}");

    let mut engine = Engine::new(fakes.ports(200)).unwrap();
    turn(&fakes, &mut engine, vec![keep("Card 1 is settled.")]);
    turn(&fakes, &mut engine, vec![tool("read_board", json!({}))]);
    let requests = fakes.agent.requests.lock().unwrap();
    assert!(requests[1].prompt.contains("Watching card 1."), "{}", requests[1].prompt);
    assert!(requests[2].prompt.contains("Card 1 is settled.") && !requests[2].prompt.contains("Watching card 1."));
}
