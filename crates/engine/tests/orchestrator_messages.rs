//! What the Orchestrator is told, what it is told is stuck, and its replies.

use factory_board_engine::fakes::{Attempt, Fakes, ScriptedRun};
use factory_board_engine::{
    Actor, Card, CardKind, Command, Engine, Event, MessageFrom, MessageKind, Phase, Status, TimelineKind,
};
use serde_json::json;

fn card(fakes: &Fakes, id: u64, status: Status) {
    let mut state = fakes.store.saved.lock().unwrap();
    state.cards.push(Card {
        id,
        title: format!("card {id}"),
        phase: Phase::new("Build"),
        waiting: false,
        status,
        kind: CardKind::Ticket,
        created_at: 0,
        origin: Default::default(),
    });
}

fn engine_on(fakes: &Fakes) -> Engine {
    fakes.repo.put("factory.toml", "[repo]\nbase_branch = \"main\"\n");
    let mut engine = Engine::new(fakes.ports(100)).unwrap();
    engine.dispatch(Command::ConnectFolder { folder: "/repo".into() }).unwrap();
    engine
}

fn turn(fakes: &Fakes, engine: &mut Engine, calls: Vec<Attempt>) {
    fakes.agent.scripted.lock().unwrap().push(ScriptedRun::attempting("s", calls));
    engine.dispatch(Command::WakeOrchestrator { repo: "/repo".into() }).unwrap();
}

fn last_prompt(fakes: &Fakes) -> String {
    fakes.agent.requests.lock().unwrap().last().unwrap().prompt.clone()
}

/// Instructions were once a file for each Blueprint.
#[test]
fn instructions_from_files_are_kept_as_standing_ones_once() {
    let fakes = Fakes::new();
    fakes.store.saved.lock().unwrap().blueprint_instructions =
        [("build".to_string(), "Ask before touching billing.\n".to_string()), ("empty".to_string(), " ".to_string())].into();
    let mut engine = engine_on(&fakes);
    for _ in 0..2 {
        turn(&fakes, &mut engine, vec![Attempt::board("read_board", json!({}))]);
        assert!(last_prompt(&fakes).contains("Ask before touching billing."));
    }

    let engine = Engine::new(fakes.ports(200)).unwrap();
    let said = engine.orchestrator_messages();
    assert_eq!(said.len(), 1);
    assert!(said[0].from == MessageFrom::Founder && said[0].kind == MessageKind::Instruction && said[0].text.contains("\"build\""));
}

#[test]
fn the_board_it_reads_says_why_each_stopped_card_is_stuck() {
    let fakes = Fakes::new();
    card(&fakes, 1, Status::Failed);
    card(&fakes, 2, Status::Idle);
    card(&fakes, 3, Status::NeedsYou);
    card(&fakes, 4, Status::Later);
    fakes.store.saved.lock().unwrap().timelines.entry(1).or_default().push(factory_board_engine::TimelineEntry {
        at: 5,
        kind: TimelineKind::Decision,
        text: "The Check failed: tests red".into(),
        delivered: false,
    });
    let mut engine = engine_on(&fakes);

    turn(&fakes, &mut engine, vec![Attempt::board("read_board", json!({}))]);
    let text = fakes.agent.replies().last().unwrap().text.clone();
    assert_eq!(text.matches("\"stuck\":\"").count(), 2, "{text}");
    assert!(text.contains("tests red"), "{text}");
}

#[test]
fn its_replies_are_recorded_on_the_board_and_only_it_holds_the_tools() {
    let fakes = Fakes::new();
    card(&fakes, 1, Status::Failed);
    let mut engine = engine_on(&fakes);

    turn(
        &fakes,
        &mut engine,
        vec![
            Attempt::board("read_board", json!({})),
            Attempt::board("reply_to_founder", json!({"text": "Card 1 failed its Check; I will send it back."})),
        ],
    );

    let said = engine.orchestrator_messages();
    let reply = said.iter().find(|m| m.from == MessageFrom::Orchestrator).expect("a reply");
    assert_eq!(reply.text, "Card 1 failed its Check; I will send it back.");

    let events = engine
        .dispatch(Command::ToolCall { actor: Actor::Worker { card: 1 }, tool: "reply_to_founder".into(), input: json!({"text": "x"}).to_string() })
        .unwrap();
    assert!(events.iter().any(|e| matches!(e, Event::ToolAnswered { is_error: true, .. })));
    assert_eq!(engine.orchestrator_messages().iter().filter(|m| m.from == MessageFrom::Orchestrator).count(), 1);
}

/// A turn that reads the board and ends with these words.
fn ending(fakes: &Fakes, engine: &mut Engine, words: &str, mut calls: Vec<Attempt>) {
    calls.insert(0, Attempt::board("read_board", serde_json::json!({})));
    let mut run = ScriptedRun::attempting("s", calls);
    run.messages.push(factory_board_engine::ports::AgentMessage::Progress { text: words.into() });
    fakes.agent.scripted.lock().unwrap().push(run);
    engine.dispatch(Command::WakeOrchestrator { repo: "/repo".into() }).unwrap();
}

fn replies(engine: &Engine) -> Vec<String> {
    engine.orchestrator_messages().into_iter().filter(|m| m.from == MessageFrom::Orchestrator).map(|m| m.text).collect()
}

#[test]
fn an_instruction_it_cannot_act_on_is_answered_on_the_board_with_its_closing_words() {
    let fakes = Fakes::new();
    let mut engine = engine_on(&fakes);
    engine.dispatch(Command::SendMessage { text: "Implement #5".into(), card: None }).unwrap();
    ending(&fakes, &mut engine, "#5 is an Idea. Promote it first.", vec![]);
    assert_eq!(replies(&engine), ["#5 is an Idea. Promote it first."]);

    // Its own reply is the answer: the closing words are not added to it.
    engine.dispatch(Command::SendMessage { text: "And #6".into(), card: None }).unwrap();
    let reply = Attempt::board("reply_to_founder", serde_json::json!({"text": "#6 is blocked."}));
    ending(&fakes, &mut engine, "Replied.", vec![reply]);
    assert_eq!(replies(&engine).last().unwrap(), "#6 is blocked.");
    assert_eq!(replies(&engine).len(), 2);
}

#[test]
fn a_turn_the_founder_did_not_ask_for_adds_no_message() {
    let fakes = Fakes::new();
    let news = factory_board_engine::Wake { at: 1, text: "The run on card #1 failed.".into(), founder: false, chat: false };
    fakes.store.saved.lock().unwrap().orchestrator.wakes.push(news);
    let mut engine = engine_on(&fakes);
    assert!(engine.orchestrator_wanted());
    ending(&fakes, &mut engine, "Nothing to do.", vec![]);
    assert!(replies(&engine).is_empty());
}
