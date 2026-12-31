//! The job lifecycle: what follows a finished job is the engine's to say. A build is followed by
//! its proving, and a failed proving sends the agent back to work until it passes. The same chain
//! runs inside `dispatch` (`RunChain`) and one job at a time the way the shell runs it.

use factory_board_engine::fakes::{Fakes, ScriptedRun};
use factory_board_engine::{Card, Command, Engine, Event, Phase, Plan, PlanState, Status, Verdict};

const FACTORY_TOML: &str = "[repo]\nbase_branch = \"main\"\n\n[[checks]]\nname = \"build\"\ncommand = \"cargo build\"\n\n[limits]\nretries = 2\n";
const BODY: &str = "Export the board.\n\n## Acceptance criteria\n\n1. Export writes a file\n";

fn board(fakes: &Fakes) -> Engine {
    fakes.repo.put("factory.toml", FACTORY_TOML);
    {
        let mut state = fakes.store.saved.lock().unwrap();
        state.cards.push(Card {
            id: 7,
            title: "Export".into(),
            phase: Phase::new("Build"),
            waiting: true,
            status: Status::Idle,
            kind: Default::default(),
            created_at: 0,
            origin: Default::default(),
        });
        state.github.issues.entry(7).or_default().body = BODY.into();
        state.plans.insert(
            7,
            Plan {
                summary: "Add export".into(),
                proof_kinds: vec![],
                criteria: vec![],
                split: Default::default(),
                decisions: vec![], pr_group: vec![],
                state: PlanState::Approved,
                notes: vec![],
                approved_at: Some(1),
            },
        );
    }
    Engine::new(fakes.ports(100)).unwrap()
}

fn script_a_build_and_its_judging(fakes: &Fakes, session: &str) {
    let mut agent = fakes.agent.scripted.lock().unwrap();
    agent.push(ScriptedRun::clean(session, &["Built it"], 0.1, 3));
    agent.push(ScriptedRun::judging(&[(1, Verdict::Shown, "ok")], 0.0));
}

fn here(engine: &Engine) -> (Phase, Status) {
    let c = engine.state().cards.iter().find(|c| c.id == 7).unwrap();
    (c.phase.clone(), c.status)
}

#[test]
fn a_clean_build_goes_on_to_proving_without_anyone_asking() {
    let fakes = Fakes::new();
    let mut engine = board(&fakes);
    script_a_build_and_its_judging(&fakes, "s1");
    fakes.agent.reviewer_finds_nothing();

    engine.dispatch(Command::RunChain { card: 7, repo: "/repo".into(), prompt: None, resume: false }).unwrap();

    assert!(engine.state().proving.get(&7).is_some_and(|p| !p.runs.is_empty()), "its checks ran");
    assert_ne!(here(&engine).0, Phase::new("Build"));
}

#[test]
fn a_failed_proving_sends_the_agent_back_and_the_card_is_proved_again() {
    let fakes = Fakes::new();
    let mut engine = board(&fakes);
    // The check fails in the worktree, passes on a clean base: the card's own fault.
    fakes.worktrees.script_check("cargo build", false, "boom");
    script_a_build_and_its_judging(&fakes, "s1");
    fakes.agent.reviewer_finds_nothing();

    let events = engine.dispatch(Command::RunChain { card: 7, repo: "/repo".into(), prompt: None, resume: false }).unwrap();

    let started = events.iter().filter(|e| matches!(e, Event::RunStarted { .. })).count();
    let proved = events.iter().filter(|e| matches!(e, Event::ProvingEnded { .. })).count();
    assert!(started >= 2, "the agent went back to work after the failure: {events:?}");
    assert!(proved >= 2, "and the card was proved again: {events:?}");
}

#[test]
fn one_job_at_a_time_the_engine_names_each_follow_up() {
    let fakes = Fakes::new();
    let mut engine = board(&fakes);
    script_a_build_and_its_judging(&fakes, "s1");
    fakes.agent.reviewer_finds_nothing();

    // What the shell does: take a job, run it with no engine held, record it, take what follows.
    let build = engine.start_build(7, "/repo", None, false).unwrap();
    assert_eq!(here(&engine).1, Status::Running);
    let report = build.execute(&mut |_| {}, &mut |_| vec![]);
    let finished = engine.finish_job(&build, report).unwrap();

    assert_eq!(finished.next.len(), 1, "proving follows a clean build");
    assert_eq!(finished.next[0].card(), Some(7));
    let proving = &finished.next[0];
    let report = proving.execute(&mut |_| {}, &mut |_| vec![]);
    let done = engine.finish_job(proving, report).unwrap();
    assert!(done.next.is_empty(), "nothing follows a proving that passed");
}

#[test]
fn a_job_that_cannot_follow_on_puts_the_card_in_front_of_the_founder() {
    let fakes = Fakes::new();
    let mut engine = board(&fakes);
    script_a_build_and_its_judging(&fakes, "s1");
    let build = engine.start_build(7, "/repo", None, false).unwrap();
    // The project file is gone by the time the build ends: proving cannot be prepared.
    fakes.repo.put("factory.toml", "this is not a project file");
    let report = build.execute(&mut |_| {}, &mut |_| vec![]);
    let finished = engine.finish_job(&build, report).unwrap();

    assert!(finished.next.is_empty());
    assert_eq!(here(&engine).1, Status::NeedsYou);
    assert!(engine.timeline(7).iter().any(|t| t.text.contains("could not go on")), "the reason is on the card");
}
