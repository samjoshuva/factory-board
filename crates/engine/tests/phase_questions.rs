//! A phase's own question for the founder, through the engine interface.

use factory_board_engine::fakes::{Attempt, Fakes, ScriptedRun};
use factory_board_engine::workflow::{PhaseQuestion, DEFAULT_WORKFLOW};
use factory_board_engine::{PhaseChange, PhaseEdit};
use factory_board_engine::{Card, CardKind, Command, Engine, Event, Mover, Phase, Plan, PlanState, ProofKind, Status};
use serde_json::json;

const BODY: &str = "Export the board.\n\n## Acceptance criteria\n\n1. Export writes a file\n";
const FACTORY: &str = "[repo]\nbase_branch = \"main\"\n\n[[checks]]\nname = \"tests\"\ncommand = \"cargo test\"\n";
const ASK: &str = "question = { ask = \"Which export format?\" }";
const ASK_WHEN: &str = "question = { ask = \"Which export format?\", when = \"the issue names no format\" }";
/// One declared way out of Building, so the board could move the card by itself.
const ONWARD: &str = "paths = [{ to = \"Docs\" }]";

/// The software Workflow with a Docs phase after Building, and `lines` on Building.
fn with(lines: &str) -> String {
    DEFAULT_WORKFLOW
        .replace(
            "[[workflows.software.phases]]\nname = \"Proving\"",
            "[[workflows.software.phases]]\nname = \"Docs\"\nstep = \"agent\"\n\n[[workflows.software.phases]]\nname = \"Proving\"",
        )
        .replace("name = \"Building\"\nstep = \"agent\"", &format!("name = \"Building\"\nstep = \"agent\"\n{lines}"))
}

/// A board with card #7 waiting to start the build under `workflow`, with an approved plan.
fn board(workflow: &str, orchestrator: bool) -> (Fakes, Engine) {
    let fakes = Fakes::new();
    fakes.repo.put("factory.toml", &format!("{FACTORY}\n[limits]\nretries = 2\n"));
    fakes.repo.put("workflow.toml", workflow);
    {
        let mut state = fakes.store.saved.lock().unwrap();
        state.cards.push(Card {
            id: 7,
            title: "Export".into(),
            phase: Phase::new("Building"),
            waiting: true,
            status: Status::Idle,
            kind: CardKind::Ticket,
            created_at: 0,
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

/// The founder starts the build and it ends cleanly.
fn build(fakes: &Fakes, engine: &mut Engine) {
    fakes.agent.scripted.lock().unwrap().push(ScriptedRun::clean("s", &["built"], 0.1, 3));
    engine.dispatch(Command::StartRun { card: 7, repo: "/repo".into(), prompt: None }).unwrap();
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

fn asked(engine: &Engine) -> Vec<String> {
    engine.card_page(7).unwrap().questions_for_founder.into_iter().map(|q| q.text).collect()
}

fn answer(engine: &mut Engine, text: &str) {
    let question = engine.card_page(7).unwrap().questions_for_founder[0].id;
    engine.dispatch(Command::AnswerQuestion { question, text: text.into() }).unwrap();
}

#[test]
fn a_finished_phase_with_a_question_stops_for_the_founder() {
    let (fakes, mut engine) = board(&with(&format!("{ASK}\n{ONWARD}")), false);

    build(&fakes, &mut engine);

    assert_eq!(asked(&engine), ["Which export format?"]);
    assert_eq!(phase(&engine), "Building");
    assert_eq!(status(&engine), Status::NeedsYou);
    let review = engine.morning_review();
    assert_eq!(review.questions.len(), 1);
    assert_eq!(review.needs_you.len(), 1);
}

#[test]
fn the_answer_lets_the_card_go_on_and_reaches_the_next_run() {
    let (fakes, mut engine) = board(&with(&format!("{ASK}\n{ONWARD}")), false);
    build(&fakes, &mut engine);

    answer(&mut engine, "CSV, please.");

    assert_eq!(phase(&engine), "Docs");
    assert!(asked(&engine).is_empty());
    build(&fakes, &mut engine);
    let prompt = fakes.agent.requests.lock().unwrap().last().unwrap().prompt.clone();
    assert!(prompt.contains("Which export format?") && prompt.contains("CSV, please."), "{prompt}");
}

/// One Orchestrator turn making `calls`; returns the board's answers to them.
fn turn(fakes: &Fakes, engine: &mut Engine, calls: Vec<Attempt>) -> Vec<(String, bool)> {
    let before = fakes.agent.replies().len();
    fakes.agent.scripted.lock().unwrap().push(ScriptedRun::attempting("orch", calls));
    engine.dispatch(Command::WakeOrchestrator { repo: "/repo".into() }).unwrap();
    fakes.agent.replies()[before..].iter().map(|r| (r.text.clone(), r.is_error)).collect()
}

fn call(fakes: &Fakes, engine: &mut Engine, tool: &str, input: serde_json::Value) -> (String, bool) {
    turn(fakes, engine, vec![Attempt::board(tool, input)]).remove(0)
}

/// The Orchestrator starts a Worker on card #7, which builds it cleanly.
fn worker_builds(fakes: &Fakes, engine: &mut Engine) {
    let (text, is_error) = call(fakes, engine, "start_worker", json!({"card": 7, "brief": "Build it."}));
    assert!(!is_error, "{text}");
}

fn applies(fakes: &Fakes, engine: &mut Engine, holds: bool) -> (String, bool) {
    call(fakes, engine, "question_applies", json!({"card": 7, "holds": holds, "reason": "Read the issue."}))
}

fn read_card(fakes: &Fakes, engine: &mut Engine) -> serde_json::Value {
    serde_json::from_str(&call(fakes, engine, "read_card", json!({"card": 7})).0).unwrap()
}

#[test]
fn a_condition_is_the_orchestrators_to_judge_and_the_card_waits_for_it() {
    let (fakes, mut engine) = board(&with(&format!("{ASK_WHEN}\n{ONWARD}")), true);
    worker_builds(&fakes, &mut engine);

    assert_eq!(phase(&engine), "Building");
    assert!(asked(&engine).is_empty());
    assert!(engine.orchestrator_wanted());
    assert_eq!(read_card(&fakes, &mut engine)["question_to_judge"]["when"], "the issue names no format");
    let (text, is_error) = call(&fakes, &mut engine, "take_path", json!({"card": 7, "to": "Docs", "reason": "Done."}));
    assert!(is_error && text.contains("question_applies"), "{text}");

    let (text, is_error) = applies(&fakes, &mut engine, true);

    assert!(!is_error, "{text}");
    assert_eq!(asked(&engine), ["Which export format?"]);
    assert_eq!(phase(&engine), "Building");
}

#[test]
fn a_condition_that_does_not_hold_asks_nothing_and_the_card_goes_on() {
    let (fakes, mut engine) = board(&with(&format!("{ASK_WHEN}\n{ONWARD}")), true);
    worker_builds(&fakes, &mut engine);

    let (text, is_error) = applies(&fakes, &mut engine, false);

    assert!(!is_error, "{text}");
    assert_eq!(phase(&engine), "Docs");
    assert!(engine.founder_questions().is_empty());
    assert!(timeline(&engine).contains("does not apply: Read the issue."), "{}", timeline(&engine));
}

#[test]
fn with_the_orchestrator_off_a_conditional_question_is_asked() {
    let (fakes, mut engine) = board(&with(ASK_WHEN), false);

    build(&fakes, &mut engine);

    let question = &engine.card_page(7).unwrap().questions_for_founder[0];
    assert_eq!(question.when.as_deref(), Some("the issue names no format"));
    assert_eq!(question.phase.as_deref(), Some("Building"));
}

#[test]
fn turning_the_orchestrator_off_asks_what_it_had_not_judged() {
    let (fakes, mut engine) = board(&with(ASK_WHEN), true);
    worker_builds(&fakes, &mut engine);

    engine.dispatch(Command::SetOrchestrator { repo: "/repo".into(), enabled: false }).unwrap();

    assert_eq!(asked(&engine).len(), 1);
}

#[test]
fn an_unanswered_question_keeps_the_card_where_proving_would_take_it() {
    let (fakes, mut engine) = board(&with(ASK).replace("name = \"Docs\"\nstep = \"agent\"\n\n[[workflows.software.phases]]\n", ""), true);
    worker_builds(&fakes, &mut engine);

    let (text, is_error) = call(&fakes, &mut engine, "run_proving", json!({"card": 7}));

    assert!(is_error && text.contains("question"), "{text}");
    assert!(engine.prepare_follow_up(7, "/repo").unwrap().is_none());
    let moved = engine.dispatch(Command::MoveCard { card: 7, to: Phase::new("Proving"), by: Mover::Agent }).unwrap();
    assert!(matches!(moved[..], [Event::MoveRefused { .. }]), "{moved:?}");
    assert_eq!(phase(&engine), "Building");

    answer(&mut engine, "CSV.");
    let (text, is_error) = call(&fakes, &mut engine, "run_proving", json!({"card": 7}));
    assert!(!is_error, "{text}");
    assert_eq!(phase(&engine), "Proving");
}

#[test]
fn the_answer_is_for_the_orchestrator_to_choose_the_path_by() {
    let paths = "paths = [{ to = \"Docs\", when = \"the founder wants docs\" }, { to = \"Proving\" }]";
    let (fakes, mut engine) = board(&with(&format!("{ASK}\n{paths}")), true);
    worker_builds(&fakes, &mut engine);

    answer(&mut engine, "Yes, document it.");

    assert_eq!(phase(&engine), "Building");
    assert_eq!(status(&engine), Status::Idle);
    assert!(engine.orchestrator_wanted());
    let card = read_card(&fakes, &mut engine);
    assert!(card["founder_answers"][0].as_str().unwrap().contains("Yes, document it."), "{card}");
    let (text, is_error) = call(&fakes, &mut engine, "take_path", json!({"card": 7, "to": "Docs", "reason": "The founder wants docs."}));
    assert!(!is_error, "{text}");
    assert_eq!(phase(&engine), "Docs");
}

#[test]
fn with_the_orchestrator_off_an_answered_card_with_a_choice_waits_for_the_founder_to_pick() {
    let paths = "paths = [{ to = \"Docs\", when = \"docs change\" }, { to = \"Proving\" }]";
    let (fakes, mut engine) = board(&with(&format!("{ASK}\n{paths}")), false);
    build(&fakes, &mut engine);

    answer(&mut engine, "No docs.");

    assert_eq!(status(&engine), Status::NeedsYou);
    assert!(timeline(&engine).contains("Pick where this goes"), "{}", timeline(&engine));
}

#[test]
fn a_worker_can_be_sent_back_with_the_answer() {
    let (fakes, mut engine) = board(&with(ASK), true);
    worker_builds(&fakes, &mut engine);
    answer(&mut engine, "Changes requested: write CSV.");

    let (text, is_error) = call(&fakes, &mut engine, "resume_worker", json!({"card": 7, "feedback": "Write CSV."}));

    assert!(!is_error, "{text}");
    let prompt = fakes.agent.requests.lock().unwrap().iter().rev().map(|r| r.prompt.clone()).find(|p| p.contains("Write CSV.")).unwrap();
    assert!(prompt.contains("Changes requested: write CSV."), "{prompt}");
}

#[test]
fn answering_does_not_approve_a_phase_that_waits_for_approval() {
    let (fakes, mut engine) = board(&with(&format!("wait = true\n{ASK}\n{ONWARD}")), false);
    build(&fakes, &mut engine);

    answer(&mut engine, "Approved, looks great.");

    assert_eq!(phase(&engine), "Building");
    let moved = engine.dispatch(Command::MoveCard { card: 7, to: Phase::new("Docs"), by: Mover::Agent }).unwrap();
    assert!(matches!(moved[..], [Event::MoveRefused { .. }]), "{moved:?}");
}

#[test]
fn the_founder_may_still_move_the_card_and_the_question_is_withdrawn() {
    let (fakes, mut engine) = board(&with(&format!("{ASK}\n{ONWARD}")), false);
    build(&fakes, &mut engine);

    engine.dispatch(Command::MoveCard { card: 7, to: Phase::new("Docs"), by: Mover::Founder }).unwrap();

    assert_eq!(phase(&engine), "Docs");
    let page = engine.card_page(7).unwrap();
    assert!(page.questions_for_founder.is_empty() && page.questions_earlier.is_empty());
    assert!(engine.morning_review().questions.is_empty());
    assert!(timeline(&engine).contains("withdrawn"), "{}", timeline(&engine));
}

/// Proving asks, then leads to a Polish phase or to Review.
fn asking_checks() -> String {
    DEFAULT_WORKFLOW
        .replace("name = \"Proving\"\nstep = \"checks\"", &format!("name = \"Proving\"\nstep = \"checks\"\n{ASK}\npaths = [{{ to = \"Polish\", when = \"the change is risky\" }}, {{ to = \"Review\" }}]"))
        .replace(
            "[[workflows.software.phases]]\nname = \"Review\"",
            "[[workflows.software.phases]]\nname = \"Polish\"\nstep = \"agent\"\npaths = [{ to = \"Proving\" }]\n\n[[workflows.software.phases]]\nname = \"Review\"",
        )
}

#[test]
fn a_checks_phase_asks_once_its_checks_pass() {
    let (fakes, mut engine) = board(&asking_checks(), true);
    worker_builds(&fakes, &mut engine);
    call(&fakes, &mut engine, "run_proving", json!({"card": 7}));

    assert_eq!(phase(&engine), "Proving");
    assert_eq!(asked(&engine).len(), 1);
    let (text, is_error) = call(&fakes, &mut engine, "take_path", json!({"card": 7, "to": "Polish", "reason": "Risky."}));
    assert!(is_error, "{text}");

    answer(&mut engine, "Polish it.");
    let (text, is_error) = call(&fakes, &mut engine, "take_path", json!({"card": 7, "to": "Polish", "reason": "The founder asked."}));
    assert!(!is_error, "{text}");
    assert_eq!(phase(&engine), "Polish");
}

/// A board whose card is in the plan phase, which asks.
fn planned(orchestrator: bool) -> (Fakes, Engine) {
    let text = DEFAULT_WORKFLOW.replacen("step = \"agent\"", &format!("step = \"agent\"\n{ASK}"), 1);
    let (fakes, _) = board(&text, orchestrator);
    {
        let mut state = fakes.store.saved.lock().unwrap();
        state.cards[0].phase = Phase::new("Planning");
        state.cards[0].waiting = false;
        state.plans.clear();
        state.waiting_order.clear();
    }
    fakes.agent.reviewer_finds_nothing();
    let mut engine = Engine::new(fakes.ports(100)).unwrap();
    fakes.agent.scripted.lock().unwrap().push(ScriptedRun::planning("p",
        factory_board_engine::PlanDraft { summary: "Write it.".into(), proof_kinds: vec![ProofKind::None], ..Default::default() },
    ));
    engine.dispatch(Command::PlanCard { card: 7, repo: "/repo".into() }).unwrap();
    (fakes, engine)
}

#[test]
fn approving_a_plan_does_not_answer_its_question() {
    let (_fakes, mut engine) = planned(false);
    assert_eq!(asked(&engine).len(), 1);

    engine.dispatch(Command::ApprovePlan { card: 7 }).unwrap();

    assert_eq!(phase(&engine), "Planning");
    assert_eq!(status(&engine), Status::NeedsYou);
    answer(&mut engine, "CSV.");
    assert_eq!(phase(&engine), "Building");
}

#[test]
fn answering_a_plan_question_leaves_the_plan_to_approve() {
    let (fakes, mut engine) = planned(false);

    answer(&mut engine, "CSV.");

    assert_eq!(phase(&engine), "Planning");
    assert_eq!(status(&engine), Status::NeedsYou);
    engine.dispatch(Command::ApprovePlan { card: 7 }).unwrap();
    assert_eq!(phase(&engine), "Building");
    build(&fakes, &mut engine);
    assert!(fakes.agent.requests.lock().unwrap().last().unwrap().prompt.contains("CSV."));
}

#[test]
fn a_question_where_it_cannot_be_asked_or_says_nothing_is_a_problem() {
    let engine = Engine::new(Fakes::new().ports(100)).unwrap();
    let wrong = [
        ("name = \"Review\"\nstep = \"approval\"", "question = { ask = \"Sure?\" }", "agent or checks"),
        ("name = \"Building\"\nstep = \"agent\"", "question = { ask = \" \" }", "question is empty"),
        ("name = \"Building\"\nstep = \"agent\"", "question = { ask = \"Sure?\", when = \"\" }", "condition on the question is empty"),
    ];
    for (at, line, said) in wrong {
        let text = DEFAULT_WORKFLOW.replace(at, &format!("{at}\n{line}"));
        let problems = engine.workflow_text_problems(&text);
        assert!(problems.iter().any(|p| p.contains(said)), "{said}: {problems:?}");
    }
}

const BASED: &str = "\n[workflows.bugs]\nbase = \"software\"\n\n[workflows.bugs.override.Building]\nquestion = { ask = \"Is this a regression?\" }\n";

#[test]
fn an_override_changes_a_phases_question_and_the_outline_says_so() {
    let engine = Engine::new(Fakes::new().ports(100)).unwrap();

    let outline = engine.workflow_outline_of(&format!("{}{BASED}", with(ASK_WHEN)));

    let building = |name: &str| {
        let flow = outline.workflows.iter().find(|w| w.name == name).unwrap();
        flow.phases.iter().find(|p| p.name == "Building").unwrap().clone()
    };
    assert_eq!(building("software").question.unwrap().when.unwrap(), "the issue names no format");
    assert_eq!(building("bugs").question.unwrap().ask, "Is this a regression?");
    assert_eq!(building("bugs").changed, ["question"]);
}

#[test]
fn the_editor_writes_a_question_and_keeps_every_other_line() {
    let engine = Engine::new(Fakes::new().ports(100)).unwrap();
    let text = with("# Why we ask.\nwait = true");
    let at = engine.workflow_outline_of(&text).workflows[0].phases.iter().position(|p| p.name == "Building").unwrap();
    let edit = |text: &str, question| {
        let change = PhaseChange::Question(question);
        engine.edit_workflow_text(text, &PhaseEdit { workflow: "software".into(), phase: at, change }).unwrap()
    };
    let asked = PhaseQuestion { ask: "Which \"format\", as in #3?".into(), when: Some("none is named".into()) };

    let added = edit(&text, Some(asked.clone()));

    let line = added.lines().find(|l| l.starts_with("question")).unwrap().to_string();
    assert_eq!(added.replace(&format!("{line}\n"), ""), text);
    assert_eq!(engine.workflow_outline_of(&added).workflows[0].phases[at].question, Some(asked));

    let changed = edit(&added, Some(PhaseQuestion { ask: "Which format?".into(), when: Some(" ".into()) }));
    assert!(changed.contains("question = { ask = \"Which format?\" }\n"), "{changed}");

    assert_eq!(edit(&changed, None), text);
}

#[test]
fn a_question_written_as_its_own_table_is_left_to_the_text_view() {
    let engine = Engine::new(Fakes::new().ports(100)).unwrap();
    let text = with("question.ask = \"Sure?\"");
    let at = engine.workflow_outline_of(&text).workflows[0].phases.iter().position(|p| p.name == "Building").unwrap();

    let edit = PhaseEdit { workflow: "software".into(), phase: at, change: PhaseChange::Question(None) };

    assert!(engine.edit_workflow_text(&text, &edit).unwrap_err().contains("text view"));
}
