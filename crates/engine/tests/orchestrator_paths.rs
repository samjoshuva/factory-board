//! The Orchestrator choosing among the paths a phase declares, through the engine interface.

use factory_board_engine::fakes::{Attempt, Fakes, ScriptedRun};
use factory_board_engine::ports::{AgentMessage, RunOutcome};
use factory_board_engine::ItemScore;
use factory_board_engine::blueprint::DEFAULT_BLUEPRINT;
use factory_board_engine::{Actor, Card, CardKind, Command, Engine, Event, Mover, Phase, Plan, PlanState, ProofKind, Status, TimelineKind};
use serde_json::json;

const BODY: &str = "Export the board.\n\n## Acceptance criteria\n\n1. Export writes a file\n";
const FACTORY: &str = "[repo]\nbase_branch = \"main\"\n\n[[checks]]\nname = \"tests\"\ncommand = \"cargo test\"\n";
const CHOICE: &str = "paths = [{ to = \"Docs\", when = \"the change alters what a user reads\" }, { to = \"Proving\" }]";

/// The software Blueprint with a Docs phase after Building, and `paths` on Building.
fn with_docs(paths: &str) -> String {
    DEFAULT_BLUEPRINT
        .replace(
            "[[blueprints.software.phases]]\nname = \"Proving\"",
            "[[blueprints.software.phases]]\nname = \"Docs\"\nstep = \"agent\"\n\n[[blueprints.software.phases]]\nname = \"Proving\"",
        )
        .replace("name = \"Building\"\nstep = \"agent\"", &format!("name = \"Building\"\nstep = \"agent\"\n{paths}"))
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
    assert_eq!(phase(&engine), "Building");

    let (text, is_error) = take(&fakes, &mut engine, "Docs", "The export has a new menu entry.");

    assert!(!is_error, "{text}");
    assert_eq!(phase(&engine), "Docs");
    let log = timeline(&engine);
    assert!(log.contains("Building to Docs") && log.contains("The export has a new menu entry."), "{log}");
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
fn a_destination_the_phase_does_not_declare_is_refused_and_recorded_even_before_the_work_is_done() {
    let (fakes, mut engine) = board(&with_docs(CHOICE), true);

    let (text, is_error) = take(&fakes, &mut engine, "Review", "Looks done.");

    assert!(is_error && text.contains("not a declared path"), "{text}");
    assert_eq!(phase(&engine), "Building");
    assert!(refusals(&engine)[0].contains("not a declared path"), "{:?}", refusals(&engine));
}

#[test]
fn a_declared_path_is_not_taken_before_the_work_is_done() {
    let (fakes, mut engine) = board(&with_docs(CHOICE), true);

    let (text, is_error) = take(&fakes, &mut engine, "Docs", "Docs change.");

    assert!(is_error && text.contains("not started"), "{text}");
    assert_eq!(phase(&engine), "Building");
}

/// Proving leads to a Polish phase, or to Review.
fn checks_choice() -> String {
    DEFAULT_BLUEPRINT
        .replace(
            "name = \"Proving\"\nstep = \"checks\"",
            "name = \"Proving\"\nstep = \"checks\"\npaths = [{ to = \"Polish\", when = \"the change is risky\" }, { to = \"Review\" }]",
        )
        .replace(
            "[[blueprints.software.phases]]\nname = \"Review\"",
            "[[blueprints.software.phases]]\nname = \"Polish\"\nstep = \"agent\"\npaths = [{ to = \"Proving\" }]\n\n[[blueprints.software.phases]]\nname = \"Review\"",
        )
}

/// Card #1 built and proved, in Proving with a choice.
fn proved(fakes: &Fakes, engine: &mut Engine) {
    built(fakes, engine);
    turn(fakes, engine, vec![Attempt::board("run_proving", json!({"card": 7}))]);
    assert_eq!(phase(engine), "Proving");
}

#[test]
fn a_move_an_agent_may_not_make_is_refused_and_recorded() {
    let (fakes, mut engine) = board(&checks_choice(), true);
    proved(&fakes, &mut engine);

    let (text, is_error) = take(&fakes, &mut engine, "Review", "Nothing risky.");

    assert!(is_error && text.contains("gate"), "{text}");
    assert_eq!(phase(&engine), "Proving");
    assert_eq!(refusals(&engine).len(), 1);

    let (text, is_error) = take(&fakes, &mut engine, "Polish", "It touches login.");
    assert!(!is_error, "{text}");
    assert_eq!(phase(&engine), "Polish");
}

#[test]
fn the_orchestrator_reads_the_paths_and_their_conditions_on_the_card() {
    let (fakes, mut engine) = board(&with_docs(CHOICE), true);
    built(&fakes, &mut engine);

    let answer = turn(&fakes, &mut engine, vec![Attempt::board("read_card", json!({"card": 7}))]).remove(0).0;

    let card: serde_json::Value = serde_json::from_str(&answer).unwrap();
    assert_eq!(
        card["paths"],
        json!([{"to": "Docs", "when": "the change alters what a user reads"}, {"to": "Proving", "when": null}])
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
    assert_eq!(phase(&engine), "Building");
}

#[test]
fn when_no_condition_fits_it_asks_the_founder_and_the_card_stays_until_they_answer() {
    let only = "paths = [{ to = \"Docs\", when = \"docs change\" }, { to = \"Proving\", when = \"code only\" }]";
    let (fakes, mut engine) = board(&with_docs(only), true);
    built(&fakes, &mut engine);

    turn(&fakes, &mut engine, vec![Attempt::board("ask_founder", json!({"card": 7, "question": "Neither fits: docs or checks?"}))]);
    let (text, is_error) = take(&fakes, &mut engine, "Docs", "Guessing.");

    assert!(is_error && text.contains("waiting for the founder"), "{text}");
    assert_eq!(phase(&engine), "Building");
    let question = engine.founder_questions()[0].id;
    engine.dispatch(Command::AnswerQuestion { question, text: "Docs.".into() }).unwrap();
    assert!(!take(&fakes, &mut engine, "Docs", "The founder said docs.").1);
    assert_eq!(phase(&engine), "Docs");
}

#[test]
fn a_single_unconditional_destination_is_followed_without_judgment() {
    for orchestrator in [true, false] {
        let (fakes, mut engine) = board(&with_docs("paths = [{ to = \"Docs\" }]"), orchestrator);
        fakes.agent.scripted.lock().unwrap().push(ScriptedRun::clean("s", &["built"], 0.1, 3));

        engine.dispatch(Command::StartRun { card: 7, repo: "/repo".into(), prompt: None }).unwrap();

        assert_eq!(phase(&engine), "Docs", "orchestrator {orchestrator}");
        assert!(engine.state().cards[0].waiting);
        assert!(timeline(&engine).contains("only path"), "{}", timeline(&engine));
    }
}

#[test]
fn a_single_destination_with_a_condition_still_takes_judgment() {
    let text = with_docs("paths = [{ to = \"Docs\", when = \"docs change\" }]")
        .replace("name = \"Review\"\nstep = \"approval\"", "name = \"Review\"\nstep = \"approval\"\nchanges = \"Building\"");
    let text = text.replace("name = \"Docs\"\nstep = \"agent\"", "name = \"Docs\"\nstep = \"agent\"\npaths = [{ to = \"Proving\" }]");
    let (fakes, mut engine) = board(&text, true);
    built(&fakes, &mut engine);
    assert_eq!(phase(&engine), "Building");
}

#[test]
fn a_failed_check_follows_the_failure_route_whatever_the_orchestrator_says() {
    let (fakes, mut engine) = board(&checks_choice(), true);
    fakes.worktrees.script_check("cargo test", false, "boom");
    built(&fakes, &mut engine);

    turn(&fakes, &mut engine, vec![Attempt::board("run_proving", json!({"card": 7}))]);
    assert_eq!(phase(&engine), "Building", "{}", timeline(&engine));

    let (text, is_error) = take(&fakes, &mut engine, "Proving", "The failure is noise.");
    assert!(is_error && text.contains("sent back"), "{text}");
    assert_eq!(phase(&engine), "Building");
}

#[test]
fn with_the_orchestrator_off_a_card_with_a_choice_waits_for_the_founder_to_pick() {
    let (fakes, mut engine) = board(&with_docs(CHOICE), false);
    fakes.agent.scripted.lock().unwrap().push(ScriptedRun::clean("s", &["built"], 0.1, 3));

    engine.dispatch(Command::StartRun { card: 7, repo: "/repo".into(), prompt: None }).unwrap();

    assert_eq!(phase(&engine), "Building");
    assert_eq!(engine.state().cards[0].status, Status::NeedsYou);
    let log = timeline(&engine);
    assert!(log.contains("Docs (when the change alters what a user reads)") && log.contains("Pick"), "{log}");
    assert!(engine.start_follow_up(7, "/repo").unwrap().is_none());

    engine.dispatch(Command::MoveCard { card: 7, to: Phase::new("Docs"), by: Mover::Founder }).unwrap();
    assert_eq!((phase(&engine).as_str(), engine.state().cards[0].status), ("Docs", Status::Idle));
}

#[test]
fn a_started_card_keeps_the_paths_it_started_with() {
    let (fakes, mut engine) = board(&with_docs(CHOICE), true);
    built(&fakes, &mut engine);
    fakes.repo.put("blueprint.toml", &with_docs("paths = [{ to = \"Proving\" }]"));
    engine.dispatch(Command::ConnectRepo { repo: "me/app".into() }).unwrap();

    let (text, is_error) = take(&fakes, &mut engine, "Docs", "The old file still says so.");

    assert!(!is_error, "{text}");
    assert_eq!(phase(&engine), "Docs");
}

/// Planning leads to a Spike phase or straight to Building.
fn plan_choice() -> String {
    DEFAULT_BLUEPRINT
        .replace("name = \"Planning\"\nstep = \"agent\"", "name = \"Planning\"\nstep = \"agent\"\npaths = [{ to = \"Spike\", when = \"the approach is unknown\" }, { to = \"Building\" }]")
        .replace(
            "[[blueprints.software.phases]]\nname = \"Building\"",
            "[[blueprints.software.phases]]\nname = \"Spike\"\nstep = \"agent\"\npaths = [{ to = \"Building\" }]\n\n[[blueprints.software.phases]]\nname = \"Building\"",
        )
}

/// Card #1 in the plan phase with a proposed plan, which the founder approves.
fn approve_plan_with_choice(orchestrator: bool) -> (Fakes, Engine, Vec<Event>) {
    let (fakes, _) = board(&plan_choice(), orchestrator);
    {
        let mut state = fakes.store.saved.lock().unwrap();
        state.cards[0].phase = Phase::new("Planning");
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
fn an_approved_plan_with_a_choice_stays_in_the_plan_phase_for_the_choice() {
    let (fakes, mut engine, events) = approve_plan_with_choice(true);
    assert!(events.contains(&Event::PlanApproved { card: 7 }));
    assert_eq!(phase(&engine), "Planning");

    let (text, is_error) = take(&fakes, &mut engine, "Spike", "Nobody has tried this format.");

    assert!(!is_error, "{text}");
    assert_eq!((phase(&engine).as_str(), engine.state().cards[0].waiting), ("Spike", true));
}

#[test]
fn an_approved_plan_with_a_choice_waits_for_the_founder_when_the_orchestrator_is_off() {
    let (_fakes, mut engine, _) = approve_plan_with_choice(false);
    assert_eq!((phase(&engine).as_str(), engine.state().cards[0].status), ("Planning", Status::NeedsYou));

    engine.dispatch(Command::MoveCard { card: 7, to: Phase::new("Building"), by: Mover::Founder }).unwrap();

    assert_eq!(phase(&engine), "Building");
}



#[test]
fn choosing_the_review_path_opens_the_pull_request_only_with_a_reason() {
    let (fakes, mut engine) = board(&checks_choice(), true);
    fakes.repo.put("factory.toml", &format!("{FACTORY}\n[autopilot]\nopen_pull_request = true\n"));
    proved(&fakes, &mut engine);

    let (refused, is_error) = turn(&fakes, &mut engine, vec![Attempt::board("open_pull_request", json!({"card": 7}))]).remove(0);
    assert!(is_error && refused.contains("reason"), "{refused}");

    let (text, is_error) =
        turn(&fakes, &mut engine, vec![Attempt::board("open_pull_request", json!({"card": 7, "reason": "Nothing risky changed."}))]).remove(0);
    assert!(!is_error, "{text}");
    assert_eq!(phase(&engine), "Review");
    assert!(timeline(&engine).contains("Nothing risky changed."), "{}", timeline(&engine));
}

#[test]
fn a_task_with_a_choice_is_left_by_picking_where_it_goes() {
    let text = DEFAULT_BLUEPRINT.replace(
        "[[blueprints.software.phases]]\nname = \"Proving\"",
        "[[blueprints.software.phases]]\nname = \"Sign-off\"\nstep = \"task\"\nprompt = \"Call the client.\"\npaths = [{ to = \"Building\", when = \"they want changes\" }, { to = \"Proving\" }]\n\n[[blueprints.software.phases]]\nname = \"Proving\"",
    );
    let (fakes, _) = board(&text, false);
    fakes.store.saved.lock().unwrap().cards[0].phase = Phase::new("Sign-off");
    fakes.store.saved.lock().unwrap().cards[0].waiting = false;
    let mut engine = Engine::new(fakes.ports(100)).unwrap();

    let refused = engine.dispatch(Command::CompleteTask { card: 7 }).unwrap_err().to_string();
    assert!(refused.contains("Proving") && refused.contains("they want changes"), "{refused}");
}

#[test]
fn an_override_that_passes_the_checks_leaves_the_choice_to_be_made() {
    // Without the reviewer, so that the override itself passes the run.
    let blueprint = checks_choice()
        .replace("review = true\n", "")
        .replace("project_checks = true", "project_checks = true\nchecklist = \"- The export is documented\"");
    let (fakes, mut engine) = board(&blueprint, false);
    fakes.repo.put("factory.toml", &format!("{FACTORY}\n[limits]\nretries = 0\n"));
    fakes.agent.scripted.lock().unwrap().push(ScriptedRun::clean("s", &["built"], 0.1, 3));
    engine.dispatch(Command::StartRun { card: 7, repo: "/repo".into(), prompt: None }).unwrap();
    engine.dispatch(Command::MoveCard { card: 7, to: Phase::new("Proving"), by: Mover::Founder }).unwrap();
    fakes.agent.scripted.lock().unwrap().push(ScriptedRun {
        messages: vec![AgentMessage::Scores(vec![ItemScore { number: 1, pass: false, reason: "not there".into() }])],
        outcome: RunOutcome::Completed,
        attempts: vec![],
    });
    engine.dispatch(Command::RunProving { card: 7, repo: "/repo".into() }).unwrap();

    engine.dispatch(Command::OverrideChecklist { card: 7, run: 1, item: 1, note: "It is in the help.".into() }).unwrap();

    assert_eq!(engine.state().cards[0].status, Status::NeedsYou, "{}", timeline(&engine));
    assert!(timeline(&engine).contains("Pick"), "{}", timeline(&engine));
}

/// Building may lead to Docs, and Docs only leads back to Building.
fn docs_and_back() -> String {
    with_docs(CHOICE).replace("name = \"Docs\"\nstep = \"agent\"", "name = \"Docs\"\nstep = \"agent\"\npaths = [{ to = \"Building\" }]")
}

#[test]
fn a_path_back_into_an_agent_phase_needs_new_work_there() {
    let (fakes, mut engine) = board(&docs_and_back(), true);
    built(&fakes, &mut engine);
    take(&fakes, &mut engine, "Docs", "The help changes.");
    built(&fakes, &mut engine);
    assert_eq!(phase(&engine), "Building");

    let (text, is_error) = take(&fakes, &mut engine, "Proving", "Built.");

    assert!(is_error && text.contains("resume_worker"), "{text}");
    assert_eq!(phase(&engine), "Building");
    let (text, is_error) =
        turn(&fakes, &mut engine, vec![Attempt::board("resume_worker", json!({"card": 7, "feedback": "Fit the code to the docs."}))]).remove(0);
    assert!(!is_error, "{text}");
}

#[test]
fn the_checks_do_not_run_on_a_build_that_a_path_sent_the_card_back_past() {
    let text = DEFAULT_BLUEPRINT
        .replace(
            "name = \"Proving\"\nstep = \"checks\"",
            "name = \"Proving\"\nstep = \"checks\"\npaths = [{ to = \"Docs\", when = \"the help changes\" }, { to = \"Review\" }]",
        )
        .replace(
            "[[blueprints.software.phases]]\nname = \"Review\"",
            "[[blueprints.software.phases]]\nname = \"Docs\"\nstep = \"agent\"\npaths = [{ to = \"Building\" }]\n\n[[blueprints.software.phases]]\nname = \"Review\"",
        );
    let (fakes, mut engine) = board(&text, true);
    proved(&fakes, &mut engine);
    take(&fakes, &mut engine, "Docs", "New button.");
    built(&fakes, &mut engine);
    assert_eq!(phase(&engine), "Building");

    assert!(engine.start_follow_up(7, "/repo").unwrap().is_none());

    assert_eq!(phase(&engine), "Building");
}

/// Building finishes with nothing to deliver, or goes on to the checks.
const NO_CHANGE: &str = "paths = [{ to = \"Done\", when = \"nothing needed changing\" }, { to = \"Proving\" }]";

#[test]
fn the_orchestrator_takes_a_path_to_done_that_delivers_nothing() {
    let blueprint = DEFAULT_BLUEPRINT.replace("name = \"Building\"\nstep = \"agent\"", &format!("name = \"Building\"\nstep = \"agent\"\n{NO_CHANGE}"));
    let (fakes, mut engine) = board(&blueprint, true);
    built(&fakes, &mut engine);

    let (text, is_error) = take(&fakes, &mut engine, "Done", "The export already works.");

    assert!(!is_error, "{text}");
    assert_eq!(phase(&engine), "Done");
    assert!(fakes.github.pull_requests().is_empty() && !timeline(&engine).contains("pull request"), "{}", timeline(&engine));
}

/// Card #7 built and proved in a project that lets the Orchestrator send the pull request, then
/// its run resumed by the founder.
fn resumed_after_passing(fakes: &Fakes, engine: &mut Engine) {
    fakes.repo.put("factory.toml", &format!("{FACTORY}\n[autopilot]\nopen_pull_request = true\n"));
    let turn_script = ScriptedRun::attempting("orch", vec![Attempt::board("start_worker", json!({"card": 7, "brief": "Build it."}))]);
    fakes.agent.scripted.lock().unwrap().extend([turn_script, ScriptedRun::clean("w", &["built"], 0.1, 3)]);
    engine.dispatch(Command::WakeOrchestrator { repo: "/repo".into() }).unwrap();
    turn(fakes, engine, vec![Attempt::board("run_proving", json!({"card": 7}))]);
    assert_eq!(phase(engine), "Proving");
    fakes.agent.scripted.lock().unwrap().push(ScriptedRun::clean("w", &["changed"], 0.1, 3));
    engine.dispatch(Command::ResumeRun { card: 7, repo: "/repo".into() }).unwrap();
}

#[test]
fn work_done_after_a_pass_is_not_sent_to_review_until_it_is_proved_again() {
    let (fakes, mut engine) = board(DEFAULT_BLUEPRINT, true);
    resumed_after_passing(&fakes, &mut engine);

    let (text, is_error) = turn(&fakes, &mut engine, vec![Attempt::board("open_pull_request", json!({"card": 7}))]).remove(0);

    assert!(is_error, "{text}");
    assert_eq!(phase(&engine), "Proving");
    assert!(fakes.github.pull_requests().is_empty());

    let (text, is_error) = turn(&fakes, &mut engine, vec![Attempt::board("run_proving", json!({"card": 7}))]).remove(0);
    assert!(!is_error, "{text}");
}
