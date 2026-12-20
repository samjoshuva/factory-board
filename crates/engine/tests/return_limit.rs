//! How often a Card may come back to a phase, through the engine interface.

use factory_board_engine::fakes::{Attempt, Fakes, ScriptedRun};
use factory_board_engine::blueprint::DEFAULT_BLUEPRINT;
use factory_board_engine::{Card, CardKind, Command, Engine, Mover, Phase, Plan, PlanState, ProofKind, Status};
use serde_json::json;

const BODY: &str = "Export the board.\n\n## Acceptance criteria\n\n1. Export writes a file\n";
const FACTORY: &str = "[repo]\nbase_branch = \"main\"\n\n[[checks]]\nname = \"tests\"\ncommand = \"cargo test\"\n";

/// Building leads to Docs; Docs may send the Card back to Building, or on to Proving.
/// `building` is added to the Building phase.
fn docs_loop(building: &str) -> String {
    DEFAULT_BLUEPRINT
        .replace(
            "[[blueprints.software.phases]]\nname = \"Proving\"",
            "[[blueprints.software.phases]]\nname = \"Docs\"\nstep = \"agent\"\npaths = [{ to = \"Building\", when = \"the docs show a gap\" }, { to = \"Proving\" }]\n\n[[blueprints.software.phases]]\nname = \"Proving\"",
        )
        .replace("name = \"Building\"\nstep = \"agent\"", &format!("name = \"Building\"\nstep = \"agent\"\npaths = [{{ to = \"Docs\" }}]\n{building}"))
}

/// A board with card #7 waiting to start the build under `blueprint`, with an approved plan and a
/// retry limit of 2.
fn board(blueprint: &str) -> (Fakes, Engine) {
    let fakes = Fakes::new();
    fakes.repo.put("factory.toml", &format!("{FACTORY}\n[limits]\nretries = 2\n"));
    fakes.repo.put("blueprint.toml", blueprint);
    {
        let mut state = fakes.store.saved.lock().unwrap();
        state.cards.push(Card {
            id: 7,
            title: "Export".into(),
            phase: Phase::new("Building"),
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

/// Back to Building, reworked, and on to Docs again, where the work is done again too.
fn round(fakes: &Fakes, engine: &mut Engine) {
    let (text, is_error) = take(fakes, engine, "Building");
    assert!(!is_error, "{text}");
    resume(fakes, engine);
    assert_eq!(phase(engine), "Docs", "{}", timeline(engine));
    resume(fakes, engine);
}

#[test]
fn at_the_limit_a_card_is_not_taken_back_again_and_waits_for_the_founder() {
    let (fakes, mut engine) = board(&docs_loop(""));
    in_docs(&fakes, &mut engine);
    round(&fakes, &mut engine);
    round(&fakes, &mut engine);

    let (text, is_error) = take(&fakes, &mut engine, "Building");

    assert!(is_error && text.contains("come back to Building 2 time(s)"), "{text}");
    assert_eq!((phase(&engine).as_str(), status(&engine)), ("Docs", Status::NeedsYou));
    assert!(timeline(&engine).contains("come back to Building 2 time(s)"), "{}", timeline(&engine));
}

#[test]
fn a_phase_may_set_its_own_limit() {
    let (fakes, mut engine) = board(&docs_loop("max_returns = 1"));
    in_docs(&fakes, &mut engine);
    round(&fakes, &mut engine);

    let (text, is_error) = take(&fakes, &mut engine, "Building");

    assert!(is_error && text.contains("the limit is 1"), "{text}");
    assert_eq!(status(&engine), Status::NeedsYou);
}

#[test]
fn the_founder_moving_the_card_starts_the_count_over() {
    let (fakes, mut engine) = board(&docs_loop("max_returns = 1"));
    in_docs(&fakes, &mut engine);
    round(&fakes, &mut engine);
    assert!(take(&fakes, &mut engine, "Building").1);

    engine.dispatch(Command::MoveCard { card: 7, to: Phase::new("Building"), by: Mover::Founder }).unwrap();
    resume(&fakes, &mut engine);
    assert_eq!(phase(&engine), "Docs", "{}", timeline(&engine));
    resume(&fakes, &mut engine);

    // The one return the limit allows is there to use again.
    let (text, is_error) = take(&fakes, &mut engine, "Building");
    assert!(!is_error, "{text}");
}

#[test]
fn a_failed_check_is_a_return_and_stops_the_card_at_the_phase_limit() {
    let blueprint = DEFAULT_BLUEPRINT.replace("name = \"Building\"\nstep = \"agent\"", "name = \"Building\"\nstep = \"agent\"\nmax_returns = 1");
    let (fakes, mut engine) = board(&blueprint);
    fakes.worktrees.script_check("cargo test", false, "boom");
    start(&fakes, &mut engine);
    ok(&fakes, &mut engine, "run_proving", json!({"card": 7}));
    assert_eq!(phase(&engine), "Building");
    resume(&fakes, &mut engine);

    ok(&fakes, &mut engine, "run_proving", json!({"card": 7}));

    assert_eq!((phase(&engine).as_str(), status(&engine)), ("Proving", Status::NeedsYou), "{}", timeline(&engine));
    let stopped = engine.state().proving[&7].stopped.clone().unwrap();
    assert!(stopped.contains("come back to Building 1 time(s)") && stopped.contains("boom"), "{stopped}");
}

#[test]
fn going_forward_again_after_a_return_does_not_count() {
    let blueprint = DEFAULT_BLUEPRINT.replace("name = \"Proving\"\nstep = \"checks\"", "name = \"Proving\"\nstep = \"checks\"\nmax_returns = 1");
    let (fakes, mut engine) = board(&blueprint);
    fakes.worktrees.script_check("cargo test", false, "boom");
    start(&fakes, &mut engine);
    ok(&fakes, &mut engine, "run_proving", json!({"card": 7}));
    resume(&fakes, &mut engine);
    ok(&fakes, &mut engine, "run_proving", json!({"card": 7}));
    resume(&fakes, &mut engine);

    ok(&fakes, &mut engine, "run_proving", json!({"card": 7}));

    // The third failure meets the retry limit of Proving's failure route, not a limit on Proving.
    assert!(engine.state().proving[&7].stopped.clone().unwrap().contains("retry limit is 2"), "{}", timeline(&engine));
}

/// Proving leads to Polish, or to Review; Polish goes back to Proving.
fn polish_loop() -> String {
    DEFAULT_BLUEPRINT
        .replace(
            "name = \"Proving\"\nstep = \"checks\"",
            "name = \"Proving\"\nstep = \"checks\"\nmax_returns = 1\npaths = [{ to = \"Polish\", when = \"the change is risky\" }, { to = \"Review\" }]",
        )
        .replace(
            "[[blueprints.software.phases]]\nname = \"Review\"",
            "[[blueprints.software.phases]]\nname = \"Polish\"\nstep = \"agent\"\npaths = [{ to = \"Proving\" }]\n\n[[blueprints.software.phases]]\nname = \"Review\"",
        )
}

#[test]
fn a_path_back_into_checks_is_limited_when_proving_is_run_from_there() {
    let (fakes, mut engine) = board(&polish_loop());
    start(&fakes, &mut engine);
    ok(&fakes, &mut engine, "run_proving", json!({"card": 7}));
    assert!(!take(&fakes, &mut engine, "Polish").1);
    start(&fakes, &mut engine);
    ok(&fakes, &mut engine, "run_proving", json!({"card": 7}));
    assert!(!take(&fakes, &mut engine, "Polish").1, "{}", timeline(&engine));
    resume(&fakes, &mut engine);

    let (text, is_error) = call(&fakes, &mut engine, "run_proving", json!({"card": 7}));

    assert!(is_error && text.contains("come back to Proving 1 time(s)"), "{text}");
    assert_eq!((phase(&engine).as_str(), status(&engine)), ("Polish", Status::NeedsYou));
}

#[test]
fn a_build_the_founder_started_is_not_followed_back_into_checks_at_the_limit() {
    let (fakes, mut engine) = board(&polish_loop());
    start(&fakes, &mut engine);
    ok(&fakes, &mut engine, "run_proving", json!({"card": 7}));
    assert!(!take(&fakes, &mut engine, "Polish").1);
    start(&fakes, &mut engine);
    ok(&fakes, &mut engine, "run_proving", json!({"card": 7}));
    assert!(!take(&fakes, &mut engine, "Polish").1);
    resume(&fakes, &mut engine);

    assert!(engine.start_follow_up(7, "/repo").unwrap().is_none());

    assert_eq!((phase(&engine).as_str(), status(&engine)), ("Polish", Status::NeedsYou), "{}", timeline(&engine));
}

#[test]
fn a_wait_that_ends_by_itself_does_not_start_the_count_over() {
    let blueprint = DEFAULT_BLUEPRINT
        .replace(
            "[[blueprints.software.phases]]\nname = \"Proving\"",
            "[[blueprints.software.phases]]\nname = \"Export\"\nstep = \"wait\"\nfile = \"export.txt\"\n\n[[blueprints.software.phases]]\nname = \"Proving\"",
        )
        .replace("name = \"Building\"\nstep = \"agent\"", "name = \"Building\"\nstep = \"agent\"\nmax_returns = 1\npaths = [{ to = \"Export\" }]");
    let (fakes, mut engine) = board(&blueprint);
    fakes.folders.set_folder("/repo", true);
    engine.dispatch(Command::ConnectFolder { folder: "/repo".into() }).unwrap();
    fakes.folders.add_file("/repo-cards/card-7", "export.txt");
    fakes.worktrees.script_check("cargo test", false, "boom");
    start(&fakes, &mut engine);
    engine.dispatch(Command::CheckWaits).unwrap();
    ok(&fakes, &mut engine, "run_proving", json!({"card": 7}));
    resume(&fakes, &mut engine);
    engine.dispatch(Command::CheckWaits).unwrap();

    ok(&fakes, &mut engine, "run_proving", json!({"card": 7}));

    assert_eq!((phase(&engine).as_str(), status(&engine)), ("Proving", Status::NeedsYou), "{}", timeline(&engine));
}

#[test]
fn a_limit_outside_one_to_ten_is_a_problem_on_the_file() {
    let (_, engine) = board(DEFAULT_BLUEPRINT);
    let text = DEFAULT_BLUEPRINT.replace("name = \"Building\"\nstep = \"agent\"", "name = \"Building\"\nstep = \"agent\"\nmax_returns = 0");
    let problems = engine.blueprint_text_problems(&text);
    assert!(problems.iter().any(|p| p.contains("max_returns must be between 1 and 10")), "{problems:?}");
}
