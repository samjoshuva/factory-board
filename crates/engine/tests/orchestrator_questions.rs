//! Orchestrator and Workers asking questions, through the engine interface.

use factory_board_engine::fakes::{Attempt, Fakes, ScriptedRun};
use factory_board_engine::{
    Actor, Addressee, Card, CardKind, Command, Engine, Phase, Plan, PlanState, ProofKind, Status, TimelineKind,
};
use serde_json::json;

const BODY: &str = "Export the board.\n\n## Acceptance criteria\n\n1. Export writes a file\n";

fn ready_card(fakes: &Fakes, id: u64) {
    let mut state = fakes.store.saved.lock().unwrap();
    state.cards.push(Card {
        id,
        title: format!("card {id}"),
        phase: Phase::new("Building"),
        waiting: true,
        status: Status::Idle,
        kind: CardKind::Ticket,
        created_at: 0,
        origin: Default::default(),
    });
    state.github.issues.entry(id).or_default().body = BODY.into();
    state.plans.insert(
        id,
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
    state.waiting_order.push(id);
}

fn engine_on(fakes: &Fakes) -> Engine {
    fakes.repo.put("factory.toml", "[repo]\nbase_branch = \"main\"\n");
    let mut engine = Engine::new(fakes.ports(100)).unwrap();
    engine.dispatch(Command::SetOrchestrator { repo: "/repo".into(), enabled: true }).unwrap();
    engine
}

fn script(fakes: &Fakes, calls: Vec<Attempt>) {
    fakes.agent.scripted.lock().unwrap().push(ScriptedRun::attempting("s", calls));
}

fn wake(engine: &mut Engine) {
    engine.dispatch(Command::WakeOrchestrator { repo: "/repo".into() }).unwrap();
}

fn turn(fakes: &Fakes, engine: &mut Engine, calls: Vec<Attempt>) {
    script(fakes, calls);
    wake(engine);
}

fn ask(card: u64, question: &str) -> Attempt {
    Attempt::board("ask_founder", json!({"card": card, "question": question}))
}

fn runs_on(fakes: &Fakes, card: u64) -> usize {
    fakes.agent.requests.lock().unwrap().iter().filter(|r| r.card == card).count()
}

fn last_prompt(fakes: &Fakes) -> String {
    fakes.agent.requests.lock().unwrap().last().unwrap().prompt.clone()
}

#[test]
fn a_question_for_the_founder_shows_on_the_card_and_in_the_morning_review() {
    let fakes = Fakes::new();
    ready_card(&fakes, 1);
    let mut engine = engine_on(&fakes);

    turn(&fakes, &mut engine, vec![ask(1, "Should export include archived cards?")]);

    let page = engine.card_page(1).unwrap();
    assert_eq!(page.questions.len(), 1);
    assert_eq!(page.questions[0].text, "Should export include archived cards?");
    assert_eq!(page.questions[0].to, Addressee::Founder);
    assert!(page.questions[0].answer.is_none());
    assert_eq!(engine.morning_review().questions, page.questions);
    // The page says which are the founder's to answer; the client does not work it out.
    assert_eq!(page.questions_for_founder, page.questions);
    assert!(page.questions_earlier.is_empty());
    assert!(engine.timeline(1).iter().any(|e| matches!(e.kind, TimelineKind::QuestionAsked { .. })));
}

#[test]
fn other_cards_carry_on_while_one_waits_for_the_founder() {
    let fakes = Fakes::new();
    ready_card(&fakes, 1);
    ready_card(&fakes, 2);
    let mut engine = engine_on(&fakes);
    turn(&fakes, &mut engine, vec![ask(1, "Which format?")]);

    turn(
        &fakes,
        &mut engine,
        vec![
            Attempt::board("start_worker", json!({"card": 1, "brief": "Go."})),
            Attempt::board("start_worker", json!({"card": 2, "brief": "Go."})),
        ],
    );

    assert_eq!(runs_on(&fakes, 1), 0);
    assert_eq!(runs_on(&fakes, 2), 1);
    assert!(engine.timeline(1).iter().any(|e| matches!(&e.kind, TimelineKind::ToolRefused { tool, .. } if tool == "start_worker")));
}

#[test]
fn the_founders_answer_wakes_the_orchestrator_and_the_card_continues() {
    let fakes = Fakes::new();
    ready_card(&fakes, 1);
    let mut engine = engine_on(&fakes);
    turn(&fakes, &mut engine, vec![ask(1, "Which format?")]);
    assert!(!engine.orchestrator_wanted());
    let id = engine.card_page(1).unwrap().questions[0].id;

    engine.dispatch(Command::AnswerQuestion { question: id, text: "CSV, please".into() }).unwrap();

    assert!(engine.orchestrator_wanted());
    assert!(engine.morning_review().questions.is_empty());
    assert_eq!(engine.card_page(1).unwrap().questions[0].answer.as_deref(), Some("CSV, please"));
    turn(&fakes, &mut engine, vec![Attempt::board("start_worker", json!({"card": 1, "brief": "Use CSV."}))]);
    let orchestrator_prompt = fakes.agent.requests.lock().unwrap()[1].prompt.clone();
    assert!(orchestrator_prompt.contains("CSV, please"), "{orchestrator_prompt}");
    // The answer is spent; what is left is the Worker it started having finished.
    assert!(engine.state().orchestrator.wakes.iter().all(|w| !w.founder && w.text.contains("Worker finished")));
    assert_eq!(runs_on(&fakes, 1), 1);
}

#[test]
fn an_answer_that_is_empty_or_to_nothing_is_refused() {
    let fakes = Fakes::new();
    ready_card(&fakes, 1);
    let mut engine = engine_on(&fakes);
    turn(&fakes, &mut engine, vec![ask(1, "Which format?")]);
    let id = engine.card_page(1).unwrap().questions[0].id;

    assert!(engine.dispatch(Command::AnswerQuestion { question: id, text: "  ".into() }).is_err());
    assert!(engine.dispatch(Command::AnswerQuestion { question: 99, text: "x".into() }).is_err());
    assert!(!engine.orchestrator_wanted());
}

#[test]
fn a_comment_wakes_the_orchestrator_and_reaches_it() {
    let fakes = Fakes::new();
    ready_card(&fakes, 1);
    let mut engine = engine_on(&fakes);
    turn(&fakes, &mut engine, vec![Attempt::board("read_board", json!({}))]);
    assert!(!engine.orchestrator_wanted());

    engine.dispatch(Command::AddComment { card: 1, text: "Do the login work first".into() }).unwrap();

    assert!(engine.orchestrator_wanted());
    turn(&fakes, &mut engine, vec![Attempt::board("read_board", json!({}))]);
    assert!(last_prompt(&fakes).contains("Do the login work first"));
    assert!(!engine.orchestrator_wanted());
}

#[test]
fn nothing_wakes_an_orchestrator_that_is_off() {
    let fakes = Fakes::new();
    ready_card(&fakes, 1);
    let mut engine = engine_on(&fakes);
    engine.dispatch(Command::SetOrchestrator { repo: "/repo".into(), enabled: false }).unwrap();

    engine.dispatch(Command::AddComment { card: 1, text: "hello".into() }).unwrap();

    assert!(!engine.orchestrator_wanted());
}

#[test]
fn a_worker_asks_the_orchestrator_which_answers_and_the_worker_hears_it() {
    let fakes = Fakes::new();
    ready_card(&fakes, 1);
    let mut engine = engine_on(&fakes);
    script(&fakes, vec![Attempt::board("start_worker", json!({"card": 1, "brief": "Go."}))]);
    script(&fakes, vec![Attempt::board("ask_orchestrator", json!({"question": "Tabs or spaces?"}))]);

    wake(&mut engine);

    let page = engine.card_page(1).unwrap();
    assert_eq!(page.questions.len(), 1);
    assert_eq!(page.questions[0].to, Addressee::Orchestrator);
    assert!(engine.orchestrator_wanted());
    let id = page.questions[0].id;
    // The founder is not asked.
    assert!(engine.morning_review().questions.is_empty());

    turn(&fakes, &mut engine, vec![Attempt::board("answer_worker", json!({"card": 1, "question": id, "answer": "Spaces"}))]);
    let prompt = fakes.agent.requests.lock().unwrap()[2].prompt.clone();
    assert!(prompt.contains("Tabs or spaces?"), "{prompt}");
    assert_eq!(engine.card_page(1).unwrap().questions[0].answer.as_deref(), Some("Spaces"));

    fakes.agent.scripted.lock().unwrap().push(ScriptedRun::clean("s", &["More"], 0.1, 1));
    engine.dispatch(Command::ResumeRun { card: 1, repo: "/repo".into() }).unwrap();
    let worker_prompt = last_prompt(&fakes);
    assert!(worker_prompt.contains("Spaces"), "{worker_prompt}");
}

#[test]
fn the_orchestrator_passes_a_workers_question_on_and_the_founders_answer_reaches_the_worker() {
    let fakes = Fakes::new();
    ready_card(&fakes, 1);
    let mut engine = engine_on(&fakes);
    script(&fakes, vec![Attempt::board("start_worker", json!({"card": 1, "brief": "Go."}))]);
    script(&fakes, vec![Attempt::board("ask_orchestrator", json!({"question": "Delete old exports?"}))]);
    wake(&mut engine);
    let worker_q = engine.card_page(1).unwrap().questions[0].id;

    turn(
        &fakes,
        &mut engine,
        vec![Attempt::board("ask_founder", json!({"card": 1, "question": "May the export delete old files?", "about": worker_q}))],
    );

    let review = engine.morning_review();
    assert_eq!(review.questions.len(), 1);
    assert_eq!(review.questions[0].text, "May the export delete old files?");
    engine.dispatch(Command::AnswerQuestion { question: review.questions[0].id, text: "No".into() }).unwrap();
    let page = engine.card_page(1).unwrap();
    let worker = page.questions.iter().find(|q| q.id == worker_q).unwrap();
    assert_eq!(worker.answer.as_deref(), Some("No"));
}

#[test]
fn each_actor_holds_only_its_own_question_tools() {
    let fakes = Fakes::new();
    ready_card(&fakes, 1);
    let mut engine = engine_on(&fakes);
    let call = |engine: &mut Engine, actor, tool: &str, input: serde_json::Value| {
        engine.dispatch(Command::ToolCall { actor, tool: tool.into(), input: input.to_string() }).unwrap();
        engine.timeline(1).iter().filter(|e| matches!(e.kind, TimelineKind::ToolRefused { .. })).count()
    };
    let worker = Actor::Worker { card: 1 };

    assert_eq!(call(&mut engine, worker, "ask_founder", json!({"card": 1, "question": "x"})), 1);
    assert_eq!(call(&mut engine, worker, "answer_worker", json!({"card": 1, "question": 1, "answer": "x"})), 2);
    assert!(engine.card_page(1).unwrap().questions.is_empty());
}

#[test]
fn a_second_question_waits_until_the_first_is_answered_and_a_bad_number_is_refused() {
    let fakes = Fakes::new();
    ready_card(&fakes, 1);
    let mut engine = engine_on(&fakes);

    turn(
        &fakes,
        &mut engine,
        vec![ask(1, "First?"), ask(1, "Second?"), Attempt::board("answer_worker", json!({"card": 1, "question": 42, "answer": "x"}))],
    );

    assert_eq!(engine.card_page(1).unwrap().questions.len(), 1);
    let refused = engine.timeline(1).iter().filter(|e| matches!(e.kind, TimelineKind::ToolRefused { .. })).count();
    assert_eq!(refused, 2);
}

/// Card 1's Worker has built it, and the Orchestrator asked about it before or after.
fn built_and_asked(fakes: &Fakes, engine: &mut Engine, asked_first: bool) {
    let start = Attempt::board("start_worker", json!({"card": 1, "brief": "Build it."}));
    let question = ask(1, "Which database should the tests use?");
    if asked_first {
        turn(fakes, engine, vec![question.clone()]);
        // The founder starts it themself rather than answering.
        fakes.agent.scripted.lock().unwrap().push(ScriptedRun::clean("w", &["Built it"], 0.1, 2));
        engine.dispatch(Command::StartRun { card: 1, repo: "/repo".into(), prompt: None }).unwrap();
    } else {
        script(fakes, vec![start]);
        fakes.agent.scripted.lock().unwrap().push(ScriptedRun::clean("w", &["Built it"], 0.1, 2));
        wake(engine);
        turn(fakes, engine, vec![question]);
    }
}

/// What `read_board` answers now.
fn board(fakes: &Fakes, engine: &mut Engine) -> String {
    script(fakes, vec![Attempt::board("read_board", json!({}))]);
    let events = engine.dispatch(Command::WakeOrchestrator { repo: "/repo".into() }).unwrap();
    events
        .into_iter()
        .find_map(|e| match e {
            factory_board_engine::Event::ToolAnswered { text, .. } => Some(text),
            _ => None,
        })
        .unwrap()
}

#[test]
fn work_that_settles_its_own_question_lets_it_run_proving_and_withdraws_the_question() {
    let fakes = Fakes::new();
    ready_card(&fakes, 1);
    let mut engine = engine_on(&fakes);
    built_and_asked(&fakes, &mut engine, true);
    assert_eq!(engine.founder_questions().len(), 1);
    assert!(board(&fakes, &mut engine).contains("\"recheck_your_question\":true"), "it is told to look again");

    turn(&fakes, &mut engine, vec![Attempt::board("run_proving", json!({"card": 1}))]);

    assert!(engine.founder_questions().is_empty(), "nothing is left for the founder to answer");
    assert!(engine.card_questions(1)[0].withdrawn);
    assert!(engine.timeline(1).iter().any(|e| e.text.contains("withdrew its question") && e.text.contains("Which database")));
    assert!(engine.timeline(1).iter().any(|e| e.kind == TimelineKind::ProvingStarted));
}

#[test]
fn it_does_not_go_past_its_own_question_while_nothing_has_happened_since() {
    let fakes = Fakes::new();
    ready_card(&fakes, 1);
    let mut engine = engine_on(&fakes);
    built_and_asked(&fakes, &mut engine, false);
    assert!(board(&fakes, &mut engine).contains("\"recheck_your_question\":false"));

    turn(&fakes, &mut engine, vec![Attempt::board("run_proving", json!({"card": 1}))]);

    assert_eq!(engine.founder_questions().len(), 1, "still waiting");
    assert!(engine.timeline(1).iter().any(|e| e.text.contains("nothing has run on it since you asked")));
}
