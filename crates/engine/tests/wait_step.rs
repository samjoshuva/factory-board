//! A phase can wait for something from outside. It starts no run; it ends when a person marks it
//! done or the named file appears in the Card's folder. The Orchestrator never ends it.

use factory_board_engine::fakes::{Attempt, Fakes, ScriptedRun};
use factory_board_engine::ports::card_folder;
use factory_board_engine::blueprint::{not_runnable, parse, StepType};
use factory_board_engine::{Card, Command, Engine, Event, Mover, Phase, Status, TimelineKind};

const NOTES: &str = "/books";

const WITH_WAIT: &str = r#"
version = 1
default = "books"

[blueprints.books]

[[blueprints.books.phases]]
name = "Collect"
step = "agent"

[[blueprints.books.phases]]
name = "Bank statement"
step = "wait"
prompt = "The March bank statement."
file = "statement.pdf"

[[blueprints.books.phases]]
name = "Sign off"
step = "approval"
"#;

fn at_the_wait() -> (Fakes, Engine) {
    let fakes = Fakes::new();
    fakes.folders.set_folder(NOTES, false);
    fakes.repo.put("blueprint.toml", WITH_WAIT);
    fakes.store.saved.lock().unwrap().cards.push(Card {
        id: 1,
        title: "Close March".into(),
        phase: Phase::new("Bank statement"),
        waiting: false,
        status: Status::Idle,
        kind: Default::default(),
        created_at: 0, origin: Default::default(),
    });
    let mut engine = Engine::new(fakes.ports(1)).unwrap();
    engine.dispatch(Command::ConnectFolder { folder: NOTES.into() }).unwrap();
    (fakes, engine)
}

fn phase(engine: &Engine) -> Phase {
    engine.state().cards[0].phase.clone()
}

#[test]
fn a_blueprint_with_a_wait_phase_is_accepted_and_says_what_it_waits_for() {
    assert!(parse(WITH_WAIT).unwrap().blueprints["books"].phases[1].step == StepType::Wait);
    assert!(not_runnable(&parse(WITH_WAIT).unwrap()).is_empty());
    let (_fakes, engine) = at_the_wait();
    let waiting = engine.card_page(1).unwrap().waiting_for.unwrap();
    assert_eq!(waiting.description, "The March bank statement.");
    assert_eq!(waiting.file.as_deref(), Some("statement.pdf"));
    let column = engine.kanban().columns.into_iter().find(|c| c.name == "Bank statement").unwrap();
    assert_eq!(column.waiting_for.as_deref(), Some("The March bank statement."));
}

#[test]
fn a_file_that_escapes_the_card_folder_is_refused() {
    let bad = WITH_WAIT.replace("statement.pdf", "../statement.pdf");
    let errors = parse(&bad).unwrap_err();
    assert!(errors.iter().any(|e| e.contains("file must be a name inside the Card's folder")), "{errors:?}");
}

#[test]
fn a_waiting_card_starts_no_run_and_the_agent_cannot_move_it() {
    let (fakes, mut engine) = at_the_wait();
    let events = engine.dispatch(Command::MoveCard { card: 1, to: Phase::new("Sign off"), by: Mover::Agent }).unwrap();
    assert!(matches!(events[0], Event::MoveRefused { .. }));
    assert_eq!(phase(&engine), Phase::new("Bank statement"));
    assert!(fakes.agent.scripted.lock().unwrap().is_empty());
}

#[test]
fn the_orchestrator_never_ends_a_wait() {
    let (fakes, mut engine) = at_the_wait();
    engine.dispatch(Command::SetOrchestrator { repo: NOTES.into(), enabled: true }).unwrap();
    let card = serde_json::json!({"card": 1, "brief": "Do it.", "feedback": "Do it."});
    let turn = || {
        let calls = ["read_board", "start_worker", "run_proving", "resume_worker", "draft_plan", "open_pull_request"]
            .map(|tool| Attempt::board(tool, card.clone()))
            .to_vec();
        fakes.agent.scripted.lock().unwrap().push(ScriptedRun::attempting("orch", calls));
    };
    turn();
    let _ = engine.dispatch(Command::WakeOrchestrator { repo: NOTES.into() });
    assert_eq!(phase(&engine), Phase::new("Bank statement"));
    // Even with the file there, a turn does not end it; only CheckWaits does.
    fakes.folders.add_file(&card_folder(NOTES, 1), "statement.pdf");
    turn();
    let _ = engine.dispatch(Command::WakeOrchestrator { repo: NOTES.into() });
    assert_eq!(phase(&engine), Phase::new("Bank statement"));
}

#[test]
fn a_person_marking_it_done_moves_the_card_on_and_records_it() {
    let (_fakes, mut engine) = at_the_wait();
    engine.dispatch(Command::CompleteWait { card: 1 }).unwrap();
    assert_eq!(phase(&engine), Phase::new("Sign off"));
    assert!(engine.timeline(1).iter().any(|e| matches!(&e.kind, TimelineKind::WaitEnded { file: None, .. })));
    assert!(engine.card_page(1).unwrap().waiting_for.is_none());
    assert!(engine.dispatch(Command::CompleteWait { card: 1 }).is_err());
}

#[test]
fn the_wait_ends_when_the_file_appears_in_the_cards_folder() {
    let (fakes, mut engine) = at_the_wait();
    engine.dispatch(Command::CheckWaits).unwrap();
    assert_eq!(phase(&engine), Phase::new("Bank statement"));
    fakes.folders.add_file(&card_folder("/other", 1), "statement.pdf");
    fakes.folders.add_file(&card_folder(NOTES, 1), "notes.txt");
    engine.dispatch(Command::CheckWaits).unwrap();
    assert_eq!(phase(&engine), Phase::new("Bank statement"));
    fakes.folders.add_file(&card_folder(NOTES, 1), "statement.pdf");
    let events = engine.dispatch(Command::CheckWaits).unwrap();
    assert!(events.iter().any(|e| matches!(e, Event::WaitEnded { by_file: true, .. })));
    assert_eq!(phase(&engine), Phase::new("Sign off"));
    assert!(engine.timeline(1).iter().any(|e| matches!(&e.kind, TimelineKind::WaitEnded { file: Some(f), .. } if f == "statement.pdf")));
}
