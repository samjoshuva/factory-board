//! The chat with the Orchestrator: it remembers, and it adds Cards
//! only when the founder asked.

use factory_board_engine::fakes::{Attempt, Fakes, ScriptedRun};
use factory_board_engine::ports::{AgentMessage, RunOutcome};
use factory_board_engine::{Card, CardKind, Command, Engine, Event, MessageFrom, MessageKind, Phase, Status, StatusKind};
use serde_json::json;

fn engine(fakes: &Fakes) -> Engine {
    fakes.repo.put("factory.toml", "[repo]\nbase_branch = \"main\"\n");
    fakes.store.saved.lock().unwrap().cards.push(Card {
        id: 7,
        title: "Export".into(),
        phase: Phase::inbox(),
        waiting: false,
        status: Status::Idle,
        kind: CardKind::Ticket,
        created_at: 0,
        origin: Default::default(),
    });
    let mut engine = Engine::new(fakes.ports(100)).unwrap();
    engine.dispatch(Command::ConnectFolder { folder: "/repo".into() }).unwrap();
    engine
}

fn say(engine: &mut Engine, text: &str) {
    engine.dispatch(Command::SendMessage { text: text.into(), card: None }).unwrap();
}

fn turn(fakes: &Fakes, engine: &mut Engine, calls: Vec<Attempt>, words: &str) -> Vec<Event> {
    let mut run = ScriptedRun::attempting("s", calls);
    run.messages.push(AgentMessage::Progress { text: words.into() });
    fakes.agent.scripted.lock().unwrap().push(run);
    engine.dispatch(Command::WakeOrchestrator { repo: "/repo".into() }).unwrap()
}

fn prompt(fakes: &Fakes) -> String {
    fakes.agent.requests.lock().unwrap().last().unwrap().prompt.clone()
}

fn last(engine: &Engine) -> String {
    engine.orchestrator_messages().last().unwrap().text.clone()
}

#[test]
fn a_turn_is_told_what_both_said_before() {
    let fakes = Fakes::new();
    let mut engine = engine(&fakes);
    say(&mut engine, "Which card is first?");
    turn(&fakes, &mut engine, vec![], "I would start card 7. Shall I?");
    say(&mut engine, "Yes, do that");
    turn(&fakes, &mut engine, vec![], "Done.");
    let told = prompt(&fakes);
    assert!(told.contains("Which card is first?") && told.contains("I would start card 7. Shall I?") && told.contains("Yes, do that"));
}

#[test]
fn a_message_is_dealt_with_once_unless_it_is_kept_and_a_kept_one_can_be_dropped() {
    let fakes = Fakes::new();
    let mut engine = engine(&fakes);
    say(&mut engine, "Add a login card");
    turn(&fakes, &mut engine, vec![Attempt::board("read_board", json!({}))], "Added.");
    turn(&fakes, &mut engine, vec![Attempt::board("read_board", json!({}))], "Nothing to do.");
    assert!(!prompt(&fakes).contains("Add a login card"));

    say(&mut engine, "From now on do small cards first");
    turn(&fakes, &mut engine, vec![Attempt::board("keep_instruction", json!({}))], "Kept.");
    turn(&fakes, &mut engine, vec![Attempt::board("read_board", json!({}))], "Nothing to do.");
    assert!(prompt(&fakes).contains("From now on do small cards first"));

    let kept = engine.orchestrator_messages().into_iter().find(|m| m.kind == MessageKind::Instruction).unwrap();
    engine.dispatch(Command::DropInstruction { message: kept.id }).unwrap();
    turn(&fakes, &mut engine, vec![Attempt::board("read_board", json!({}))], "Nothing to do.");
    assert!(!prompt(&fakes).contains("From now on do small cards first"));
}

#[test]
fn it_adds_a_card_as_an_idea_with_its_criteria_when_asked() {
    let fakes = Fakes::new();
    let mut engine = engine(&fakes);
    say(&mut engine, "Add a card for CSV export");
    let add = Attempt::board("add_card", json!({"title": "CSV export", "text": "For the accountant.", "criteria": ["The file has a row per invoice"]}));
    let events = turn(&fakes, &mut engine, vec![add], "Added.");

    let card = engine.state().cards.iter().find(|c| c.title == "CSV export").expect("the card");
    assert_eq!(card.kind, CardKind::Idea);
    let body = &engine.state().github.issues[&card.id].body;
    assert!(body.starts_with("For the accountant.") && body.contains("1. The file has a row per invoice"));
    assert!(events.iter().any(|e| matches!(e, Event::RunProgress { text, .. } if text == "Adding a card: CSV export")));
}

#[test]
fn it_adds_nothing_the_founder_did_not_ask_for() {
    let fakes = Fakes::new();
    let mut engine = engine(&fakes);
    turn(&fakes, &mut engine, vec![Attempt::board("add_card", json!({"title": "Mine"})), Attempt::board("keep_instruction", json!({}))], "");
    assert_eq!(engine.state().cards.len(), 1);
    assert_eq!(engine.state().orchestrator.refused.len(), 2);
}

#[test]
fn a_message_about_a_card_names_it_and_one_that_is_gone_is_refused() {
    let fakes = Fakes::new();
    let mut engine = engine(&fakes);
    engine.dispatch(Command::SendMessage { text: "Is this clear?".into(), card: Some(7) }).unwrap();
    assert_eq!(engine.orchestrator_messages()[0].card, Some(7));
    turn(&fakes, &mut engine, vec![Attempt::board("read_card", json!({"card": 7}))], "Yes.");
    assert!(prompt(&fakes).contains("Card #7"));
    let events = {
        engine.dispatch(Command::SendMessage { text: "And now?".into(), card: None }).unwrap();
        turn(&fakes, &mut engine, vec![Attempt::board("read_board", json!({}))], "Same.")
    };
    assert!(events.iter().any(|e| matches!(e, Event::RunProgress { text, .. } if text == "Reading the board")));
    assert!(engine.dispatch(Command::SendMessage { text: "x".into(), card: Some(99) }).is_err());
    assert!(engine.dispatch(Command::SendMessage { text: "  ".into(), card: None }).is_err());
}

#[test]
fn a_failed_answer_keeps_the_message_and_says_why_and_a_stopped_one_says_stopped() {
    let fakes = Fakes::new();
    let mut engine = engine(&fakes);
    let mut ends = |engine: &mut Engine, outcome: RunOutcome| {
        let mut run = ScriptedRun::attempting("s", vec![]);
        run.outcome = outcome;
        fakes.agent.scripted.lock().unwrap().push(run);
        engine.dispatch(Command::WakeOrchestrator { repo: "/repo".into() }).unwrap();
    };
    say(&mut engine, "Hello");

    ends(&mut engine, RunOutcome::Failed { reason: "no network".into() });
    let status = engine.orchestrator_status();
    assert_eq!(status.state, StatusKind::Stopped);
    assert!(status.reason.unwrap().contains("no network"));
    assert!(!engine.orchestrator_wanted(), "not straight away");
    assert!(engine.state().orchestrator.wakes.iter().any(|w| w.text.contains("Hello")), "still to be answered");

    ends(&mut engine, RunOutcome::Stopped);
    assert_eq!(last(&engine), "Stopped.");
    assert_eq!(engine.orchestrator_messages().last().unwrap().from, MessageFrom::Orchestrator);
    assert!(!engine.orchestrator_wanted());
}
