//! The founder's instructions to the Orchestrator, asking what is stuck, and its replies.

use factory_board_engine::fakes::{Attempt, Fakes, ScriptedRun};
use factory_board_engine::{
    Actor, Card, CardKind, Command, Engine, Event, MessageFrom, Phase, Status, TimelineKind,
};
use serde_json::json;

fn card(fakes: &Fakes, id: u64, status: Status) {
    let mut state = fakes.store.saved.lock().unwrap();
    state.cards.push(Card {
        id,
        title: format!("card {id}"),
        phase: Phase::new("Building"),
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
    engine.dispatch(Command::SetOrchestrator { repo: "/repo".into(), enabled: true }).unwrap();
    engine
}

fn turn(fakes: &Fakes, engine: &mut Engine, calls: Vec<Attempt>) {
    fakes.agent.scripted.lock().unwrap().push(ScriptedRun::attempting("s", calls));
    engine.dispatch(Command::WakeOrchestrator { repo: "/repo".into() }).unwrap();
}

fn last_prompt(fakes: &Fakes) -> String {
    fakes.agent.requests.lock().unwrap().last().unwrap().prompt.clone()
}

#[test]
fn an_instruction_is_recorded_wakes_it_and_is_still_honoured_in_later_turns() {
    let fakes = Fakes::new();
    let mut engine = engine_on(&fakes);
    turn(&fakes, &mut engine, vec![Attempt::board("read_board", serde_json::json!({}))]);
    assert!(!engine.orchestrator_wanted());

    engine.dispatch(Command::SendInstruction { text: "Do the login work first".into() }).unwrap();

    assert!(engine.orchestrator_wanted());
    let said = engine.orchestrator_messages();
    assert_eq!(said.len(), 1);
    assert_eq!(said[0].from, MessageFrom::Founder);
    assert_eq!(said[0].text, "Do the login work first");

    turn(&fakes, &mut engine, vec![Attempt::board("read_board", serde_json::json!({}))]);
    assert!(last_prompt(&fakes).contains("Do the login work first"));

    // A later turn with nothing new to hear, as a fresh session would be: still told.
    turn(&fakes, &mut engine, vec![Attempt::board("read_board", serde_json::json!({}))]);
    assert!(last_prompt(&fakes).contains("Do the login work first"));
}

#[test]
fn an_instruction_given_while_it_is_off_is_kept_and_an_empty_one_is_refused() {
    let fakes = Fakes::new();
    fakes.repo.put("factory.toml", "[repo]\nbase_branch = \"main\"\n");
    let mut engine = Engine::new(fakes.ports(100)).unwrap();

    assert!(engine.dispatch(Command::SendInstruction { text: "  ".into() }).is_err());
    engine.dispatch(Command::SendInstruction { text: "Login first".into() }).unwrap();
    assert!(!engine.orchestrator_wanted());
    assert_eq!(engine.orchestrator_messages().len(), 1);

    engine.dispatch(Command::SetOrchestrator { repo: "/repo".into(), enabled: true }).unwrap();
    turn(&fakes, &mut engine, vec![Attempt::board("read_board", json!({}))]);
    assert!(last_prompt(&fakes).contains("Login first"));
}

#[test]
fn asking_what_is_stuck_returns_each_stuck_card_with_its_reason_and_records_it() {
    let fakes = Fakes::new();
    card(&fakes, 1, Status::Failed);
    card(&fakes, 2, Status::Idle);
    card(&fakes, 3, Status::NeedsYou);
    card(&fakes, 4, Status::Later);
    {
        let mut state = fakes.store.saved.lock().unwrap();
        state.timelines.entry(1).or_default().push(factory_board_engine::TimelineEntry {
            at: 5,
            kind: TimelineKind::Decision,
            text: "The Check failed: tests red".into(),
            delivered: false,
        });
    }
    let mut engine = engine_on(&fakes);

    let events = engine.dispatch(Command::AskWhatIsStuck).unwrap();

    let Some(Event::StuckReported { stuck }) = events.iter().find(|e| matches!(e, Event::StuckReported { .. })) else {
        panic!("no report in {events:?}");
    };
    let ids: Vec<u64> = stuck.iter().map(|s| s.card).collect();
    assert_eq!(ids, vec![1, 3]);
    assert!(stuck[0].reason.contains("tests red"));
    assert!(!stuck[1].reason.is_empty());
    assert_eq!(engine.stuck_cards(), *stuck);

    let said = engine.orchestrator_messages();
    assert_eq!(said.len(), 2);
    assert_eq!(said[0].from, MessageFrom::Founder);
    assert!(said[1].text.contains("#1") && said[1].text.contains("tests red") && said[1].text.contains("#3"));
}

#[test]
fn nothing_stuck_says_so() {
    let fakes = Fakes::new();
    card(&fakes, 2, Status::Idle);
    let mut engine = engine_on(&fakes);
    engine.dispatch(Command::AskWhatIsStuck).unwrap();
    assert!(engine.orchestrator_messages().last().unwrap().text.contains("Nothing is stuck"));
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
            Attempt::board("read_stuck", json!({})),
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
    engine.dispatch(Command::SendInstruction { text: "Implement #5".into() }).unwrap();
    ending(&fakes, &mut engine, "#5 is an Idea. Promote it first.", vec![]);
    assert_eq!(replies(&engine), ["#5 is an Idea. Promote it first."]);

    // Its own reply is the answer: the closing words are not added to it.
    engine.dispatch(Command::SendInstruction { text: "And #6".into() }).unwrap();
    let reply = Attempt::board("reply_to_founder", serde_json::json!({"text": "#6 is blocked."}));
    ending(&fakes, &mut engine, "Replied.", vec![reply]);
    assert_eq!(replies(&engine).last().unwrap(), "#6 is blocked.");
    assert_eq!(replies(&engine).len(), 2);
}

#[test]
fn a_turn_the_founder_did_not_ask_for_adds_no_message() {
    let fakes = Fakes::new();
    let mut engine = engine_on(&fakes);
    engine.dispatch(Command::ConnectRepo { repo: "me/app".into() }).unwrap();
    fakes.github.file_issue("Add export", "Text", &["inbox"]);
    engine.dispatch(Command::Sync).unwrap();
    assert!(engine.orchestrator_wanted());
    ending(&fakes, &mut engine, "Nothing to do.", vec![]);
    assert!(replies(&engine).is_empty());
}
