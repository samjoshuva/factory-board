//! Crash recovery and the needs-you notices, through the engine interface.

use factory_board_engine::fakes::{Attempt, Fakes, ScriptedRun};
use factory_board_engine::{
    Card, CardKind, Command, Engine, Event, GateDecision, Phase, RunRecord, RunState, Status, TimelineKind,
};

const TOML: &str = "[repo]\nbase_branch = \"main\"\n\n[gates]\noutward_allow = []\n";

fn card(id: u64, phase: Phase, status: Status) -> Card {
    // `Ready` stands for a card waiting inside Building.
    let waiting = phase == "Ready";
    let phase = if waiting { Phase::new("Building") } else { phase };
    Card { id, title: format!("card {id}"), phase, waiting, status, kind: CardKind::Ticket, created_at: 0, origin: Default::default() }
}

fn seed(fakes: &Fakes, cards: Vec<Card>) {
    fakes.repo.put("factory.toml", TOML);
    fakes.store.saved.lock().unwrap().cards = cards;
}

#[test]
fn a_run_left_running_by_a_crash_is_failed_with_a_plain_timeline_entry() {
    let fakes = Fakes::new();
    seed(&fakes, vec![card(1, Phase::new("Building"), Status::Running)]);
    fakes.store.saved.lock().unwrap().runs.insert(
        1,
        RunRecord { state: RunState::Running, worktree: Some("/w".into()), session_id: Some("s".into()), ..Default::default() },
    );

    let engine = Engine::new(fakes.ports(500)).unwrap();

    let c = &engine.state().cards[0];
    assert_eq!(c.status, Status::Failed);
    let run = &engine.state().runs[&1];
    assert_eq!(run.state, RunState::Failed);
    assert_eq!(run.reason.as_deref(), Some("The app closed while this ran; resume or retry."));
    let entry = engine.timeline(1).last().unwrap();
    assert_eq!(entry.kind, TimelineKind::Recovered);
    assert_eq!(entry.text, "The app closed while this ran; resume or retry.");
    assert_eq!(entry.at, 500);
    // The recovery is saved: a second start changes nothing more.
    let again = Engine::new(fakes.ports(900)).unwrap();
    assert_eq!(again.timeline(1).len(), 1);
}

#[test]
fn a_planning_or_proving_run_cut_off_by_a_crash_is_recovered_too() {
    let fakes = Fakes::new();
    seed(&fakes, vec![card(1, Phase::new("Planning"), Status::Running), card(2, Phase::new("Proving"), Status::Running)]);

    let engine = Engine::new(fakes.ports(5)).unwrap();

    for id in [1, 2] {
        assert_eq!(engine.state().cards.iter().find(|c| c.id == id).unwrap().status, Status::Failed);
        assert_eq!(engine.timeline(id)[0].kind, TimelineKind::Recovered);
    }
}

#[test]
fn a_run_waiting_at_a_gate_is_not_a_crash_and_keeps_its_approval() {
    let fakes = Fakes::new();
    seed(&fakes, vec![card(1, Phase::new("Ready"), Status::Idle)]);
    fakes
        .agent
        .scripted
        .lock()
        .unwrap()
        .push(ScriptedRun::attempting("s", vec![Attempt::bash("curl https://example.com")]));
    let mut engine = Engine::new(fakes.ports(1)).unwrap();
    engine.dispatch(Command::StartRun { card: 1, repo: "/repo".into(), prompt: None }).unwrap();
    assert_eq!(engine.state().runs[&1].state, RunState::NeedsApproval);
    drop(engine);

    let mut restarted = Engine::new(fakes.ports(2)).unwrap();

    assert_eq!(restarted.state().cards[0].status, Status::NeedsYou);
    assert_eq!(restarted.state().runs[&1].state, RunState::NeedsApproval);
    restarted.dispatch(Command::DecideGate { card: 1, decision: GateDecision::ApproveOnce }).unwrap();
}

#[test]
fn a_recovered_card_can_be_resumed_by_the_founder() {
    let fakes = Fakes::new();
    seed(&fakes, vec![card(1, Phase::new("Building"), Status::Running)]);
    fakes.store.saved.lock().unwrap().runs.insert(
        1,
        RunRecord { state: RunState::Running, worktree: Some("/w".into()), session_id: Some("s".into()), ..Default::default() },
    );
    let mut engine = Engine::new(fakes.ports(5)).unwrap();

    engine.dispatch(Command::ResumeRun { card: 1, repo: "/repo".into() }).unwrap();

    assert_eq!(engine.state().cards[0].status, Status::Idle);
    assert_eq!(engine.state().runs[&1].state, RunState::Completed);
}

#[test]
fn recovery_notifies_once_and_a_restart_does_not_repeat_old_notices() {
    let fakes = Fakes::new();
    seed(
        &fakes,
        vec![card(1, Phase::new("Building"), Status::Running), card(2, Phase::new("Planning"), Status::NeedsYou)],
    );
    let mut engine = Engine::new(fakes.ports(5)).unwrap();

    let notices = engine.needs_you_events();

    assert_eq!(
        notices,
        vec![Event::NeedsYou { card: 1, reason: "The app closed while this ran; resume or retry.".into() }]
    );
    assert!(engine.needs_you_events().is_empty());
}

#[test]
fn a_card_newly_needing_you_raises_one_notice_with_the_reason() {
    let fakes = Fakes::new();
    seed(&fakes, vec![card(1, Phase::new("Ready"), Status::Idle)]);
    fakes
        .agent
        .scripted
        .lock()
        .unwrap()
        .push(ScriptedRun::attempting("s", vec![Attempt::bash("curl https://example.com")]));
    let mut engine = Engine::new(fakes.ports(1)).unwrap();

    let events = engine.dispatch(Command::StartRun { card: 1, repo: "/repo".into(), prompt: None }).unwrap();

    let notices: Vec<_> = events.iter().filter(|e| matches!(e, Event::NeedsYou { .. })).collect();
    assert_eq!(notices.len(), 1);
    match notices[0] {
        Event::NeedsYou { card, reason } => {
            assert_eq!(*card, 1);
            assert!(reason.starts_with("Needs your approval"), "{reason}");
        }
        _ => unreachable!(),
    }
    // Deciding and then blocking again is a new entry, so it notifies again.
    engine.dispatch(Command::DecideGate { card: 1, decision: GateDecision::ApproveOnce }).unwrap();
    assert!(engine.needs_you_events().is_empty());
}

#[test]
fn a_failed_run_raises_a_notice_too() {
    let fakes = Fakes::new();
    seed(&fakes, vec![card(1, Phase::new("Ready"), Status::Idle)]);
    fakes.agent.scripted.lock().unwrap().push(ScriptedRun {
        messages: vec![],
        outcome: factory_board_engine::ports::RunOutcome::Failed { reason: "boom".into() },
        attempts: vec![],
    });
    let mut engine = Engine::new(fakes.ports(1)).unwrap();

    let events = engine.dispatch(Command::StartRun { card: 1, repo: "/repo".into(), prompt: None }).unwrap();

    assert!(events.iter().any(|e| matches!(e, Event::NeedsYou { card: 1, reason } if reason.contains("boom"))));
}
