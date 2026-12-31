//! A finished build is never left standing because a wake was lost, and the Orchestrator is not
//! offered Cards it has no room to start.

mod support;

use factory_board_engine::fakes::{Attempt, Fakes, ScriptedRun};
use factory_board_engine::blueprint::DEFAULT_BLUEPRINT;
use factory_board_engine::{Card, CardKind, Command, Engine, Phase, Plan, PlanState, ProofKind, Status};
use serde_json::json;
use support::run_on;

const FACTORY: &str = "[repo]\nbase_branch = \"main\"\n\n[[checks]]\nname = \"tests\"\ncommand = \"cargo test\"\n";

fn board(limits: &str) -> (Fakes, Engine) {
    let fakes = Fakes::new();
    fakes.repo.put("factory.toml", &format!("{FACTORY}\n{limits}"));
    fakes.repo.put("blueprint.toml", DEFAULT_BLUEPRINT);
    {
        let mut state = fakes.store.saved.lock().unwrap();
        state.cards.push(Card {
            id: 7,
            title: "Export".into(),
            phase: Phase::new("Build"),
            waiting: true,
            status: Status::Idle,
            kind: CardKind::Ticket,
            created_at: 0,
            origin: Default::default(),
        });
        state.github.issues.entry(7).or_default().body = "Export.\n\n## Acceptance criteria\n\n1. Export writes a file\n".into();
        state.plans.insert(
            7,
            Plan {
                summary: "Write it".into(),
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
        let mut second = state.cards[0].clone();
        second.id = 8;
        state.cards.push(second);
        state.github.issues.entry(8).or_default().body = "Import.\n\n## Acceptance criteria\n\n1. Import reads a file\n".into();
        let plan = state.plans[&7].clone();
        state.plans.insert(8, plan);
        state.waiting_order.push(8);
    }
    fakes.agent.reviewer_finds_nothing();
    let mut engine = Engine::new(fakes.ports(100)).unwrap();
    engine.dispatch(Command::ConnectFolder { folder: "/repo".into() }).unwrap();
    (fakes, engine)
}

fn turn(fakes: &Fakes, engine: &mut Engine, calls: Vec<Attempt>) -> Vec<(String, bool)> {
    let before = fakes.agent.replies().len();
    fakes.agent.scripted.lock().unwrap().push(ScriptedRun::attempting("orch", calls));
    engine.dispatch(Command::WakeOrchestrator { repo: "/repo".into() }).unwrap();
    fakes.agent.replies()[before..].iter().map(|r| (r.text.clone(), r.is_error)).collect()
}

#[test]
fn it_is_not_offered_cards_to_start_when_there_is_no_room() {
    let start_then_read = || vec![Attempt::board("start_worker", json!({"card": 7, "brief": "Build it."})), Attempt::board("read_board", json!({}))];

    let (fakes, mut engine) = board("[limits]\nconcurrency = 2\n");
    let open = turn(&fakes, &mut engine, start_then_read()).remove(1).0;
    assert!(open.contains("\"can_start_now\":[8]"), "{open}");

    let (fakes, mut engine) = board("[limits]\nconcurrency = 1\n");
    let full = turn(&fakes, &mut engine, start_then_read()).remove(1).0;
    assert!(full.contains("\"free_slots\":0") && full.contains("\"can_start_now\":[]"), "{full}");
}

fn builds(fakes: &Fakes, n: usize) {
    fakes.agent.reviewer_finds_nothing();
    let mut scripted = fakes.agent.scripted.lock().unwrap();
    for _ in 0..n {
        scripted.push(ScriptedRun::clean("w", &["built"], 0.1, 3));
    }
}

fn orchestrator_turns(fakes: &Fakes) -> usize {
    fakes.agent.requests.lock().unwrap().iter().filter(|r| r.card == factory_board_engine::ORCHESTRATOR_RUN).count()
}

#[test]
fn approved_cards_are_started_built_and_checked_with_no_orchestrator_turn() {
    let (fakes, mut engine) = board("[limits]\nconcurrency = 2\n");
    builds(&fakes, 2);

    run_on(&mut engine);

    for card in [7, 8] {
        assert!(engine.state().proving[&card].runs[0].passed, "{card}");
        assert_eq!(engine.state().cards.iter().find(|c| c.id == card).unwrap().status, Status::NeedsYou, "waits for the person");
    }
    assert_eq!(orchestrator_turns(&fakes), 0);
}

#[test]
fn a_failed_check_sends_the_work_back_and_stops_at_the_limit_with_no_orchestrator_turn() {
    let (fakes, mut engine) = board("[limits]\nconcurrency = 1\nretries = 1\n");
    fakes.worktrees.script_check("cargo test", false, "error: broken {run}");
    engine.dispatch(Command::SetLater { card: 8, later: true }).unwrap();
    builds(&fakes, 2);

    run_on(&mut engine);

    let requests = fakes.agent.requests.lock().unwrap().clone();
    let work: Vec<_> = requests.iter().filter(|r| r.card == 7 && !r.gate.read_only).collect();
    assert_eq!(work.len(), 2, "one retry");
    assert_eq!(work[1].resume_session.as_deref(), Some("w"), "the same session carries on");
    assert!(work[1].prompt.contains("error: broken"), "{}", work[1].prompt);
    assert!(engine.state().proving[&7].stopped.as_deref().unwrap().contains("retry limit"));
    assert_eq!(orchestrator_turns(&fakes), 0);
}

#[test]
fn a_finished_build_whose_checks_never_started_is_checked_by_the_board() {
    let (fakes, mut engine) = board("[limits]\nconcurrency = 1\n");
    builds(&fakes, 1);
    // The app closed between the build and its checks.
    let build = engine.take_ready_jobs().jobs.remove(0);
    let report = build.execute(&mut |_| {}, &mut |_| vec![]);
    engine.finish_job_alone(&build, report).unwrap();
    let mut engine = Engine::new(fakes.ports(200)).unwrap();
    engine.dispatch(Command::SetLater { card: 8, later: true }).unwrap();

    run_on(&mut engine);

    assert!(engine.state().proving[&7].runs[0].passed);
}

#[test]
fn a_failed_run_is_news_for_the_orchestrator_and_a_clean_one_is_not() {
    let (fakes, mut engine) = board("[limits]\nconcurrency = 1\n");
    let mut crashed = ScriptedRun::clean("w", &[], 0.1, 1);
    crashed.outcome = factory_board_engine::ports::RunOutcome::Failed { reason: "it crashed".into() };
    fakes.agent.scripted.lock().unwrap().push(crashed);
    engine.dispatch(Command::StartRun { card: 7, repo: "/repo".into(), prompt: None }).unwrap();
    assert!(engine.state().orchestrator.wakes.iter().any(|w| w.text.contains("#7") && w.text.contains("failed")));
}

#[test]
fn a_board_from_before_it_was_always_there_loads_and_gets_the_daily_limit() {
    let (fakes, _) = board("");
    let mut saved = serde_json::to_value(fakes.store.saved.lock().unwrap().clone()).unwrap();
    saved["orchestrator"]["enabled"] = json!(false);
    saved["orchestrator"]["settings"]["daily_limit_usd"] = json!(null);
    *fakes.store.saved.lock().unwrap() = serde_json::from_value(saved.clone()).unwrap();
    assert_eq!(Engine::new(fakes.ports(100)).unwrap().orchestrator_status().daily_limit_usd, Some(5.0));

    // Clearing the limit is the founder's choice, and it is kept.
    saved["orchestrator"].as_object_mut().unwrap().remove("enabled");
    *fakes.store.saved.lock().unwrap() = serde_json::from_value(saved).unwrap();
    assert_eq!(Engine::new(fakes.ports(100)).unwrap().orchestrator_status().daily_limit_usd, None);
}

#[test]
fn a_project_file_that_still_sets_the_old_rule_loads() {
    let (fakes, mut engine) = board("[autopilot]\nroutine_by_rules = true\n");
    builds(&fakes, 1);
    assert_eq!(engine.take_ready_jobs().jobs.len(), 1);
}
