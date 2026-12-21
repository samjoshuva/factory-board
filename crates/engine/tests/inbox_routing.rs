//! Where a Card enters its Blueprint when the first step has a condition, through the engine
//! interface.

use factory_board_engine::fakes::{Attempt, Fakes, ScriptedRun};
use factory_board_engine::blueprint::DEFAULT_BLUEPRINT;
use factory_board_engine::{CardKind, Command, Engine, Mover, Phase, ProofKind, TimelineKind};
use serde_json::json;

const FACTORY: &str = "[repo]\nbase_branch = \"main\"\n\n[[checks]]\nname = \"tests\"\ncommand = \"cargo test\"\n";

/// The default Blueprint where a Card may skip the plan.
fn may_skip_plan() -> String {
    DEFAULT_BLUEPRINT.replacen("approve = true", "approve = true\nwhen = \"a plan is asked for\"", 1)
}

/// A board with one Idea under `blueprint`; returns its number.
fn board(blueprint: &str, orchestrator: bool) -> (Fakes, Engine, u64) {
    let fakes = Fakes::new();
    fakes.repo.put("factory.toml", FACTORY);
    fakes.repo.put("blueprint.toml", blueprint);
    let mut engine = Engine::new(fakes.ports(100)).unwrap();
    engine.dispatch(Command::SetOrchestrator { repo: "/repo".into(), enabled: orchestrator }).unwrap();
    // Before a repo is connected a card has no issue to write criteria to.
    engine.dispatch(Command::ConnectRepo { repo: "me/app".into() }).unwrap();
    engine.dispatch(Command::CaptureIdea { title: "Export".into() }).unwrap();
    let id = engine.state().cards[0].id;
    (fakes, engine, id)
}

/// The same, with the Idea promoted to a Ticket by the founder.
fn ticket(blueprint: &str, orchestrator: bool) -> (Fakes, Engine, u64) {
    let (fakes, mut engine, id) = board(blueprint, orchestrator);
    promote(&mut engine, id);
    (fakes, engine, id)
}

fn promote(engine: &mut Engine, id: u64) {
    engine.dispatch(Command::PromoteToTicket { card: id, criteria: vec!["Export writes a file".into()] }).unwrap();
}

fn turn(fakes: &Fakes, engine: &mut Engine, calls: Vec<Attempt>) -> Vec<(String, bool)> {
    let before = fakes.agent.replies().len();
    fakes.agent.scripted.lock().unwrap().push(ScriptedRun::attempting("orch", calls));
    engine.dispatch(Command::WakeOrchestrator { repo: "/repo".into() }).unwrap();
    fakes.agent.replies()[before..].iter().map(|r| (r.text.clone(), r.is_error)).collect()
}

fn take(fakes: &Fakes, engine: &mut Engine, id: u64, to: &str, reason: &str) -> (String, bool) {
    turn(fakes, engine, vec![Attempt::board("take_path", json!({"card": id, "to": to, "reason": reason}))]).remove(0)
}

fn phase(engine: &Engine) -> String {
    engine.state().cards[0].phase.to_string()
}

fn timeline(engine: &Engine, id: u64) -> String {
    engine.timeline(id).iter().map(|e| e.text.clone()).collect::<Vec<_>>().join("\n")
}

#[test]
fn a_promoted_ticket_with_a_choice_stays_in_the_inbox_and_the_orchestrator_routes_it_with_a_reason() {
    let (fakes, mut engine, id) = ticket(&may_skip_plan(), true);
    assert_eq!(phase(&engine), "Inbox");
    assert!(engine.orchestrator_wanted());

    let answer = turn(&fakes, &mut engine, vec![Attempt::board("read_card", json!({"card": id}))]).remove(0).0;
    let card: serde_json::Value = serde_json::from_str(&answer).unwrap();
    assert_eq!(
        card["paths"],
        json!([{"to": "Plan", "when": "a plan is asked for"}, {"to": "Build", "when": null}])
    );

    let (text, is_error) = take(&fakes, &mut engine, id, "Build", "The change is spelled out.");

    assert!(!is_error, "{text}");
    assert_eq!(phase(&engine), "Build");
    assert!(engine.state().cards[0].waiting);
    let log = timeline(&engine, id);
    assert!(log.contains("Inbox to Build") && log.contains("The change is spelled out."), "{log}");

    let answers = turn(&fakes, &mut engine, vec![Attempt::board("start_worker", json!({"card": id, "brief": "Build it."}))]);
    assert!(!answers[0].1, "{answers:?}");
}

#[test]
fn a_blueprint_whose_first_step_is_always_taken_starts_there() {
    let (_, engine, _) = ticket(DEFAULT_BLUEPRINT, false);
    assert_eq!(phase(&engine), "Plan");
}

#[test]
fn an_idea_is_never_routed_by_the_orchestrator() {
    let (fakes, mut engine, id) = board(&may_skip_plan(), true);

    let (text, is_error) = take(&fakes, &mut engine, id, "Build", "Seems defined.");

    assert!(is_error && text.contains("Idea"), "{text}");
    assert_eq!(phase(&engine), "Inbox");
    assert_eq!(engine.state().cards[0].kind, CardKind::Idea);
}

#[test]
fn a_place_the_inbox_does_not_lead_to_is_refused() {
    let (fakes, mut engine, id) = ticket(&may_skip_plan(), true);

    let (text, is_error) = take(&fakes, &mut engine, id, "Checks", "Skip it all.");

    assert!(is_error && text.contains("is not a place"), "{text}");
    assert_eq!(phase(&engine), "Inbox");
}

#[test]
fn without_the_orchestrator_the_ticket_goes_to_the_first_step_whatever_its_condition() {
    let (_, engine, _) = ticket(&may_skip_plan(), false);
    assert_eq!(phase(&engine), "Plan");
}

#[test]
fn a_build_does_not_start_on_a_ticket_with_no_plan_and_no_criteria_and_the_founder_is_asked() {
    let (fakes, mut engine, id) = ticket(&may_skip_plan(), true);
    // The criteria are gone from the issue since it became a Ticket.
    engine.dispatch(Command::SetBody { card: id, body: "Export the board.".into() }).unwrap();

    let (text, is_error) = take(&fakes, &mut engine, id, "Build", "Looks defined.");

    assert!(!is_error, "{text}");
    assert_eq!(phase(&engine), "Inbox");
    let questions = engine.founder_questions();
    assert_eq!(questions.len(), 1, "{questions:?}");
    assert!(questions[0].text.contains("no plan") && questions[0].text.contains("Build"), "{}", questions[0].text);
    assert!(engine.timeline(id).iter().any(|e| matches!(e.kind, TimelineKind::QuestionAsked { .. })));
}

#[test]
fn the_plan_step_is_entered_by_choice_before_a_plan_is_drafted() {
    let (fakes, mut engine, id) = ticket(&may_skip_plan(), true);

    let (text, is_error) = turn(&fakes, &mut engine, vec![Attempt::board("draft_plan", json!({"card": id}))]).remove(0);
    assert!(is_error && text.contains("take_path"), "{text}");

    let (text, is_error) = take(&fakes, &mut engine, id, "Plan", "A plan is asked for.");
    assert!(!is_error, "{text}");
    assert_eq!(phase(&engine), "Plan");
}

#[test]
fn a_build_entry_is_not_started_as_written_before_a_path_is_chosen() {
    let (fakes, mut engine, id) = ticket(&may_skip_plan(), true);
    let (text, is_error) =
        turn(&fakes, &mut engine, vec![Attempt::board("start_worker", json!({"card": id, "brief": "Go."}))]).remove(0);
    assert!(is_error && text.contains("take_path"), "{text}");
    assert_eq!(phase(&engine), "Inbox");
}

#[test]
fn a_ticket_the_founder_put_back_in_the_inbox_is_not_routed_where_there_is_no_choice() {
    let (fakes, mut engine, id) = ticket(DEFAULT_BLUEPRINT, true);
    engine
        .dispatch(Command::MoveCard { card: id, to: Phase::new("Inbox"), by: Mover::Founder })
        .unwrap();

    let (text, is_error) = take(&fakes, &mut engine, id, "Plan", "Back again.");

    assert!(is_error && text.contains("only the founder"), "{text}");
    assert_eq!(phase(&engine), "Inbox");
}

/// A Ticket routed straight from the Inbox to Build, with its build run.
fn built_as_written(factory: &str) -> (Fakes, Engine, u64) {
    let (fakes, mut engine, id) = ticket(&may_skip_plan(), true);
    fakes.repo.put("factory.toml", factory);
    engine.dispatch(Command::SetOrchestrator { repo: "/repo".into(), enabled: false }).unwrap();
    engine.dispatch(Command::MoveCard { card: id, to: Phase::new("Build"), by: Mover::Founder }).unwrap();
    fakes.agent.scripted.lock().unwrap().push(ScriptedRun::clean("s", &["Built it"], 0.1, 3));
    engine.dispatch(Command::StartRun { card: id, repo: "/repo".into(), prompt: None }).unwrap();
    (fakes, engine, id)
}

#[test]
fn a_ticket_built_as_written_is_proved_by_the_projects_failing_first_test() {
    let recipe = format!("{FACTORY}\n[proof.behaviour]\ntest = \"cargo test --test export\"\ntest_paths = [\"tests/**\"]\n");

    let (fakes, engine, id) = built_as_written(&recipe);

    let plan = &engine.state().plans[&id];
    assert_eq!(plan.proof_kinds, vec![ProofKind::BehaviourOrData]);
    assert_eq!(plan.criteria.iter().map(|c| (c.number, c.proof)).collect::<Vec<_>>(), vec![(1, ProofKind::BehaviourOrData)]);
    // The builder is told, since there is no plan text to tell it.
    let prompt = fakes.agent.requests.lock().unwrap().last().unwrap().prompt.clone();
    assert!(prompt.contains("fails without your change") && prompt.contains("tests/**"), "{prompt}");
}

#[test]
fn a_ticket_built_as_written_asks_for_no_proof_when_the_project_has_no_test_recipe() {
    let (fakes, engine, id) = built_as_written(FACTORY);

    let plan = &engine.state().plans[&id];
    assert_eq!((plan.proof_kinds.clone(), plan.criteria.len()), (vec![ProofKind::None], 0));
    assert!(!fakes.agent.requests.lock().unwrap().last().unwrap().prompt.contains("fails without your change"));
}
