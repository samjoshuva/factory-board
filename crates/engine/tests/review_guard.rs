//! Nothing reaches a person's Review, or leaves the board, with agent work the Checks have not
//! passed since, whichever way the card got there.

use factory_board_engine::fakes::{Fakes, ScriptedRun};
use factory_board_engine::blueprint::DEFAULT_BLUEPRINT;
use factory_board_engine::ports::{AgentMessage, RunOutcome};
use factory_board_engine::{Card, Command, Engine, Event, ItemScore, Mover, Phase, Status};

/// The default Blueprint with one more step after Build.
fn with_docs() -> String {
    format!("{}\n\n[[blueprints.software.steps]]\nname = \"Docs\"\n", DEFAULT_BLUEPRINT.trim_end())
}

/// The default Blueprint with a line of its own for the checks to look at.
fn with_check() -> String {
    format!("{}\ncheck = [\"The export is documented\"]\n", DEFAULT_BLUEPRINT.trim_end())
}

/// The default Blueprint delivering to a folder: its work is not tried by the board.
fn without_checks() -> String {
    DEFAULT_BLUEPRINT.replace("deliver = \"pull request\"", "deliver = \"folder\"")
}

const FACTORY_TOML: &str = "[repo]\nbase_branch = \"main\"\n\n[[checks]]\nname = \"tests\"\ncommand = \"cargo test\"\n\n[limits]\nretries = 2\n";

fn card_in(phase: &str, waiting: bool, text: &str) -> (Fakes, Engine) {
    let fakes = Fakes::new();
    fakes.repo.put("factory.toml", FACTORY_TOML);
    fakes.repo.put("blueprint.toml", text);
    fakes.store.saved.lock().unwrap().cards.push(Card {
        id: 7,
        title: "Export".into(),
        phase: Phase::new(phase),
        waiting,
        status: Status::Idle,
        kind: Default::default(),
        created_at: 0, origin: Default::default(),
    });
    fakes.agent.scripted.lock().unwrap().push(ScriptedRun::clean("s", &["built"], 0.1, 3));
    fakes.agent.reviewer_finds_nothing();
    let mut engine = Engine::new(fakes.ports(100)).unwrap();
    engine.dispatch(Command::ConnectRepo { repo: "me/app".into() }).unwrap();
    (fakes, engine)
}

fn moved(engine: &mut Engine, to: &str) -> Vec<Event> {
    engine.dispatch(Command::MoveCard { card: 7, to: Phase::new(to), by: Mover::Founder }).unwrap()
}

fn here(engine: &Engine) -> String {
    engine.state().cards[0].phase.to_string()
}

#[test]
fn the_founder_moves_a_card_along_a_declared_path_and_anywhere_else_he_could() {
    let (_f, mut engine) = card_in("Build", false, &with_docs());
    moved(&mut engine, "Docs");
    assert_eq!(here(&engine), "Docs");
    moved(&mut engine, "Build");
    assert_eq!(here(&engine), "Build");
    moved(&mut engine, "Checks");
    assert_eq!(here(&engine), "Checks");
}

#[test]
fn a_founder_move_into_the_approval_needs_the_checks_to_have_passed_since_the_last_agent_phase() {
    let (_f, mut engine) = card_in("Build", true, &with_docs());
    engine.dispatch(Command::StartRun { card: 7, repo: "/repo".into(), prompt: None }).unwrap();
    let events = moved(&mut engine, "Review");
    assert!(
        events.iter().any(|e| matches!(e, Event::MoveRefused { reason, .. } if reason.contains("checks"))),
        "{events:?}"
    );
    assert_eq!(here(&engine), "Docs");
}

#[test]
fn once_the_checks_pass_the_founder_may_send_it_on_until_an_agent_works_on_it_again() {
    let (_f, mut engine) = card_in("Build", true, DEFAULT_BLUEPRINT);
    engine.dispatch(Command::StartRun { card: 7, repo: "/repo".into(), prompt: None }).unwrap();
    engine.dispatch(Command::MoveCard { card: 7, to: Phase::new("Checks"), by: Mover::Agent }).unwrap();
    engine.dispatch(Command::RunProving { card: 7, repo: "/repo".into() }).unwrap();
    moved(&mut engine, "Review");
    assert_eq!(here(&engine), "Review");

    // Back to the agent, and straight to the approval again: refused.
    moved(&mut engine, "Build");
    let events = moved(&mut engine, "Review");
    assert!(events.iter().any(|e| matches!(e, Event::MoveRefused { .. })), "{events:?}");
    // Moving it to the checks phase does not make them pass.
    moved(&mut engine, "Checks");
    let sent = engine.dispatch(Command::SendToReview { card: 7, approve_unproved: true }).unwrap();
    assert!(sent.iter().any(|e| matches!(e, Event::MoveRefused { .. })), "{sent:?}");
    assert_eq!(here(&engine), "Checks");
}

// Every route into delivery needs the checks to have passed since an agent last worked on the card.

fn refused_for_checks(events: &[Event]) -> bool {
    events.iter().any(|e| matches!(e, Event::MoveRefused { reason, .. } if reason.contains("checks")))
}

#[test]
fn a_run_resumed_in_the_approval_has_to_pass_the_checks_before_delivery() {
    let (fakes, mut engine) = card_in("Build", true, DEFAULT_BLUEPRINT);
    engine.dispatch(Command::StartRun { card: 7, repo: "/repo".into(), prompt: None }).unwrap();
    engine.dispatch(Command::MoveCard { card: 7, to: Phase::new("Checks"), by: Mover::Agent }).unwrap();
    engine.dispatch(Command::RunProving { card: 7, repo: "/repo".into() }).unwrap();
    moved(&mut engine, "Review");
    fakes.agent.scripted.lock().unwrap().push(ScriptedRun::clean("s", &["changed"], 0.1, 3));
    engine.dispatch(Command::ResumeRun { card: 7, repo: "/repo".into() }).unwrap();

    let events = moved(&mut engine, "Done");

    assert!(refused_for_checks(&events), "{events:?}");
}

#[test]
fn an_override_of_a_run_older_than_the_agents_work_does_not_count_as_the_checks_passing() {
    let blueprint = with_check();
    let (fakes, mut engine) = card_in("Build", true, &blueprint);
    engine.dispatch(Command::StartRun { card: 7, repo: "/repo".into(), prompt: None }).unwrap();
    moved(&mut engine, "Checks");
    fakes.agent.scripted.lock().unwrap().push(ScriptedRun {
        messages: vec![AgentMessage::Scores(vec![ItemScore { number: 1, pass: false, reason: "not there".into(), ask: None }])],
        outcome: RunOutcome::Completed,
        attempts: vec![],
    });
    engine.dispatch(Command::RunProving { card: 7, repo: "/repo".into() }).unwrap();
    if here(&engine) != "Build" {
        moved(&mut engine, "Build");
    }
    fakes.agent.scripted.lock().unwrap().push(ScriptedRun::clean("s", &["changed"], 0.1, 3));
    engine.dispatch(Command::ResumeRun { card: 7, repo: "/repo".into() }).unwrap();
    moved(&mut engine, "Checks");

    engine.dispatch(Command::OverrideChecklist { card: 7, run: 1, item: 1, note: "It is in the help.".into() }).unwrap();

    let events = moved(&mut engine, "Review");
    assert!(refused_for_checks(&events), "{events:?}");
}

// A path to Done that names no delivery delivers nothing, so it needs no approval or checks.

#[test]
fn the_founder_finishes_a_card_along_a_path_that_delivers_nothing() {
    let (fakes, mut engine) = card_in("Build", true, &format!("{}\nend_when = \"nothing to change\"\n", DEFAULT_BLUEPRINT.trim_end()));
    engine.dispatch(Command::StartRun { card: 7, repo: "/repo".into(), prompt: None }).unwrap();

    moved(&mut engine, "Done");

    assert_eq!(here(&engine), "Done");
    assert!(fakes.github.pull_requests().is_empty());
}

#[test]
fn an_agent_does_not_finish_a_card_past_a_pull_request_still_open() {
    let blueprint = format!("{}\nend_when = \"nothing to change\"\n", DEFAULT_BLUEPRINT.trim_end());
    let (_f, mut engine) = card_in("Build", true, &blueprint);
    engine.dispatch(Command::StartRun { card: 7, repo: "/repo".into(), prompt: None }).unwrap();
    engine.dispatch(Command::MoveCard { card: 7, to: Phase::new("Checks"), by: Mover::Agent }).unwrap();
    engine.dispatch(Command::RunProving { card: 7, repo: "/repo".into() }).unwrap();
    moved(&mut engine, "Review");
    engine.dispatch(Command::OpenPullRequest { card: 7, repo: "/repo".into() }).unwrap();
    moved(&mut engine, "Build");

    let events = engine.dispatch(Command::MoveCard { card: 7, to: Phase::done(), by: Mover::Agent }).unwrap();

    assert!(events.iter().any(|e| matches!(e, Event::MoveRefused { .. })), "{events:?}");
    assert_eq!(here(&engine), "Build");
}

// Agent work counts from the moment its run starts, however the run ends.

/// The app is closed while a resumed run is going, and opened again.
fn closed_during_a_resumed_run(fakes: &Fakes, mut engine: Engine) -> Engine {
    engine.start_build(7, "/repo", None, true).unwrap();
    drop(engine);
    fakes.agent.reviewer_finds_nothing();
    Engine::new(fakes.ports(200)).unwrap()
}

#[test]
fn a_run_cut_off_by_a_restart_has_to_pass_the_checks_before_delivery() {
    let (fakes, mut engine) = card_in("Build", true, DEFAULT_BLUEPRINT);
    engine.dispatch(Command::StartRun { card: 7, repo: "/repo".into(), prompt: None }).unwrap();
    engine.dispatch(Command::MoveCard { card: 7, to: Phase::new("Checks"), by: Mover::Agent }).unwrap();
    engine.dispatch(Command::RunProving { card: 7, repo: "/repo".into() }).unwrap();
    moved(&mut engine, "Review");
    let mut engine = closed_during_a_resumed_run(&fakes, engine);

    let events = moved(&mut engine, "Done");

    assert!(refused_for_checks(&events), "{events:?}");
}

#[test]
fn an_override_after_a_run_cut_off_by_a_restart_does_not_count_as_the_checks_passing() {
    let blueprint = with_check();
    let (fakes, mut engine) = card_in("Build", true, &blueprint);
    engine.dispatch(Command::StartRun { card: 7, repo: "/repo".into(), prompt: None }).unwrap();
    moved(&mut engine, "Checks");
    fakes.agent.scripted.lock().unwrap().push(ScriptedRun {
        messages: vec![AgentMessage::Scores(vec![ItemScore { number: 1, pass: false, reason: "not there".into(), ask: None }])],
        outcome: RunOutcome::Completed,
        attempts: vec![],
    });
    engine.dispatch(Command::RunProving { card: 7, repo: "/repo".into() }).unwrap();
    if here(&engine) != "Checks" {
        moved(&mut engine, "Checks");
    }
    let mut engine = closed_during_a_resumed_run(&fakes, engine);

    engine.dispatch(Command::OverrideChecklist { card: 7, run: 1, item: 1, note: "It is in the help.".into() }).unwrap();

    let events = moved(&mut engine, "Review");
    assert!(refused_for_checks(&events), "{events:?}");
}

// The floor of the version a card takes on applies to the work it already has.

/// Card #7 built under `without_checks`, then the file gains its checks.
fn built_before_the_checks() -> (Fakes, Engine) {
    let (fakes, mut engine) = card_in("Build", true, &without_checks());
    engine.dispatch(Command::StartRun { card: 7, repo: "/repo".into(), prompt: None }).unwrap();
    (fakes, engine)
}

#[test]
fn moving_a_card_to_a_newer_version_with_checks_holds_its_work_to_them() {
    let (fakes, mut engine) = built_before_the_checks();
    assert_eq!(here(&engine), "Review");
    fakes.repo.put("blueprint.toml", DEFAULT_BLUEPRINT);
    engine.dispatch(Command::ConnectRepo { repo: "me/app".into() }).unwrap();
    engine.dispatch(Command::UseCurrentBlueprint { card: 7 }).unwrap();
    assert_eq!(here(&engine), "Review");

    let events = moved(&mut engine, "Done");

    assert!(refused_for_checks(&events), "{events:?}");
}

#[test]
fn a_card_that_takes_the_current_version_again_from_the_inbox_is_held_to_its_checks() {
    let (fakes, mut engine) = built_before_the_checks();
    moved(&mut engine, "Inbox");
    fakes.repo.put("blueprint.toml", DEFAULT_BLUEPRINT);
    engine.dispatch(Command::ConnectRepo { repo: "me/app".into() }).unwrap();

    let events = moved(&mut engine, "Review");

    assert!(refused_for_checks(&events), "{events:?}");
}

#[test]
fn a_pull_request_is_not_merged_with_work_the_checks_have_not_passed() {
    let (fakes, mut engine) = card_in("Build", true, DEFAULT_BLUEPRINT);
    engine.dispatch(Command::StartRun { card: 7, repo: "/repo".into(), prompt: None }).unwrap();
    moved(&mut engine, "Checks");
    engine.dispatch(Command::RunProving { card: 7, repo: "/repo".into() }).unwrap();
    moved(&mut engine, "Review");
    let opened = engine.dispatch(Command::OpenPullRequest { card: 7, repo: "/repo".into() }).unwrap();
    let review = opened.iter().find_map(|e| match e {
        Event::PullRequestOpened { review, .. } => Some(*review),
        _ => None,
    });
    fakes.agent.scripted.lock().unwrap().push(ScriptedRun::clean("s", &["changed"], 0.1, 3));
    engine.dispatch(Command::ResumeRun { card: 7, repo: "/repo".into() }).unwrap();

    let refused = engine.dispatch(Command::MergePullRequest { card: review.expect("opened"), repo: "/repo".into() });

    let why = refused.expect_err("merged unproved work").to_string();
    assert!(why.contains("checks"), "{why}");
}
