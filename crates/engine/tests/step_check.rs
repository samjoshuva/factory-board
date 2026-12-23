//! A step outside Checks has its `check` lines read as soon as its agent finishes, and is carried on until they hold.

use factory_board_engine::fakes::{Fakes, ScriptedRun};
use factory_board_engine::ports::{AgentMessage, RunOutcome};
use factory_board_engine::{Command, Engine, ItemScore, Status};

const NOTES: &str = "/notes";
const FLOW: &str = "version = 2\n\n[blueprints.letter]\n\n[[blueprints.letter.steps]]\nname = \"Reply\"\ncheck = [\"reply.txt answers the letter\"]\n";

fn scored(pass: bool, reason: &str, ask: Option<&str>) -> ScriptedRun {
    ScriptedRun {
        messages: vec![AgentMessage::Scores(vec![ItemScore { number: 1, pass, reason: reason.into(), ask: ask.map(String::from) }])],
        outcome: RunOutcome::Completed,
        attempts: vec![],
    }
}

fn started(script: Vec<ScriptedRun>) -> (Fakes, Engine, u64) {
    let fakes = Fakes::new();
    fakes.folders.set_folder(NOTES, false);
    fakes.repo.put("blueprint.toml", FLOW);
    fakes.agent.scripted.lock().unwrap().extend(script);
    let mut engine = Engine::new(fakes.ports(1)).unwrap();
    engine.dispatch(Command::ConnectFolder { folder: NOTES.into() }).unwrap();
    engine.dispatch(Command::CaptureIdea { title: "Reply to the tenant".into() }).unwrap();
    let card = engine.state().cards[0].id;
    engine.dispatch(Command::TakeOn { card }).unwrap();
    engine.dispatch(Command::RunChain { card, repo: NOTES.into(), prompt: None, resume: false }).unwrap();
    (fakes, engine, card)
}

fn work() -> ScriptedRun {
    ScriptedRun::clean("s1", &["Writing"], 0.1, 2)
}

fn here(engine: &Engine) -> (String, Status) {
    let c = &engine.state().cards[0];
    (c.phase.to_string(), c.status)
}

#[test]
fn work_that_is_not_done_is_carried_on_until_it_is() {
    let (fakes, engine, _) = started(vec![work(), scored(false, "no sign-off", None), work(), scored(true, "all there", None)]);

    assert_eq!(here(&engine), ("Review".into(), Status::Idle));
    let requests = fakes.agent.requests.lock().unwrap();
    assert_eq!(requests.len(), 4);
    assert!(requests[2].prompt.contains("no sign-off"), "{}", requests[2].prompt);
}

#[test]
fn what_only_a_person_has_is_asked_for_and_the_answer_starts_it_again() {
    let (fakes, mut engine, card) = started(vec![work(), scored(false, "The letter is not here", Some("What does the letter say?"))]);
    assert_eq!(here(&engine), ("Reply".into(), Status::NeedsYou));
    assert_eq!(engine.state().orchestrator.open_questions(card).count(), 1);

    let question = engine.state().orchestrator.questions[0].id;
    fakes.agent.scripted.lock().unwrap().extend([work(), scored(true, "answered", None)]);
    engine.dispatch(Command::AnswerQuestion { question, text: "The tap leaks".into() }).unwrap();
    engine.dispatch(Command::RunChain { card, repo: NOTES.into(), prompt: None, resume: true }).unwrap();

    assert_eq!(here(&engine), ("Review".into(), Status::Idle));
    let requests = fakes.agent.requests.lock().unwrap();
    assert!(requests.last().unwrap().prompt.contains("The founder answered: The tap leaks"), "the check is told the answer too");
}

#[test]
fn it_stops_and_asks_when_the_retry_limit_is_used() {
    let again = || scored(false, "still empty", None);
    let (_fakes, engine, _) = started(vec![work(), again(), work(), again(), work(), again()]);

    assert_eq!(here(&engine), ("Reply".into(), Status::NeedsYou));
    assert_eq!(engine.state().orchestrator.questions.len(), 1);
}

#[test]
fn a_line_left_without_an_answer_does_not_pass() {
    let silent = ScriptedRun { messages: vec![AgentMessage::Scores(vec![])], outcome: RunOutcome::Completed, attempts: vec![] };
    let (fakes, engine, _) = started(vec![work(), silent, work(), scored(true, "all there", None)]);

    assert_eq!(here(&engine).0, "Review");
    assert_eq!(fakes.agent.requests.lock().unwrap().len(), 4, "it went back once");
}
