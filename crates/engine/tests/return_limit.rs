//! How often a Card may come back to a step, through the engine interface.

use factory_board_engine::fakes::{Attempt, Fakes, ScriptedRun};
use factory_board_engine::blueprint::DEFAULT_BLUEPRINT;
use factory_board_engine::{Card, CardKind, Command, Engine, Mover, Phase, Plan, PlanState, ProofKind, Status};
use serde_json::json;

const BODY: &str = "Export the board.\n\n## Acceptance criteria\n\n1. Export writes a file\n";
const FACTORY: &str = "[repo]\nbase_branch = \"main\"\n\n[[checks]]\nname = \"tests\"\ncommand = \"cargo test\"\n";

/// Build leads to Docs, from which the Orchestrator may send the card back or on to be checked.
fn docs_loop() -> String {
    format!("{}\n\n[[blueprints.software.steps]]\nname = \"Docs\"\nend_when = \"nothing changed\"\n", DEFAULT_BLUEPRINT.trim_end())
}

/// A board with card #7 waiting to start the build under `blueprint`, with an approved plan and
/// `retries` as its limit.
fn board(blueprint: &str, retries: u32) -> (Fakes, Engine) {
    let fakes = Fakes::new();
    fakes.repo.put("factory.toml", &format!("{FACTORY}\n[limits]\nretries = {retries}\n"));
    fakes.repo.put("blueprint.toml", blueprint);
    {
        let mut state = fakes.store.saved.lock().unwrap();
        state.cards.push(Card {
            id: 7,
            title: "Export".into(),
            phase: Phase::new("Build"),
            waiting: true,
            status: Status::Idle,
            kind: CardKind::Ticket,
            created_at: 0, origin: Default::default(),
        });
        state.github.issues.entry(7).or_default().body = BODY.into();
        state.plans.insert(
            7,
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
        state.waiting_order.push(7);
    }
    fakes.agent.reviewer_finds_nothing();
    let mut engine = Engine::new(fakes.ports(100)).unwrap();
    engine.dispatch(Command::SetOrchestrator { repo: "/repo".into(), enabled: true }).unwrap();
    (fakes, engine)
}

/// One Orchestrator turn making one call; returns the board's answer.
fn call(fakes: &Fakes, engine: &mut Engine, tool: &str, input: serde_json::Value) -> (String, bool) {
    let before = fakes.agent.replies().len();
    fakes.agent.scripted.lock().unwrap().push(ScriptedRun::attempting("orch", vec![Attempt::board(tool, input)]));
    engine.dispatch(Command::WakeOrchestrator { repo: "/repo".into() }).unwrap();
    let reply = &fakes.agent.replies()[before];
    (reply.text.clone(), reply.is_error)
}

fn ok(fakes: &Fakes, engine: &mut Engine, tool: &str, input: serde_json::Value) {
    let (text, is_error) = call(fakes, engine, tool, input);
    assert!(!is_error, "{tool}: {text}\n{}", timeline(engine));
}

fn start(fakes: &Fakes, engine: &mut Engine) {
    let turn = ScriptedRun::attempting("orch", vec![Attempt::board("start_worker", json!({"card": 7, "brief": "Do it."}))]);
    fakes.agent.scripted.lock().unwrap().extend([turn, ScriptedRun::clean("w", &["built"], 0.1, 3)]);
    let before = fakes.agent.replies().len();
    engine.dispatch(Command::WakeOrchestrator { repo: "/repo".into() }).unwrap();
    let reply = &fakes.agent.replies()[before];
    assert!(!reply.is_error, "start_worker: {}\n{}", reply.text, timeline(engine));
}

fn resume(fakes: &Fakes, engine: &mut Engine) {
    // The Worker's run keeps a session, so it is carried on rather than replaced (which has its
    // own limit).
    let turn = ScriptedRun::attempting("orch", vec![Attempt::board("resume_worker", json!({"card": 7, "feedback": "Again."}))]);
    fakes.agent.scripted.lock().unwrap().extend([turn, ScriptedRun::clean("w", &["reworked"], 0.1, 3)]);
    let before = fakes.agent.replies().len();
    engine.dispatch(Command::WakeOrchestrator { repo: "/repo".into() }).unwrap();
    let reply = &fakes.agent.replies()[before];
    assert!(!reply.is_error, "resume_worker: {}\n{}", reply.text, timeline(engine));
}

fn take(fakes: &Fakes, engine: &mut Engine, to: &str) -> (String, bool) {
    call(fakes, engine, "take_path", json!({"card": 7, "to": to, "reason": "Because."}))
}

fn phase(engine: &Engine) -> String {
    engine.state().cards[0].phase.to_string()
}

fn status(engine: &Engine) -> Status {
    engine.state().cards[0].status
}

fn timeline(engine: &Engine) -> String {
    engine.timeline(7).iter().map(|e| e.text.clone()).collect::<Vec<_>>().join("\n")
}

/// Card #7 built, in Docs with its choice to make.
fn in_docs(fakes: &Fakes, engine: &mut Engine) {
    start(fakes, engine);
    assert_eq!(phase(engine), "Docs");
    start(fakes, engine);
}

/// Back to Build, reworked, and on to Docs again, where the work is done again too.
fn round(fakes: &Fakes, engine: &mut Engine) {
    let (text, is_error) = take(fakes, engine, "Build");
    assert!(!is_error, "{text}");
    resume(fakes, engine);
    assert_eq!(phase(engine), "Docs", "{}", timeline(engine));
    start(fakes, engine);
}

#[test]
fn at_the_limit_a_card_is_not_taken_back_again_and_waits_for_the_founder() {
    let (fakes, mut engine) = board(&docs_loop(), 2);
    in_docs(&fakes, &mut engine);
    round(&fakes, &mut engine);
    round(&fakes, &mut engine);

    let (text, is_error) = take(&fakes, &mut engine, "Build");

    assert!(is_error && text.contains("come back to Build 2 time(s)"), "{text}");
    assert_eq!((phase(&engine).as_str(), status(&engine)), ("Docs", Status::NeedsYou));
    assert!(timeline(&engine).contains("come back to Build 2 time(s)"), "{}", timeline(&engine));
}

#[test]
fn the_founder_moving_the_card_starts_the_count_over() {
    let (fakes, mut engine) = board(&docs_loop(), 1);
    in_docs(&fakes, &mut engine);
    round(&fakes, &mut engine);
    assert!(take(&fakes, &mut engine, "Build").1);

    engine.dispatch(Command::MoveCard { card: 7, to: Phase::new("Build"), by: Mover::Founder }).unwrap();
    resume(&fakes, &mut engine);
    assert_eq!(phase(&engine), "Docs", "{}", timeline(&engine));
    start(&fakes, &mut engine);

    // The one return the limit allows is there to use again.
    let (text, is_error) = take(&fakes, &mut engine, "Build");
    assert!(!is_error, "{text}");
}

#[test]
fn a_failed_check_is_a_return_and_stops_the_card_at_the_limit() {
    let (fakes, mut engine) = board(DEFAULT_BLUEPRINT, 1);
    fakes.worktrees.script_check("cargo test", false, "boom");
    start(&fakes, &mut engine);
    ok(&fakes, &mut engine, "run_proving", json!({"card": 7}));
    assert_eq!(phase(&engine), "Build");
    resume(&fakes, &mut engine);

    ok(&fakes, &mut engine, "run_proving", json!({"card": 7}));

    assert_eq!((phase(&engine).as_str(), status(&engine)), ("Checks", Status::NeedsYou), "{}", timeline(&engine));
    let stopped = engine.state().proving[&7].stopped.clone().unwrap();
    assert!(stopped.contains("1") && stopped.contains("boom"), "{stopped}");
}


/// The founder sends a checked card back to Build and its run is done again.
fn rebuilt(fakes: &Fakes, engine: &mut Engine) {
    engine.dispatch(Command::MoveCard { card: 7, to: Phase::new("Build"), by: Mover::Founder }).unwrap();
    resume(fakes, engine);
}

#[test]
fn a_founders_own_move_never_meets_the_limit() {
    let (fakes, mut engine) = board(DEFAULT_BLUEPRINT, 1);
    start(&fakes, &mut engine);
    ok(&fakes, &mut engine, "run_proving", json!({"card": 7}));
    for _ in 0..3 {
        rebuilt(&fakes, &mut engine);
        ok(&fakes, &mut engine, "run_proving", json!({"card": 7}));
        assert_eq!(phase(&engine), "Checks", "{}", timeline(&engine));
        assert!(engine.state().proving[&7].stopped.is_none());
    }
}
