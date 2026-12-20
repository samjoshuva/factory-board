//! A finished build is never left standing because a wake was lost, and the Orchestrator is not
//! offered Cards it has no room to start.

use factory_board_engine::fakes::{Attempt, Fakes, ScriptedRun};
use factory_board_engine::blueprint::DEFAULT_BLUEPRINT;
use factory_board_engine::{Card, CardKind, Command, Engine, Phase, Plan, PlanState, ProofKind, Status};
use serde_json::json;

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
            phase: Phase::new("Building"),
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
                pr_group: vec![],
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
    engine.dispatch(Command::SetOrchestrator { repo: "/repo".into(), enabled: true }).unwrap();
    (fakes, engine)
}

fn turn(fakes: &Fakes, engine: &mut Engine, calls: Vec<Attempt>) -> Vec<(String, bool)> {
    let before = fakes.agent.replies().len();
    fakes.agent.scripted.lock().unwrap().push(ScriptedRun::attempting("orch", calls));
    engine.dispatch(Command::WakeOrchestrator { repo: "/repo".into() }).unwrap();
    fakes.agent.replies()[before..].iter().map(|r| (r.text.clone(), r.is_error)).collect()
}

fn unproved_wakes(engine: &Engine) -> usize {
    engine.state().orchestrator.wakes.iter().filter(|w| w.text.contains("nothing has proved it yet")).count()
}

#[test]
fn a_finished_build_nobody_proved_wakes_the_orchestrator_once_even_after_its_wake_was_spent() {
    let (fakes, mut engine) = board("");
    let orchestrator = ScriptedRun::attempting("orch", vec![Attempt::board("start_worker", json!({"card": 7, "brief": "Build it."}))]);
    fakes.agent.scripted.lock().unwrap().extend([orchestrator, ScriptedRun::clean("w", &["built"], 0.1, 3)]);
    engine.dispatch(Command::WakeOrchestrator { repo: "/repo".into() }).unwrap();
    // A turn that reads the board and ends without proving it spends every wake it was given.
    turn(&fakes, &mut engine, vec![Attempt::board("read_board", json!({}))]);
    assert!(engine.state().orchestrator.wakes.is_empty(), "{:?}", engine.state().orchestrator.wakes);

    engine.dispatch(Command::CheckWaits).unwrap();
    assert_eq!(unproved_wakes(&engine), 1);
    let text = engine.state().orchestrator.wakes.iter().find(|w| w.text.contains("nothing has proved")).unwrap().text.clone();
    assert!(text.contains("#7"), "{text}");

    // Told once: another pass adds nothing.
    engine.dispatch(Command::CheckWaits).unwrap();
    assert_eq!(unproved_wakes(&engine), 1);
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

/// A board where the routine moves are the rules', with the Orchestrator on and nothing for it to do.
fn by_rules() -> (Fakes, Engine) {
    let (fakes, mut engine) = board("[autopilot]\nroutine_by_rules = true\n\n[limits]\nconcurrency = 2\n");
    let mut agent = fakes.agent.scripted.lock().unwrap();
    agent.push(ScriptedRun::clean("w", &["built"], 0.1, 3));
    agent.push(ScriptedRun::judging(&[(1, factory_board_engine::Verdict::Shows, "ok")], 0.0));
    drop(agent);
    fakes.agent.reviewer_finds_nothing();
    // Spend what the turn the founder turning it on would start; it has nothing to do.
    engine.dispatch(Command::SetOrchestrator { repo: "/repo".into(), enabled: true }).unwrap();
    engine.state().orchestrator.wakes.len();
    (fakes, engine)
}

#[test]
fn by_the_rules_a_planned_card_is_started_built_and_proved_with_no_orchestrator_turn() {
    let (fakes, mut engine) = by_rules();

    let ready = engine.take_ready_jobs();
    // Both planned cards may start, two slots: both are started, none by the Orchestrator.
    assert_eq!(ready.jobs.len(), 2, "{:?}", ready.jobs.len());
    let mut job = ready.jobs.into_iter().next().unwrap();
    let mut chain = 0;
    loop {
        let report = job.execute(&mut |_| {}, &mut |_| vec![]);
        let finished = engine.finish_job(&job, report).unwrap();
        chain += 1;
        match finished.next.into_iter().next() {
            Some(next) => job = next,
            None => break,
        }
    }

    assert!(chain >= 2, "the build was followed by proving: {chain}");
    assert!(engine.state().proving.get(&7).is_some_and(|p| !p.runs.is_empty()), "card 7 was proved");
    assert!(engine.state().orchestrator.last_turn_at.is_none(), "no Orchestrator turn ran");
    let _ = fakes;
    assert!(
        !engine.state().orchestrator.wakes.iter().any(|w| w.text.contains("finished")),
        "a finished Worker is not news by the rules: {:?}",
        engine.state().orchestrator.wakes
    );
}

#[test]
fn by_the_rules_a_finished_build_nobody_proved_is_proved_by_the_board_not_announced() {
    let (fakes, mut engine) = by_rules();
    let ready = engine.take_ready_jobs();
    // The build ends while the file does not yet say "by the rules" (the wake is lost, as when the
    // Orchestrator was switched off), and the proving that would follow is never started.
    fakes.repo.put("factory.toml", FACTORY);
    let build = ready.jobs.into_iter().find(|j| j.card() == Some(7)).unwrap();
    let report = build.execute(&mut |_| {}, &mut |_| vec![]);
    let _lost = engine.finish_job(&build, report).unwrap();
    fakes.repo.put("factory.toml", &format!("{FACTORY}\n[autopilot]\nroutine_by_rules = true\n"));

    let again = engine.take_ready_jobs();

    assert!(again.jobs.iter().any(|j| j.card() == Some(7)), "the board proves it itself");
}
