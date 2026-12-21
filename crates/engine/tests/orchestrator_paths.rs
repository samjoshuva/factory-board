//! The Orchestrator choosing where a card goes: a step that may be skipped, ending early, going back, through the engine interface.

use factory_board_engine::fakes::{Attempt, Fakes, ScriptedRun};
use factory_board_engine::blueprint::DEFAULT_BLUEPRINT;
use factory_board_engine::{Actor, Card, CardKind, Command, Engine, Event, Mover, Phase, Plan, PlanState, ProofKind, Status, TimelineKind};
use serde_json::json;

const BODY: &str = "Export the board.\n\n## Acceptance criteria\n\n1. Export writes a file\n";
const FACTORY: &str = "[repo]\nbase_branch = \"main\"\n\n[[checks]]\nname = \"tests\"\ncommand = \"cargo test\"\n";
const CHOICE: &str = "when = \"the change alters what a user reads\"";

/// `text` with one more step after its last one.
fn step(text: &str, name: &str, rest: &str) -> String {
    format!("{}\n\n[[blueprints.software.steps]]\nname = \"{name}\"\n{rest}\n", text.trim_end())
}

/// The default Blueprint with a Docs step after Build.
fn with_docs(rest: &str) -> String {
    step(DEFAULT_BLUEPRINT, "Docs", rest)
}

/// A board with card #7 waiting to start the build under `blueprint`, with an approved plan.
fn board(blueprint: &str, orchestrator: bool) -> (Fakes, Engine) {
    let fakes = Fakes::new();
    fakes.repo.put("factory.toml", &format!("{FACTORY}\n[limits]\nretries = 2\n"));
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
    engine.dispatch(Command::SetOrchestrator { repo: "/repo".into(), enabled: orchestrator }).unwrap();
    (fakes, engine)
}

/// One Orchestrator turn making `calls`; returns the board's answers to them.
fn turn(fakes: &Fakes, engine: &mut Engine, calls: Vec<Attempt>) -> Vec<(String, bool)> {
    let before = fakes.agent.replies().len();
    fakes.agent.scripted.lock().unwrap().push(ScriptedRun::attempting("orch", calls));
    engine.dispatch(Command::WakeOrchestrator { repo: "/repo".into() }).unwrap();
    fakes.agent.replies()[before..].iter().map(|r| (r.text.clone(), r.is_error)).collect()
}

/// The Orchestrator starts a Worker on card #7, which builds it cleanly.
fn built(fakes: &Fakes, engine: &mut Engine) {
    let answers = turn(fakes, engine, vec![Attempt::board("start_worker", json!({"card": 7, "brief": "Build it."}))]);
    assert!(!answers[0].1, "{answers:?}");
}

fn take(fakes: &Fakes, engine: &mut Engine, to: &str, reason: &str) -> (String, bool) {
    turn(fakes, engine, vec![Attempt::board("take_path", json!({"card": 7, "to": to, "reason": reason}))]).remove(0)
}

fn phase(engine: &Engine) -> String {
    engine.state().cards[0].phase.to_string()
}

fn timeline(engine: &Engine) -> String {
    engine.timeline(7).iter().map(|e| e.text.clone()).collect::<Vec<_>>().join("\n")
}

#[test]
fn the_orchestrator_takes_a_declared_path_and_the_reason_is_on_the_timeline() {
    let (fakes, mut engine) = board(&with_docs(CHOICE), true);
    built(&fakes, &mut engine);
    assert_eq!(phase(&engine), "Build");

    let (text, is_error) = take(&fakes, &mut engine, "Docs", "The export has a new menu entry.");

    assert!(!is_error, "{text}");
    assert_eq!(phase(&engine), "Docs");
    let log = timeline(&engine);
    assert!(log.contains("Build to Docs") && log.contains("The export has a new menu entry."), "{log}");
}

/// The take_path refusal kept on the Card's timeline.
fn refusals(engine: &Engine) -> Vec<String> {
    engine
        .timeline(7)
        .iter()
        .filter(|e| matches!(&e.kind, TimelineKind::ToolRefused { by: Actor::Orchestrator, tool } if tool == "take_path"))
        .map(|e| e.text.clone())
        .collect()
}

#[test]
fn a_place_the_card_cannot_go_to_is_refused_and_recorded_even_before_the_work_is_done() {
    let (fakes, mut engine) = board(&with_docs(CHOICE), true);

    let (text, is_error) = take(&fakes, &mut engine, "Review", "Looks done.");

    assert!(is_error && text.contains("is not a place"), "{text}");
    assert_eq!(phase(&engine), "Build");
    assert!(refusals(&engine)[0].contains("is not a place"), "{:?}", refusals(&engine));
}

#[test]
fn a_declared_path_is_not_taken_before_the_work_is_done() {
    let (fakes, mut engine) = board(&with_docs(CHOICE), true);

    let (text, is_error) = take(&fakes, &mut engine, "Docs", "Docs change.");

    assert!(is_error && text.contains("not started"), "{text}");
    assert_eq!(phase(&engine), "Build");
}

/// Card #7 built and proved, in Checks.
fn proved(fakes: &Fakes, engine: &mut Engine) {
    built(fakes, engine);
    turn(fakes, engine, vec![Attempt::board("run_proving", json!({"card": 7}))]);
    assert_eq!(phase(engine), "Checks");
}

#[test]
fn the_orchestrator_does_not_send_checked_work_to_review_as_a_path() {
    let (fakes, mut engine) = board(DEFAULT_BLUEPRINT, true);
    proved(&fakes, &mut engine);

    let (text, is_error) = take(&fakes, &mut engine, "Review", "Nothing risky.");

    assert!(is_error, "{text}");
    assert_eq!(phase(&engine), "Checks");
}

#[test]
fn the_orchestrator_reads_the_paths_and_their_conditions_on_the_card() {
    let (fakes, mut engine) = board(&with_docs(CHOICE), true);
    built(&fakes, &mut engine);

    let answer = turn(&fakes, &mut engine, vec![Attempt::board("read_card", json!({"card": 7}))]).remove(0).0;

    let card: serde_json::Value = serde_json::from_str(&answer).unwrap();
    assert_eq!(
        card["paths"],
        json!([{"to": "Docs", "when": "the change alters what a user reads"}, {"to": "Checks", "when": null}])
    );
}

#[test]
fn a_finished_card_with_a_choice_wakes_the_orchestrator_and_nothing_else_moves_it() {
    let (fakes, mut engine) = board(&with_docs(CHOICE), true);
    built(&fakes, &mut engine);

    assert!(engine.orchestrator_wanted());
    assert!(engine.start_follow_up(7, "/repo").unwrap().is_none());
    let (text, is_error) = turn(&fakes, &mut engine, vec![Attempt::board("run_proving", json!({"card": 7}))]).remove(0);
    assert!(is_error && text.contains("take_path"), "{text}");
    assert_eq!(phase(&engine), "Build");
}

#[test]
fn when_no_condition_fits_it_asks_the_founder_and_the_card_stays_until_they_answer() {
    let (fakes, mut engine) = board(&with_docs(CHOICE), true);
    built(&fakes, &mut engine);

    turn(&fakes, &mut engine, vec![Attempt::board("ask_founder", json!({"card": 7, "question": "Neither fits: docs or checks?"}))]);
    let (text, is_error) = take(&fakes, &mut engine, "Docs", "Guessing.");

    assert!(is_error && text.contains("waiting for the founder"), "{text}");
    assert_eq!(phase(&engine), "Build");
    let question = engine.founder_questions()[0].id;
    engine.dispatch(Command::AnswerQuestion { question, text: "Docs.".into() }).unwrap();
    assert!(!take(&fakes, &mut engine, "Docs", "The founder said docs.").1);
    assert_eq!(phase(&engine), "Docs");
}

#[test]
fn a_failed_check_goes_back_to_be_fixed_whatever_the_orchestrator_says() {
    let (fakes, mut engine) = board(DEFAULT_BLUEPRINT, true);
    fakes.worktrees.script_check("cargo test", false, "boom");
    built(&fakes, &mut engine);

    turn(&fakes, &mut engine, vec![Attempt::board("run_proving", json!({"card": 7}))]);
    assert_eq!(phase(&engine), "Build", "{}", timeline(&engine));

    let (text, is_error) = take(&fakes, &mut engine, "Checks", "The failure is noise.");
    assert!(is_error && text.contains("sent back"), "{text}");
    assert_eq!(phase(&engine), "Build");
}

#[test]
fn a_started_card_keeps_the_paths_it_started_with() {
    let (fakes, mut engine) = board(&with_docs(CHOICE), true);
    built(&fakes, &mut engine);
    fakes.repo.put("blueprint.toml", DEFAULT_BLUEPRINT);
    engine.dispatch(Command::ConnectRepo { repo: "me/app".into() }).unwrap();

    let (text, is_error) = take(&fakes, &mut engine, "Docs", "The old file still says so.");

    assert!(!is_error, "{text}");
    assert_eq!(phase(&engine), "Docs");
}

/// A Spike step between Plan and Build, which may be skipped.
fn plan_choice() -> String {
    let build = DEFAULT_BLUEPRINT.rfind("[[blueprints.software.steps]]").unwrap();
    let spike = step(&DEFAULT_BLUEPRINT[..build], "Spike", "when = \"the approach is unknown\"");
    format!("{spike}\n{}", &DEFAULT_BLUEPRINT[build..])
}

/// Card #1 in the plan phase with a proposed plan, which the founder approves.
fn approve_plan_with_choice(orchestrator: bool) -> (Fakes, Engine, Vec<Event>) {
    let (fakes, _) = board(&plan_choice(), orchestrator);
    {
        let mut state = fakes.store.saved.lock().unwrap();
        state.cards[0].phase = Phase::new("Plan");
        state.cards[0].waiting = false;
        state.plans.get_mut(&7).unwrap().state = PlanState::Proposed;
        state.waiting_order.clear();
    }
    fakes.agent.reviewer_finds_nothing();
    let mut engine = Engine::new(fakes.ports(100)).unwrap();
    engine.dispatch(Command::SetOrchestrator { repo: "/repo".into(), enabled: orchestrator }).unwrap();
    let events = engine.dispatch(Command::ApprovePlan { card: 7 }).unwrap();
    (fakes, engine, events)
}

#[test]
fn an_approved_plan_with_a_choice_stays_in_the_plan_step_for_the_choice() {
    let (fakes, mut engine, events) = approve_plan_with_choice(true);
    assert!(events.contains(&Event::PlanApproved { card: 7 }));
    assert_eq!(phase(&engine), "Plan");

    let (text, is_error) = take(&fakes, &mut engine, "Spike", "Nobody has tried this format.");

    assert!(!is_error, "{text}");
    assert_eq!((phase(&engine).as_str(), engine.state().cards[0].waiting), ("Spike", true));
}

#[test]
fn a_persons_step_with_a_choice_after_it_is_left_by_picking_where_it_goes() {
    let text = step(&step(DEFAULT_BLUEPRINT, "Sign-off", "who = \"you\"\ndo = \"Call the client.\""), "Docs", CHOICE);
    let (fakes, _) = board(&text, true);
    fakes.store.saved.lock().unwrap().cards[0].phase = Phase::new("Sign-off");
    fakes.store.saved.lock().unwrap().cards[0].waiting = false;
    let mut engine = Engine::new(fakes.ports(100)).unwrap();

    let refused = engine.dispatch(Command::CompleteTask { card: 7 }).unwrap_err().to_string();
    assert!(refused.contains("Checks") && refused.contains("the change alters what a user reads"), "{refused}");
}

/// Card #7 built and proved in a project that lets the Orchestrator send the pull request, then
/// its run resumed by the founder.
fn resumed_after_passing(fakes: &Fakes, engine: &mut Engine) {
    fakes.repo.put("factory.toml", &format!("{FACTORY}\n[autopilot]\nopen_pull_request = true\n"));
    let turn_script = ScriptedRun::attempting("orch", vec![Attempt::board("start_worker", json!({"card": 7, "brief": "Build it."}))]);
    fakes.agent.scripted.lock().unwrap().extend([turn_script, ScriptedRun::clean("w", &["built"], 0.1, 3)]);
    engine.dispatch(Command::WakeOrchestrator { repo: "/repo".into() }).unwrap();
    turn(fakes, engine, vec![Attempt::board("run_proving", json!({"card": 7}))]);
    assert_eq!(phase(engine), "Checks");
    fakes.agent.scripted.lock().unwrap().push(ScriptedRun::clean("w", &["changed"], 0.1, 3));
    engine.dispatch(Command::ResumeRun { card: 7, repo: "/repo".into() }).unwrap();
}

#[test]
fn work_done_after_a_pass_is_not_sent_to_review_until_it_is_proved_again() {
    let (fakes, mut engine) = board(DEFAULT_BLUEPRINT, true);
    resumed_after_passing(&fakes, &mut engine);

    let (text, is_error) = turn(&fakes, &mut engine, vec![Attempt::board("open_pull_request", json!({"card": 7}))]).remove(0);

    assert!(is_error, "{text}");
    assert_eq!(phase(&engine), "Checks");
    assert!(fakes.github.pull_requests().is_empty());

    let (text, is_error) = turn(&fakes, &mut engine, vec![Attempt::board("run_proving", json!({"card": 7}))]).remove(0);
    assert!(!is_error, "{text}");
}

#[test]
fn a_step_without_a_condition_follows_without_judgment() {
    for orchestrator in [true, false] {
        let (fakes, mut engine) = board(&with_docs(""), orchestrator);
        fakes.agent.scripted.lock().unwrap().push(ScriptedRun::clean("s", &["built"], 0.1, 3));

        engine.dispatch(Command::StartRun { card: 7, repo: "/repo".into(), prompt: None }).unwrap();

        assert_eq!(phase(&engine), "Docs", "orchestrator {orchestrator}");
        assert!(engine.state().cards[0].waiting);
    }
}

#[test]
fn with_the_orchestrator_off_no_step_is_skipped_and_no_card_ends_early() {
    let build = DEFAULT_BLUEPRINT.trim_end().to_string() + "\nend_when = \"nothing needed changing\"\n";
    let (fakes, mut engine) = board(&step(&build, "Docs", CHOICE), false);
    fakes.agent.scripted.lock().unwrap().push(ScriptedRun::clean("s", &["built"], 0.1, 3));

    engine.dispatch(Command::StartRun { card: 7, repo: "/repo".into(), prompt: None }).unwrap();

    assert_eq!((phase(&engine).as_str(), engine.state().cards[0].status), ("Docs", Status::Idle));
    let log = timeline(&engine);
    assert!(log.contains("nothing needed changing") && log.contains("is off"), "{log}");
}

#[test]
fn with_the_orchestrator_off_an_approved_plan_goes_to_the_next_step_as_written() {
    let (_fakes, engine, _) = approve_plan_with_choice(false);

    assert_eq!((phase(&engine).as_str(), engine.state().cards[0].waiting), ("Spike", true));
}

#[test]
fn skipping_the_last_step_never_skips_the_checks() {
    let (fakes, mut engine) = board(&with_docs(CHOICE), true);
    built(&fakes, &mut engine);

    let (text, is_error) = take(&fakes, &mut engine, "Checks", "No words changed.");

    assert!(!is_error, "{text}");
    assert_eq!(phase(&engine), "Checks");
    assert!(engine.state().unchecked.contains(&7));
    let events = engine.dispatch(Command::SendToReview { card: 7, approve_unproved: true }).unwrap();
    assert!(events.iter().any(|e| matches!(e, Event::MoveRefused { .. })), "{events:?}");
}

/// The default Blueprint where Build may end the card.
fn may_end() -> String {
    format!("{}\nend_when = \"nothing needed changing\"\n", DEFAULT_BLUEPRINT.trim_end())
}

#[test]
fn a_card_ends_early_where_the_step_says_so_and_delivers_nothing() {
    let (fakes, mut engine) = board(&may_end(), true);
    built(&fakes, &mut engine);
    assert_eq!(phase(&engine), "Build", "whether it ends here is the Orchestrator's to judge");

    let (text, is_error) = take(&fakes, &mut engine, "Done", "The export already works.");

    assert!(!is_error, "{text}");
    assert_eq!(phase(&engine), "Done");
    assert!(fakes.github.pull_requests().is_empty() && !timeline(&engine).contains("pull request"), "{}", timeline(&engine));
}

#[test]
fn a_card_does_not_end_early_where_the_step_does_not_say_so() {
    let (fakes, mut engine) = board(&with_docs(CHOICE), true);
    built(&fakes, &mut engine);

    let (text, is_error) = take(&fakes, &mut engine, "Done", "It is fine as it is.");

    assert!(is_error, "{text}");
    assert_eq!(phase(&engine), "Build");
}

#[test]
fn the_orchestrator_sends_a_card_back_to_an_earlier_step_which_needs_new_work_there() {
    let (fakes, mut engine) = board(&with_docs(CHOICE), true);
    built(&fakes, &mut engine);
    take(&fakes, &mut engine, "Docs", "The help changes.");
    built(&fakes, &mut engine);
    assert_eq!(phase(&engine), "Docs");

    let (text, is_error) = take(&fakes, &mut engine, "Build", "The help shows a button the code lacks.");
    assert!(!is_error, "{text}");
    assert_eq!(phase(&engine), "Build");
    assert!(timeline(&engine).contains("sent this back"), "{}", timeline(&engine));

    // The build that was there before does not count.
    assert!(engine.start_follow_up(7, "/repo").unwrap().is_none());
    let (text, is_error) = take(&fakes, &mut engine, "Checks", "Built.");
    assert!(is_error && text.contains("resume_worker"), "{text}");
    fakes.agent.scripted.lock().unwrap().push(ScriptedRun::attempting("orch", vec![Attempt::board("resume_worker", json!({"card": 7, "feedback": "Add it."}))]));
    engine.dispatch(Command::WakeOrchestrator { repo: "/repo".into() }).unwrap();
    let prompt = fakes.agent.requests.lock().unwrap().last().unwrap().prompt.clone();
    assert!(prompt.contains("shows a button the code lacks"), "{prompt}");
}

#[test]
fn going_back_to_the_plan_needs_the_plan_approved_again() {
    let (fakes, mut engine) = board(DEFAULT_BLUEPRINT, true);
    built(&fakes, &mut engine);
    let answer = turn(&fakes, &mut engine, vec![Attempt::board("read_card", json!({"card": 7}))]).remove(0).0;
    let card: serde_json::Value = serde_json::from_str(&answer).unwrap();
    assert_eq!(card["back_to"], json!(["Plan"]));

    let (text, is_error) = take(&fakes, &mut engine, "Plan", "The plan names a file that does not exist.");

    assert!(!is_error, "{text}");
    assert_eq!(phase(&engine), "Plan");
    let plan = &engine.state().plans[&7];
    assert_eq!(plan.state, PlanState::Denied);
    assert!(plan.notes.iter().any(|n| n.contains("does not exist")), "{:?}", plan.notes);
    // Nothing builds on until a person has approved a new plan.
    let (text, is_error) = take(&fakes, &mut engine, "Build", "Carry on.");
    assert!(is_error, "{text}");
    let moved = engine.dispatch(Command::MoveCard { card: 7, to: Phase::new("Build"), by: Mover::Founder }).unwrap();
    assert!(moved.iter().any(|e| matches!(e, Event::MoveRefused { .. })), "{moved:?}");
}
