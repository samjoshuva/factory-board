//! Agent runs through the engine interface: scripted fake runner, fake worktrees.

use std::cell::RefCell;

use factory_board_engine::fakes::{Fakes, ScriptedRun};
use factory_board_engine::ports::{AgentMessage, RunOutcome};
use factory_board_engine::{Card, Command, Engine, Event, Phase, RunState, Status};

const FACTORY_TOML: &str = r#"
[repo]
base_branch = "main"

[worktree]
setup = ["createdb {db}", "pnpm install"]
teardown = ["dropdb --if-exists {db}"]

[limits]
cost_usd_per_card = 5.0
max_turns_per_card = 30
"#;

fn ready_card(fakes: &Fakes, id: u64) {
    fakes.store.saved.lock().unwrap().cards.push(Card {
        id,
        title: "Add dark mode".into(),
        phase: Phase::new("Building"), waiting: true,
        status: Status::Idle,
        kind: Default::default(),
        created_at: 0, origin: Default::default(),
    });
    fakes.repo.put("factory.toml", FACTORY_TOML);
}

fn start(card: u64) -> Command {
    Command::StartRun { card, repo: "/repo".into(), prompt: None }
}

#[test]
fn a_card_runs_end_to_end_in_its_own_worktree_with_live_progress() {
    let fakes = Fakes::new();
    ready_card(&fakes, 7);
    fakes.agent.scripted.lock().unwrap().push(ScriptedRun::clean(
        "sess-1",
        &["Reading the issue", "Editing theme.css"],
        0.42,
        6,
    ));
    let mut engine = Engine::new(fakes.ports(1)).unwrap();

    let live = RefCell::new(vec![]);
    let events = engine
        .dispatch_with(start(7), &mut |e| live.borrow_mut().push(e.clone()))
        .unwrap();

    // Progress was delivered as it happened, and is also in the returned events.
    let progress: Vec<_> = live
        .borrow()
        .iter()
        .filter_map(|e| match e {
            Event::RunProgress { card: 7, text } => Some(text.clone()),
            _ => None,
        })
        .collect();
    assert_eq!(progress, vec!["Reading the issue", "Editing theme.css"]);
    assert_eq!(*live.borrow(), events);

    // The run happened in the card's own worktree, with setup run inside it.
    assert_eq!(fakes.agent.requests.lock().unwrap()[0].cwd, "/fake/worktrees/card-7");
    assert_eq!(fakes.worktrees.databases(), vec!["factory_card_7"]);
    assert!(fakes
        .worktrees
        .commands()
        .contains(&"/fake/worktrees/card-7: pnpm install".to_string()));

    let run = &engine.state().runs[&7];
    assert_eq!(run.state, RunState::Completed);
    assert_eq!(run.session_id.as_deref(), Some("sess-1"));
    assert_eq!(run.progress, vec!["Reading the issue", "Editing theme.css"]);
    let card = &engine.state().cards[0];
    assert_eq!((card.phase.clone(), card.status), (Phase::new("Building"), Status::Idle));
}

fn stopped_run() -> ScriptedRun {
    ScriptedRun {
        messages: vec![
            AgentMessage::Session { id: "sess-1".into() },
            AgentMessage::Progress { text: "Halfway".into() },
            AgentMessage::Usage { cost_usd: 1.0, turns: 4 },
        ],
        outcome: RunOutcome::Stopped,
        attempts: vec![],
    }
}

fn resume() -> Command {
    Command::ResumeRun { card: 7, repo: "/repo".into() }
}

#[test]
fn a_stopped_run_resumes_from_its_stored_session_in_the_same_worktree() {
    let fakes = Fakes::new();
    ready_card(&fakes, 7);
    fakes.agent.scripted.lock().unwrap().push(stopped_run());
    fakes.agent.scripted.lock().unwrap().push(ScriptedRun::clean("sess-1", &["Finishing"], 1.8, 3));
    let mut engine = Engine::new(fakes.ports(1)).unwrap();

    engine.dispatch(start(7)).unwrap();
    assert_eq!(engine.state().runs[&7].state, RunState::Stopped);
    assert_eq!(engine.state().cards[0].status, Status::Idle);

    let events = engine.dispatch(resume()).unwrap();

    let requests = fakes.agent.requests.lock().unwrap();
    assert_eq!(requests[1].resume_session.as_deref(), Some("sess-1"));
    assert_eq!(requests[1].cwd, "/fake/worktrees/card-7");
    // Spend and turns so far are taken off what the resumed call may use.
    assert_eq!(requests[1].max_budget_usd, Some(4.0));
    assert_eq!(requests[1].max_turns, Some(26));
    // No second worktree, and setup is not run again.
    assert_eq!(fakes.worktrees.worktrees().len(), 1);
    assert_eq!(fakes.worktrees.commands().iter().filter(|c| c.ends_with("pnpm install")).count(), 1);
    assert!(events.iter().any(|e| matches!(e, Event::RunStarted { resumed: true, .. })));
    let run = &engine.state().runs[&7];
    assert_eq!(run.state, RunState::Completed);
    assert_eq!(run.turns, 7);
    assert_eq!(run.progress, vec!["Halfway", "Finishing"]);
}

#[test]
fn a_run_with_nothing_to_resume_is_refused_in_plain_words() {
    let fakes = Fakes::new();
    ready_card(&fakes, 7);
    let mut engine = Engine::new(fakes.ports(1)).unwrap();

    let err = engine.dispatch(resume()).unwrap_err();

    assert!(err.to_string().contains("no run to resume"), "{err}");
}

#[test]
fn the_cost_cap_stops_a_run_and_says_why() {
    let fakes = Fakes::new();
    ready_card(&fakes, 7);
    fakes.agent.scripted.lock().unwrap().push(ScriptedRun {
        messages: vec![
            AgentMessage::Session { id: "s".into() },
            AgentMessage::Usage { cost_usd: 3.0, turns: 5 },
            AgentMessage::Progress { text: "streams".into() },
            AgentMessage::Usage { cost_usd: 5.5, turns: 8 },
            AgentMessage::Progress { text: "never reached".into() },
        ],
        outcome: RunOutcome::Completed,
        attempts: vec![],
    });
    let mut engine = Engine::new(fakes.ports(1)).unwrap();

    let events = engine.dispatch(start(7)).unwrap();

    let reason = match events.last() {
        Some(Event::RunEnded { state: RunState::CapReached, reason: Some(r), .. }) => r.clone(),
        other => panic!("expected a cap stop, got {other:?}"),
    };
    assert!(reason.contains("$5.50") && reason.contains("$5.00"), "{reason}");
    assert!(reason.contains("cost_usd_per_card"), "{reason}");
    assert_eq!(engine.state().runs[&7].progress, vec!["streams"]);
    assert_eq!(engine.state().cards[0].status, Status::NeedsYou);
    assert_eq!(engine.state().runs[&7].cost_usd, 5.5);
    assert_eq!(engine.state().runs[&7].reason.as_deref(), Some(reason.as_str()));
}

#[test]
fn the_turn_cap_stops_a_run_and_says_why() {
    let fakes = Fakes::new();
    ready_card(&fakes, 7);
    fakes.agent.scripted.lock().unwrap().push(ScriptedRun::clean("s", &[], 1.0, 30));
    let mut engine = Engine::new(fakes.ports(1)).unwrap();

    engine.dispatch(start(7)).unwrap();

    let run = &engine.state().runs[&7];
    assert_eq!(run.state, RunState::CapReached);
    assert!(run.reason.as_deref().unwrap().contains("30 agent turns"));
    assert_eq!(engine.state().cards[0].status, Status::NeedsYou);
}

#[test]
fn a_cap_the_command_itself_reports_is_also_explained() {
    let fakes = Fakes::new();
    ready_card(&fakes, 7);
    fakes.agent.scripted.lock().unwrap().push(ScriptedRun {
        messages: vec![AgentMessage::Session { id: "s".into() }, AgentMessage::Usage { cost_usd: 4.9, turns: 9 }],
        outcome: RunOutcome::HitCostCap,
        attempts: vec![],
    });
    let mut engine = Engine::new(fakes.ports(1)).unwrap();

    engine.dispatch(start(7)).unwrap();

    let run = &engine.state().runs[&7];
    assert_eq!(run.state, RunState::CapReached);
    assert!(run.reason.as_deref().unwrap().contains("cost cap"));
}

#[test]
fn resuming_a_capped_run_is_refused_until_the_cap_is_raised() {
    let fakes = Fakes::new();
    ready_card(&fakes, 7);
    fakes.agent.scripted.lock().unwrap().push(ScriptedRun::clean("s", &[], 6.0, 5));
    fakes.agent.scripted.lock().unwrap().push(ScriptedRun::clean("s", &["more"], 6.5, 2));
    let mut engine = Engine::new(fakes.ports(1)).unwrap();
    engine.dispatch(start(7)).unwrap();

    let err = engine.dispatch(resume()).unwrap_err();
    assert!(err.to_string().contains("cost cap"), "{err}");

    fakes.repo.put("factory.toml", &FACTORY_TOML.replace("5.0", "10.0"));
    engine.dispatch(resume()).unwrap();
    assert_eq!(engine.state().runs[&7].state, RunState::Completed);
}

#[test]
fn a_failing_setup_step_fails_the_run_before_the_agent_starts() {
    let fakes = Fakes::new();
    ready_card(&fakes, 7);
    fakes.worktrees.fail_commands_containing("pnpm install");
    let mut engine = Engine::new(fakes.ports(1)).unwrap();

    engine.dispatch(start(7)).unwrap();

    assert!(fakes.agent.requests.lock().unwrap().is_empty());
    let run = &engine.state().runs[&7];
    assert_eq!(run.state, RunState::Failed);
    assert!(run.reason.as_deref().unwrap().contains("Setup step `pnpm install` failed"));
    assert_eq!(engine.state().cards[0].status, Status::Failed);
    // The worktree is kept so it can be looked at, and torn down later.
    assert!(run.worktree.is_some());
}

#[test]
fn teardown_removes_the_worktree_and_its_private_database() {
    let fakes = Fakes::new();
    ready_card(&fakes, 7);
    let mut engine = Engine::new(fakes.ports(1)).unwrap();
    engine.dispatch(start(7)).unwrap();
    assert_eq!(fakes.worktrees.databases(), vec!["factory_card_7"]);

    engine.dispatch(Command::TeardownRun { card: 7, repo: "/repo".into() }).unwrap();

    assert!(fakes.worktrees.worktrees().is_empty());
    assert!(fakes.worktrees.databases().is_empty());
    let run = &engine.state().runs[&7];
    assert_eq!((run.state, run.worktree.as_deref()), (RunState::TornDown, None));
}

#[test]
fn the_card_page_says_whether_a_run_can_be_resumed_or_thrown_away() {
    let fakes = Fakes::new();
    ready_card(&fakes, 7);
    fakes.agent.scripted.lock().unwrap().push(ScriptedRun::clean("sess-1", &[], 0.1, 1));
    let mut engine = Engine::new(fakes.ports(1)).unwrap();
    assert!(engine.card_page(7).unwrap().run.is_none());

    engine.dispatch(start(7)).unwrap();
    let run = engine.card_page(7).unwrap().run.unwrap();
    assert!(run.resumable && run.has_worktree && run.discardable);

    engine.dispatch(Command::TeardownRun { card: 7, repo: "/repo".into() }).unwrap();
    let run = engine.card_page(7).unwrap().run.unwrap();
    assert!(!run.resumable && !run.has_worktree && !run.discardable);
}

#[test]
fn another_cards_database_survives_a_teardown() {
    let fakes = Fakes::new();
    ready_card(&fakes, 7);
    ready_card(&fakes, 8);
    let mut engine = Engine::new(fakes.ports(1)).unwrap();
    engine.dispatch(start(7)).unwrap();
    engine.dispatch(start(8)).unwrap();

    engine.dispatch(Command::TeardownRun { card: 7, repo: "/repo".into() }).unwrap();

    assert_eq!(fakes.worktrees.databases(), vec!["factory_card_8"]);
}

#[test]
fn a_card_that_is_not_ready_cannot_run_and_nothing_changes() {
    let fakes = Fakes::new();
    ready_card(&fakes, 7);
    fakes.store.saved.lock().unwrap().cards[0].phase = Phase::inbox();
    let mut engine = Engine::new(fakes.ports(1)).unwrap();

    let err = engine.dispatch(start(7)).unwrap_err();

    assert!(err.to_string().contains("agent phase"), "{err}");
    assert!(fakes.worktrees.worktrees().is_empty());
    assert!(engine.state().runs.is_empty());
}

#[test]
fn the_runner_is_told_the_project_agent_settings_and_the_card_database() {
    let fakes = Fakes::new();
    ready_card(&fakes, 7);
    fakes.repo.put(
        "factory.toml",
        r#"
[repo]
base_branch = "main"
[agent]
model = "sonnet"
effort = "high"
api_key_switch = true
allowed_env = ["PATH", "HOME"]
"#,
    );
    let mut engine = Engine::new(fakes.ports(1)).unwrap();

    engine.dispatch(start(7)).unwrap();

    let request = fakes.agent.requests.lock().unwrap()[0].clone();
    assert_eq!(request.model.as_deref(), Some("sonnet"));
    assert_eq!(request.effort, Some(factory_board_engine::Effort::High));
    assert!(request.use_api_key);
    assert_eq!(request.allowed_env, vec!["PATH", "HOME"]);
    assert!(request.env.contains(&("FACTORY_DB_NAME".into(), "factory_card_7".into())));
    assert!(request.prompt.contains("#7") && request.prompt.contains("Add dark mode"));
    assert_eq!((request.max_turns, request.max_budget_usd), (Some(200), None));
}

#[test]
fn a_run_hands_pending_comments_to_the_agent_and_records_itself_on_the_timeline() {
    use factory_board_engine::TimelineKind;
    let fakes = Fakes::new();
    ready_card(&fakes, 7);
    fakes.agent.scripted.lock().unwrap().push(ScriptedRun::clean("sess-1", &["Editing theme.css"], 0.1, 2));
    let mut engine = Engine::new(fakes.ports(1)).unwrap();
    engine.dispatch(Command::AddComment { card: 7, text: "Use the existing palette".into() }).unwrap();
    assert_eq!(engine.pending_comments(7).len(), 1);

    engine.dispatch(start(7)).unwrap();

    // The comment went into the agent's request, and is no longer pending.
    let request = fakes.agent.requests.lock().unwrap()[0].clone();
    assert!(request.prompt.contains("Use the existing palette"));
    assert!(engine.pending_comments(7).is_empty());

    let kinds: Vec<_> = engine.state().timelines[&7].iter().map(|e| e.kind.clone()).collect();
    let at = |k: TimelineKind| kinds.iter().position(|x| *x == k).unwrap_or_else(|| panic!("missing {k:?}"));
    assert!(at(TimelineKind::Comment) < at(TimelineKind::RunStarted));
    assert!(at(TimelineKind::RunStarted) < at(TimelineKind::RunProgress));
    assert!(at(TimelineKind::RunProgress) < at(TimelineKind::RunEnded));
    assert!(kinds.contains(&TimelineKind::CommentsDelivered));
}
