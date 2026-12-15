//! Review fixes for the Orchestrator, through the engine interface: failed turns keep what the
//! founder said, sync wakes it, held-back Cards wait, and a
//! Later Card is only refused to the Orchestrator.

use factory_board_engine::fakes::{Attempt, Fakes, ScriptedRun};
use factory_board_engine::ports::RunOutcome;
use factory_board_engine::{Card, CardKind, Command, Engine, IssueState, Phase, Plan, PlanState, ProofKind, Status, TimelineKind};
use serde_json::json;

const BODY: &str = "Export the board.\n\n## Acceptance criteria\n\n1. Export writes a file\n";

fn ready_card(fakes: &Fakes, id: u64) {
    let mut state = fakes.store.saved.lock().unwrap();
    state.cards.push(Card {
        id,
        title: format!("card {id}"),
        phase: Phase::new("Building"),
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
            summary: "Write the export module".into(),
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

fn engine_on(fakes: &Fakes) -> Engine {
    fakes.repo.put("factory.toml", "[repo]\nbase_branch = \"main\"\n\n[limits]\nconcurrency = 3\n");
    let mut engine = Engine::new(fakes.ports(100)).unwrap();
    engine.dispatch(Command::SetOrchestrator { repo: "/repo".into(), enabled: true }).unwrap();
    engine
}

fn turn(fakes: &Fakes, engine: &mut Engine, calls: Vec<Attempt>) {
    fakes.agent.scripted.lock().unwrap().push(ScriptedRun::attempting("o", calls));
    engine.dispatch(Command::WakeOrchestrator { repo: "/repo".into() }).unwrap();
}

fn last_prompt(fakes: &Fakes) -> String {
    fakes.agent.requests.lock().unwrap().last().unwrap().prompt.clone()
}

fn read_board() -> Attempt {
    Attempt::board("read_board", json!({}))
}

#[test]
fn a_failed_turn_keeps_what_the_founder_said_for_the_next_one() {
    let fakes = Fakes::new();
    ready_card(&fakes, 1);
    let mut engine = engine_on(&fakes);
    turn(&fakes, &mut engine, vec![read_board()]);
    engine.dispatch(Command::AddComment { card: 1, text: "Do the login work first".into() }).unwrap();

    let mut failing = ScriptedRun::attempting("o", vec![read_board()]);
    failing.outcome = RunOutcome::Failed { reason: "network".into() };
    fakes.agent.scripted.lock().unwrap().push(failing);
    engine.dispatch(Command::WakeOrchestrator { repo: "/repo".into() }).unwrap();

    assert!(engine.state().orchestrator.failure.is_some());
    // Stopped, but the founder can wake it by hand: that is what the failure tells them to do.
    assert!(engine.orchestrator_status().can_wake);
    // It does not wake itself again and again against a failing agent.
    assert!(!engine.orchestrator_wanted());
    turn(&fakes, &mut engine, vec![read_board()]);
    assert!(last_prompt(&fakes).contains("Do the login work first"));
}

fn connected(fakes: &Fakes) -> Engine {
    let mut engine = engine_on(fakes);
    engine.dispatch(Command::ConnectRepo { repo: "me/app".into() }).unwrap();
    engine
}

#[test]
fn a_new_inbox_ticket_from_sync_wakes_it_once() {
    let fakes = Fakes::new();
    let mut engine = connected(&fakes);
    turn(&fakes, &mut engine, vec![read_board()]);
    assert!(!engine.orchestrator_wanted());

    fakes.github.file_issue("Add export", BODY, &["inbox"]);
    engine.dispatch(Command::Sync).unwrap();
    engine.dispatch(Command::Sync).unwrap();

    assert!(engine.orchestrator_wanted());
    assert_eq!(engine.state().orchestrator.wakes.len(), 1);
    turn(&fakes, &mut engine, vec![read_board()]);
    assert!(last_prompt(&fakes).contains("Add export"));
}

#[test]
fn a_card_whose_blocker_closes_wakes_it() {
    let fakes = Fakes::new();
    let blocker = fakes.github.file_issue("First", BODY, &["inbox"]);
    let blocked = fakes.github.file_issue("Second", BODY, &["inbox"]);
    fakes.github.block(blocked, blocker);
    let mut engine = connected(&fakes);
    engine.dispatch(Command::Sync).unwrap();
    turn(&fakes, &mut engine, vec![read_board()]);
    assert!(!engine.orchestrator_wanted());

    fakes.github.set_issue_state(blocker, IssueState::Closed);
    engine.dispatch(Command::Sync).unwrap();

    assert!(engine.orchestrator_wanted());
    turn(&fakes, &mut engine, vec![read_board()]);
    assert!(last_prompt(&fakes).contains(&format!("#{blocked}")));
}

#[test]
fn a_card_held_back_behind_a_running_card_is_not_started_until_that_one_finishes() {
    let fakes = Fakes::new();
    ready_card(&fakes, 1);
    ready_card(&fakes, 2);
    let mut engine = engine_on(&fakes);
    turn(
        &fakes,
        &mut engine,
        vec![
            Attempt::board("start_worker", json!({"card": 1, "brief": "Go."})),
            Attempt::board("hold_back", json!({"card": 2, "behind": 1, "reason": "same files"})),
            Attempt::board("start_worker", json!({"card": 2, "brief": "Go.", "reason": "none"})),
        ],
    );

    let replies = fakes.agent.replies();
    assert!(replies[2].is_error, "{replies:?}");
    assert!(replies[2].text.contains("held back"), "{}", replies[2].text);
    assert!(engine.timeline(2).iter().any(|e| matches!(e.kind, TimelineKind::ToolRefused { .. }) && e.text.contains("held back")));
}

#[test]
fn a_founder_can_run_a_later_card_but_the_orchestrator_cannot_start_it() {
    let fakes = Fakes::new();
    ready_card(&fakes, 1);
    let mut engine = engine_on(&fakes);
    engine.dispatch(Command::SetLater { card: 1, later: true }).unwrap();

    turn(&fakes, &mut engine, vec![Attempt::board("start_worker", json!({"card": 1, "brief": "Go."}))]);
    assert!(fakes.agent.replies()[0].is_error);

    assert!(engine.start_build(1, "/repo", None, false).is_ok());
}
