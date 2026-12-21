//! The software Template plans only what needs it: a typo fix and an unclear request take different
//! routes to the same review and delivery, through the engine interface.

use factory_board_engine::fakes::{Attempt, Fakes, ScriptedRun};
use factory_board_engine::{Command, Engine, PlanDraft, ProofKind, TimelineKind};
use serde_json::json;

const REPO: &str = "/repo";
const FACTORY: &str = "[repo]\nbase_branch = \"main\"\n\n[[checks]]\nname = \"tests\"\ncommand = \"cargo test\"\n";

/// A board on the software Template, with its skills and the Orchestrator on.
fn board() -> (Fakes, Engine) {
    let fakes = Fakes::new();
    fakes.repo.put("factory.toml", FACTORY);
    fakes.agent.reviewer_finds_nothing();
    let mut engine = Engine::new(fakes.ports(100)).unwrap();
    engine.dispatch(Command::StandardSetup { repo: REPO.into(), template: "software".into() }).unwrap();
    engine.dispatch(Command::AcceptSetup { repo: REPO.into(), number: 1 }).unwrap();
    engine.dispatch(Command::SetOrchestrator { repo: REPO.into(), enabled: true }).unwrap();
    engine.dispatch(Command::ConnectRepo { repo: "me/app".into() }).unwrap();
    (fakes, engine)
}

fn ticket(engine: &mut Engine, title: &str, criterion: &str) -> u64 {
    engine.dispatch(Command::CaptureIdea { title: title.into() }).unwrap();
    let id = engine.state().cards.iter().find(|c| c.title == title).unwrap().id;
    engine.dispatch(Command::PromoteToTicket { card: id, criteria: vec![criterion.into()] }).unwrap();
    id
}

/// One Orchestrator turn making one call; `then` is what the run it asks for does.
fn call(fakes: &Fakes, engine: &mut Engine, tool: &str, args: serde_json::Value, then: Option<ScriptedRun>) -> (String, bool) {
    let before = fakes.agent.replies().len();
    {
        let mut scripted = fakes.agent.scripted.lock().unwrap();
        scripted.push(ScriptedRun::attempting("orch", vec![Attempt::board(tool, args)]));
        scripted.extend(then);
    }
    engine.dispatch(Command::WakeOrchestrator { repo: REPO.into() }).unwrap();
    let reply = &fakes.agent.replies()[before];
    (reply.text.clone(), reply.is_error)
}

fn ok(fakes: &Fakes, engine: &mut Engine, tool: &str, args: serde_json::Value, then: Option<ScriptedRun>) -> String {
    let (text, is_error) = call(fakes, engine, tool, args, then);
    assert!(!is_error, "{tool}: {text}");
    text
}

fn worker(session: &str) -> Option<ScriptedRun> {
    Some(ScriptedRun::clean(session, &["built"], 0.1, 3))
}

fn phase(engine: &Engine, id: u64) -> String {
    engine.state().cards.iter().find(|c| c.id == id).unwrap().phase.to_string()
}

/// Every place the Card has been in, in order.
fn route(engine: &Engine, id: u64) -> Vec<String> {
    let moved = engine.timeline(id).iter().filter_map(|e| match &e.kind {
        TimelineKind::Moved { to, .. } => Some(to.to_string()),
        _ => None,
    });
    ["Inbox".to_string()].into_iter().chain(moved).collect()
}

fn build_and_prove(fakes: &Fakes, engine: &mut Engine, id: u64) {
    ok(fakes, engine, "start_worker", json!({"card": id, "brief": "Build it."}), worker("build"));
    ok(fakes, engine, "run_proving", json!({ "card": id }), None);
    assert_eq!(phase(engine, id), "Checks");
}

#[test]
fn a_typo_fix_and_an_unclear_request_take_different_routes() {
    let (fakes, mut engine) = board();
    let typo = ticket(&mut engine, "Fix the typo on the export button", "The button reads Export");
    let unclear = ticket(&mut engine, "Make exporting better", "Exporting is better");
    // The Inbox has a choice, so both wait to be routed.
    assert_eq!((phase(&engine, typo).as_str(), phase(&engine, unclear).as_str()), ("Inbox", "Inbox"));

    // The typo goes straight to the build, the other is planned and asks first.
    ok(&fakes, &mut engine, "take_path", json!({"card": typo, "to": "Build", "reason": "A wording fix."}), None);
    ok(&fakes, &mut engine, "take_path", json!({"card": unclear, "to": "Plan", "reason": "Better is not defined."}), None);

    build_and_prove(&fakes, &mut engine, typo);

    let draft = PlanDraft { summary: "Open question: CSV or PDF?".into(), proof_kinds: vec![ProofKind::None], ..Default::default() };
    ok(&fakes, &mut engine, "draft_plan", json!({ "card": unclear }), Some(ScriptedRun::planning("plan", draft)));
    engine.dispatch(Command::ApprovePlan { card: unclear }).unwrap();
    assert_eq!(phase(&engine, unclear), "Build");
    build_and_prove(&fakes, &mut engine, unclear);

    for id in [typo, unclear] {
        engine.dispatch(Command::SendToReview { card: id, approve_unproved: true }).unwrap();
        assert_eq!(phase(&engine, id), "Review");
    }
    assert_eq!(route(&engine, typo), ["Inbox", "Build", "Checks", "Review"]);
    assert_eq!(route(&engine, unclear), ["Inbox", "Plan", "Build", "Checks", "Review"]);
}

#[test]
fn review_findings_go_back_to_the_build_and_are_proved_again() {
    let (fakes, mut engine) = board();
    let typo = ticket(&mut engine, "Fix the typo on the export button", "The button reads Export");
    ok(&fakes, &mut engine, "take_path", json!({"card": typo, "to": "Build", "reason": "A wording fix."}), None);
    build_and_prove(&fakes, &mut engine, typo);
    engine.dispatch(Command::SendToReview { card: typo, approve_unproved: true }).unwrap();
    engine.dispatch(Command::OpenPullRequest { card: typo, repo: REPO.into() }).unwrap();

    engine.dispatch(Command::RequestChanges { card: typo, note: "The menu says it too.".into() }).unwrap();
    assert_eq!(phase(&engine, typo), "Build");

    // The earlier run does not count as the rework.
    let (text, is_error) = call(&fakes, &mut engine, "run_proving", json!({ "card": typo }), None);
    assert!(is_error && text.contains("not been reworked"), "{text}");
    assert_eq!(phase(&engine, typo), "Build");

    ok(&fakes, &mut engine, "resume_worker", json!({"card": typo, "feedback": "Fix the menu too."}), worker("build"));
    ok(&fakes, &mut engine, "run_proving", json!({ "card": typo }), None);
    assert_eq!(phase(&engine, typo), "Checks");
}
