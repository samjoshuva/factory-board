//! With the Orchestrator off, what a working agent asks goes straight to the person, and the answer
//! starts its work again.

use factory_board_engine::fakes::{Attempt, Fakes, ScriptedRun};
use factory_board_engine::blueprint::DEFAULT_BLUEPRINT;
use factory_board_engine::{Card, CardKind, Command, Engine, Phase, Plan, PlanState, ProofKind, Status};
use serde_json::json;

const BODY: &str = "Export the board.\n\n## Acceptance criteria\n\n1. Export writes a file\n";
const FACTORY: &str = "[repo]\nbase_branch = \"main\"\n\n[[checks]]\nname = \"tests\"\ncommand = \"cargo test\"\n";

/// A board with card #7 waiting to start the build under `blueprint`, with an approved plan.
fn board(blueprint: &str) -> (Fakes, Engine) {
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
                decisions: vec![], pr_group: vec![],
                state: PlanState::Approved,
                notes: vec![],
                approved_at: Some(1),
            },
        );
        state.waiting_order.push(7);
    }
    fakes.agent.reviewer_finds_nothing();
    let mut engine = Engine::new(fakes.ports(100)).unwrap();
    engine.dispatch(Command::ConnectFolder { folder: "/repo".into() }).unwrap();
    (fakes, engine)
}

/// The Orchestrator has spent its day's money, so it cannot take a turn.
fn spent(engine: &mut Engine, fakes: &Fakes) {
    let mut run = ScriptedRun::attempting("o", vec![Attempt::board("read_board", json!({}))]);
    run.messages.push(factory_board_engine::ports::AgentMessage::Usage { cost_usd: 6.0, turns: 1 });
    fakes.agent.scripted.lock().unwrap().push(run);
    engine.dispatch(Command::WakeOrchestrator { repo: "/repo".into() }).unwrap();
}

/// The founder starts the build, whose agent asks `questions` and stops.
fn asks(fakes: &Fakes, engine: &mut Engine, questions: &[&str]) {
    let calls = questions.iter().map(|q| Attempt::board("ask_orchestrator", json!({ "question": q }))).collect();
    fakes.agent.scripted.lock().unwrap().push(ScriptedRun::attempting("s", calls));
    engine.dispatch(Command::StartRun { card: 7, repo: "/repo".into(), prompt: None }).unwrap();
}

fn at(engine: &Engine) -> (String, Status) {
    (engine.state().cards[0].phase.to_string(), engine.state().cards[0].status)
}

fn answer(engine: &mut Engine, text: &str) {
    let question = engine.card_page(7).unwrap().questions_for_founder[0].id;
    engine.dispatch(Command::AnswerQuestion { question, text: text.into() }).unwrap();
}

/// A Docs step after Build, which a finished build would go on to by itself.
fn with_docs() -> String {
    format!("{}\n\n[[blueprints.software.steps]]\nname = \"Docs\"\n", DEFAULT_BLUEPRINT.trim_end())
}

#[test]
fn a_question_goes_to_the_person_and_holds_the_card_where_it_is() {
    let (fakes, mut engine) = board(&with_docs());
    spent(&mut engine, &fakes);

    asks(&fakes, &mut engine, &["Which export format?"]);

    let open: Vec<String> = engine.card_page(7).unwrap().questions_for_founder.into_iter().map(|q| q.text).collect();
    assert_eq!(open, ["Which export format?"]);
    assert_eq!(at(&engine), ("Build".into(), Status::NeedsYou));
    assert_eq!(engine.morning_review().questions.len(), 1);
}

#[test]
fn the_answer_starts_the_work_again_and_the_agent_reads_it() {
    let (fakes, mut engine) = board(&with_docs());
    spent(&mut engine, &fakes);
    asks(&fakes, &mut engine, &["Which export format?", "Which folder?"]);

    answer(&mut engine, "CSV, please.");
    assert_eq!(at(&engine), ("Build".into(), Status::NeedsYou), "one is still open");
    answer(&mut engine, "Downloads.");
    assert_eq!(at(&engine), ("Build".into(), Status::Idle));

    fakes.agent.scripted.lock().unwrap().push(ScriptedRun::clean("s", &["built"], 0.1, 3));
    engine.dispatch(Command::ResumeRun { card: 7, repo: "/repo".into() }).unwrap();

    let prompt = fakes.agent.requests.lock().unwrap().last().unwrap().prompt.clone();
    for part in ["Which export format?", "CSV, please.", "Which folder?", "Downloads."] {
        assert!(prompt.contains(part), "{part}: {prompt}");
    }
    assert_eq!(at(&engine).0, "Docs", "finished, it goes on");
}

#[test]
fn the_question_is_for_the_orchestrator_to_answer_first() {
    let (fakes, mut engine) = board(&with_docs());
    asks(&fakes, &mut engine, &["Which export format?"]);
    assert!(engine.founder_questions().is_empty());
    assert!(engine.orchestrator_wanted());
}
