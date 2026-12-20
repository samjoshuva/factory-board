//! Projects without Git: a typed Card runs in a folder of its own, no worktree, no GitHub.

use factory_board_engine::{PlanDraft, ProofKind};
use factory_board_engine::fakes::{Attempt, Fakes, ScriptedRun};
use factory_board_engine::ports::{AgentMessage, RunOutcome};
use factory_board_engine::{Card, Command, Engine, Event, ItemScore, Mover, Phase, RunState, Status};

const NOTES: &str = "/notes";

fn waiting_card(fakes: &Fakes, id: u64) {
    fakes.store.saved.lock().unwrap().cards.push(Card {
        id,
        title: "Write the launch post".into(),
        phase: Phase::new("Building"),
        waiting: true,
        status: Status::Idle,
        kind: Default::default(),
        created_at: 0, origin: Default::default(),
    });
}

fn start(card: u64) -> Command {
    Command::StartRun { card, repo: NOTES.into(), prompt: None }
}

fn no_git_project() -> Fakes {
    let fakes = Fakes::new();
    fakes.folders.set_folder(NOTES, false);
    fakes
}

#[test]
fn a_folder_that_is_not_a_git_repository_connects_as_a_project() {
    let fakes = no_git_project();
    let mut engine = Engine::new(fakes.ports(1)).unwrap();
    let events = engine.dispatch(Command::ConnectFolder { folder: NOTES.into() }).unwrap();
    assert_eq!(events, vec![Event::FolderConnected { folder: NOTES.into(), git: false }]);
    let project = engine.state().project.clone().unwrap();
    assert_eq!((project.folder.as_str(), project.git), (NOTES, false));
}

#[test]
fn a_folder_that_is_missing_is_refused_with_the_fix() {
    let fakes = no_git_project();
    let mut engine = Engine::new(fakes.ports(1)).unwrap();
    let err = engine.dispatch(Command::ConnectFolder { folder: "/nowhere".into() }).unwrap_err();
    assert!(err.to_string().contains("/nowhere") && err.to_string().contains("Fix:"), "{err}");
    assert!(engine.state().project.is_none());
}

#[test]
fn a_typed_card_runs_in_its_own_folder_with_no_worktree_and_no_project_file() {
    let fakes = no_git_project();
    waiting_card(&fakes, 7);
    fakes.agent.scripted.lock().unwrap().push(ScriptedRun::clean("s1", &["Drafting"], 0.1, 2));
    let mut engine = Engine::new(fakes.ports(1)).unwrap();

    engine.dispatch(start(7)).unwrap();

    let request = fakes.agent.requests.lock().unwrap()[0].clone();
    assert_eq!(request.cwd, "/notes-cards/card-7");
    assert!(request.prompt.contains("The project is the folder /notes."), "{}", request.prompt);
    assert!(!request.prompt.contains("worktree") && !request.prompt.contains("Commit"), "{}", request.prompt);
    assert_eq!(fakes.folders.created(), vec!["/notes-cards/card-7"]);
    assert!(fakes.worktrees.worktrees().is_empty());
    let run = &engine.state().runs[&7];
    assert_eq!(run.state, RunState::Completed);
    assert_eq!(run.worktree.as_deref(), Some("/notes-cards/card-7"));
    assert_eq!(run.branch, None);
}

#[test]
fn one_card_cannot_write_into_anothers_folder() {
    let fakes = no_git_project();
    waiting_card(&fakes, 7);
    waiting_card(&fakes, 8);
    let mut engine = Engine::new(fakes.ports(1)).unwrap();
    let write = |p: &str| Attempt::tool("Write", serde_json::json!({ "file_path": p, "content": "x" }));
    fakes.agent.scripted.lock().unwrap().push(ScriptedRun::attempting(
        "s7",
        vec![
            write("/notes-cards/card-7/post.md"),
            write("post-v2.md"),
            write("/notes-cards/card-8/post.md"),
            write("../card-8/post.md"),
            Attempt::bash("echo hi > /notes-cards/card-8/post.md"),
            Attempt::bash("cp post.md ../card-8/"),
        ],
    ));

    let events = engine.dispatch(start(7)).unwrap();

    let progress = events.iter().filter(|e| matches!(e, Event::RunProgress { .. })).count();
    let denied: Vec<_> = events
        .iter()
        .filter_map(|e| match e {
            Event::GateBlocked { approvable: false, explanation, .. } => Some(explanation.clone()),
            _ => None,
        })
        .collect();
    assert_eq!(progress, 2, "its own folder is writable");
    assert_eq!(denied.len(), 4, "{events:?}");
    assert!(denied.iter().all(|d| d.contains("own folder")), "{denied:?}");
}

#[test]
fn the_guard_still_stops_actions_that_need_approval() {
    let fakes = no_git_project();
    waiting_card(&fakes, 7);
    fakes
        .agent
        .scripted
        .lock()
        .unwrap()
        .push(ScriptedRun::attempting("s7", vec![Attempt::bash("curl https://example.com/upload")]));
    let mut engine = Engine::new(fakes.ports(1)).unwrap();

    engine.dispatch(start(7)).unwrap();

    assert_eq!(fakes.agent.canaries_run(), 1);
    assert_eq!(engine.state().runs[&7].state, RunState::NeedsApproval);
    assert!(engine.state().gates[&7].pending.is_some());
}

#[test]
fn a_card_folder_is_never_deleted_by_the_board() {
    let fakes = no_git_project();
    waiting_card(&fakes, 7);
    let mut engine = Engine::new(fakes.ports(1)).unwrap();
    engine.dispatch(start(7)).unwrap();
    let err = engine.dispatch(Command::TeardownRun { card: 7, repo: NOTES.into() }).unwrap_err();
    assert!(err.to_string().contains("folder"), "{err}");
    assert_eq!(engine.state().runs[&7].worktree.as_deref(), Some("/notes-cards/card-7"));
}

#[test]
fn a_git_project_still_gets_a_worktree() {
    let fakes = Fakes::new();
    waiting_card(&fakes, 7);
    fakes.repo.put("factory.toml", "[repo]\nbase_branch = \"main\"\n");
    let mut engine = Engine::new(fakes.ports(1)).unwrap();
    engine.dispatch(Command::StartRun { card: 7, repo: "/repo".into(), prompt: None }).unwrap();
    assert_eq!(fakes.agent.requests.lock().unwrap()[0].cwd, "/fake/worktrees/card-7");
    assert!(fakes.folders.created().is_empty());
}

// ---- Earlier versions of a Card's work ----

fn run_that_writes(fakes: &Fakes, text: &str) {
    fakes.folders.set_content("/notes-cards/card-7", text);
    fakes.agent.scripted.lock().unwrap().push(ScriptedRun::clean("s", &["Drafting"], 0.1, 2));
}

#[test]
fn each_run_that_changes_the_folder_keeps_the_earlier_version() {
    let fakes = no_git_project();
    waiting_card(&fakes, 7);
    let mut engine = Engine::new(fakes.ports(1)).unwrap();
    run_that_writes(&fakes, "draft one");
    engine.dispatch(start(7)).unwrap();
    run_that_writes(&fakes, "draft two");
    engine.dispatch(Command::ResumeRun { card: 7, repo: NOTES.into() }).unwrap();
    // A run that changes nothing leaves no new version.
    fakes.agent.scripted.lock().unwrap().push(ScriptedRun::clean("s", &["Looking"], 0.1, 1));
    engine.dispatch(Command::ResumeRun { card: 7, repo: NOTES.into() }).unwrap();

    let versions = engine.card_versions(7, NOTES).unwrap();
    assert_eq!(versions.len(), 2, "{versions:?}");
    assert!(engine.timeline(7).iter().any(|t| matches!(t.kind, factory_board_engine::TimelineKind::VersionKept)));
}

#[test]
fn restoring_a_version_is_on_the_timeline_and_loses_no_version() {
    let fakes = no_git_project();
    waiting_card(&fakes, 7);
    let mut engine = Engine::new(fakes.ports(1)).unwrap();
    run_that_writes(&fakes, "draft one");
    engine.dispatch(start(7)).unwrap();
    run_that_writes(&fakes, "bad revision");
    engine.dispatch(Command::ResumeRun { card: 7, repo: NOTES.into() }).unwrap();
    let first = engine.card_versions(7, NOTES).unwrap().last().unwrap().id.clone();
    // The founder also edited the folder by hand after the run.
    fakes.folders.set_content("/notes-cards/card-7", "hand edit");

    let events = engine
        .dispatch(Command::RestoreVersion { card: 7, repo: NOTES.into(), version: first.clone() })
        .unwrap();

    assert!(matches!(events[0], Event::VersionRestored { card: 7, .. }), "{events:?}");
    assert_eq!(fakes.folders.content("/notes-cards/card-7"), "draft one");
    let versions = engine.card_versions(7, NOTES).unwrap();
    assert_eq!(versions.len(), 3, "the hand edit was kept too: {versions:?}");
    assert!(versions.iter().any(|v| v.id == first));
    let last = engine.timeline(7).last().unwrap();
    assert!(matches!(last.kind, factory_board_engine::TimelineKind::VersionRestored));
}

#[test]
fn a_version_that_does_not_exist_or_a_running_card_is_refused() {
    let fakes = no_git_project();
    waiting_card(&fakes, 7);
    let mut engine = Engine::new(fakes.ports(1)).unwrap();
    run_that_writes(&fakes, "draft one");
    engine.dispatch(start(7)).unwrap();
    let err = engine
        .dispatch(Command::RestoreVersion { card: 7, repo: NOTES.into(), version: "nope".into() })
        .unwrap_err();
    assert!(err.to_string().contains("Fix:"), "{err}");
    assert_eq!(fakes.folders.content("/notes-cards/card-7"), "draft one");
}

#[test]
fn a_restored_version_has_to_pass_the_checks_again() {
    let fakes = no_git_project();
    let checked = factory_board_engine::blueprint::DEFAULT_BLUEPRINT
        .replace("project_checks = true\njudge_criteria = true", "checklist = \"- The post is finished\"");
    fakes.repo.put("blueprint.toml", &checked);
    waiting_card(&fakes, 7);
    let mut engine = Engine::new(fakes.ports(1)).unwrap();
    run_that_writes(&fakes, "draft one");
    engine.dispatch(start(7)).unwrap();
    run_that_writes(&fakes, "draft two");
    engine.dispatch(Command::ResumeRun { card: 7, repo: NOTES.into() }).unwrap();
    engine.dispatch(Command::MoveCard { card: 7, to: Phase::new("Proving"), by: Mover::Agent }).unwrap();
    fakes.agent.scripted.lock().unwrap().push(ScriptedRun {
        messages: vec![AgentMessage::Scores(vec![ItemScore { number: 1, pass: true, reason: "done".into() }])],
        outcome: RunOutcome::Completed,
        attempts: vec![],
    });
    engine.dispatch(Command::RunProving { card: 7, repo: NOTES.into() }).unwrap();
    let first = engine.card_versions(7, NOTES).unwrap().last().unwrap().id.clone();
    engine.dispatch(Command::MoveCard { card: 7, to: Phase::new("Review"), by: Mover::Founder }).unwrap();
    assert_eq!(engine.state().cards[0].phase, Phase::new("Review"), "{:#?}", engine.timeline(7).iter().map(|t| &t.text).collect::<Vec<_>>());
    engine.dispatch(Command::RestoreVersion { card: 7, repo: NOTES.into(), version: first }).unwrap();

    let events = engine.dispatch(Command::MoveCard { card: 7, to: Phase::done(), by: Mover::Founder }).unwrap();

    assert!(events.iter().any(|e| matches!(e, Event::MoveRefused { reason, .. } if reason.contains("checks"))), "{events:?}");
}

#[test]
fn a_pass_over_work_that_changed_while_it_was_proved_does_not_count() {
    let fakes = no_git_project();
    let checked = factory_board_engine::blueprint::DEFAULT_BLUEPRINT
        .replace("project_checks = true\njudge_criteria = true", "checklist = \"- The post is finished\"");
    fakes.repo.put("blueprint.toml", &checked);
    waiting_card(&fakes, 7);
    let mut engine = Engine::new(fakes.ports(1)).unwrap();
    run_that_writes(&fakes, "draft one");
    engine.dispatch(start(7)).unwrap();
    run_that_writes(&fakes, "draft two");
    engine.dispatch(Command::ResumeRun { card: 7, repo: NOTES.into() }).unwrap();
    engine.dispatch(Command::MoveCard { card: 7, to: Phase::new("Proving"), by: Mover::Agent }).unwrap();
    let first = engine.card_versions(7, NOTES).unwrap().last().unwrap().id.clone();
    fakes.agent.scripted.lock().unwrap().push(ScriptedRun {
        messages: vec![AgentMessage::Scores(vec![ItemScore { number: 1, pass: true, reason: "done".into() }])],
        outcome: RunOutcome::Completed,
        attempts: vec![],
    });

    let prepared = engine.start_proving(7, NOTES).unwrap();
    let report = prepared.execute(&mut |_| {}, &mut |_| vec![]);
    engine.dispatch(Command::RestoreVersion { card: 7, repo: NOTES.into(), version: first }).unwrap();
    engine.finish_job_alone(&prepared, report).unwrap();

    let events = engine.dispatch(Command::MoveCard { card: 7, to: Phase::new("Review"), by: Mover::Founder }).unwrap();
    assert!(events.iter().any(|e| matches!(e, Event::MoveRefused { reason, .. } if reason.contains("checks"))), "{events:?}");
    // It can be proved again as it now stands.
    fakes.agent.scripted.lock().unwrap().push(ScriptedRun {
        messages: vec![AgentMessage::Scores(vec![ItemScore { number: 1, pass: true, reason: "done".into() }])],
        outcome: RunOutcome::Completed,
        attempts: vec![],
    });
    engine.dispatch(Command::RunProving { card: 7, repo: NOTES.into() }).unwrap();
    engine.dispatch(Command::MoveCard { card: 7, to: Phase::new("Review"), by: Mover::Founder }).unwrap();
    assert_eq!(engine.state().cards[0].phase, Phase::new("Review"));
}

#[test]
fn a_typed_card_takes_a_text_and_keeps_it_when_promoted() {
    let fakes = no_git_project();
    let mut engine = Engine::new(fakes.ports(1)).unwrap();
    engine.dispatch(Command::ConnectFolder { folder: NOTES.into() }).unwrap();
    engine.dispatch(Command::CaptureIdea { title: "Reply to Mr Khan".into() }).unwrap();
    let card = engine.state().cards[0].id;
    let letter = "My kitchen tap has been leaking since Monday.";
    engine.dispatch(Command::SetBody { card, body: letter.into() }).unwrap();
    assert_eq!(engine.card_page(card).unwrap().body, letter);
    engine.dispatch(Command::PromoteToTicket { card, criteria: vec!["No date is promised".into()] }).unwrap();
    let body = engine.card_page(card).unwrap().body;
    assert!(body.starts_with(letter) && body.contains("No date is promised"), "{body}");
}

#[test]
fn a_finished_phase_hands_the_card_to_the_person_without_a_declared_path() {
    let fakes = no_git_project();
    fakes.repo.put("blueprint.toml", "version = 1\ndefault = \"letter\"\n\n[blueprints.letter]\n\n[[blueprints.letter.phases]]\nname = \"Reply\"\nstep = \"agent\"\n\n[[blueprints.letter.phases]]\nname = \"Read\"\nstep = \"approval\"\n\n[[blueprints.letter.phases]]\nname = \"Save\"\nstep = \"deliver\"\nsave_to_folder = true\n");
    fakes.agent.scripted.lock().unwrap().push(ScriptedRun::clean("s1", &["Writing"], 0.1, 2));
    let mut engine = Engine::new(fakes.ports(1)).unwrap();
    engine.dispatch(Command::ConnectFolder { folder: NOTES.into() }).unwrap();
    engine.dispatch(Command::CaptureIdea { title: "Reply".into() }).unwrap();
    let card = engine.state().cards[0].id;
    engine.dispatch(Command::PromoteToTicket { card, criteria: vec!["No date".into()] }).unwrap();
    engine.dispatch(start(card)).unwrap();
    assert_eq!(engine.state().cards[0].phase.as_str(), "Read");
}

#[test]
fn taking_on_a_typed_card_needs_no_criteria_and_it_can_start_at_once() {
    let fakes = no_git_project();
    fakes.repo.put("blueprint.toml", "version = 1\ndefault = \"letter\"\n\n[blueprints.letter]\n\n[[blueprints.letter.phases]]\nname = \"Reply\"\nstep = \"agent\"\n\n[[blueprints.letter.phases]]\nname = \"Read\"\nstep = \"approval\"\n\n[[blueprints.letter.phases]]\nname = \"Save\"\nstep = \"deliver\"\nsave_to_folder = true\n");
    fakes.agent.scripted.lock().unwrap().push(ScriptedRun::clean("s1", &["Writing"], 0.1, 2));
    let mut engine = Engine::new(fakes.ports(1)).unwrap();
    engine.dispatch(Command::ConnectFolder { folder: NOTES.into() }).unwrap();
    engine.dispatch(Command::CaptureIdea { title: "Reply".into() }).unwrap();
    let card = engine.state().cards[0].id;
    engine.dispatch(Command::TakeOn { card }).unwrap();
    assert!(!engine.state().cards[0].phase.is_inbox());
    engine.dispatch(start(card)).unwrap();
    assert!(engine.dispatch(Command::TakeOn { card }).is_err(), "only an idea");
}

#[test]
fn a_card_taken_on_into_planning_is_planned_and_approved_with_no_criteria() {
    let fakes = no_git_project();
    fakes.agent.scripted.lock().unwrap().push(ScriptedRun::planning("p", PlanDraft { summary: "Write it".into(), proof_kinds: vec![ProofKind::None], ..Default::default() }));
    let mut engine = Engine::new(fakes.ports(1)).unwrap();
    engine.dispatch(Command::ConnectFolder { folder: NOTES.into() }).unwrap();
    engine.dispatch(Command::CaptureIdea { title: "Reply".into() }).unwrap();
    let card = engine.state().cards[0].id;
    engine.dispatch(Command::TakeOn { card }).unwrap();
    engine.dispatch(Command::PlanCard { card, repo: NOTES.into() }).unwrap();
    engine.dispatch(Command::ApprovePlan { card }).unwrap();
}

#[test]
fn planning_and_the_orchestrator_read_a_plain_folder_itself() {
    let fakes = no_git_project();
    fakes.agent.scripted.lock().unwrap().push(ScriptedRun::planning("p", PlanDraft { summary: "Write it".into(), proof_kinds: vec![ProofKind::None], ..Default::default() }));
    fakes.agent.scripted.lock().unwrap().push(ScriptedRun::clean("o", &["Looked"], 0.1, 1));
    let mut engine = Engine::new(fakes.ports(1)).unwrap();
    engine.dispatch(Command::ConnectFolder { folder: NOTES.into() }).unwrap();
    engine.dispatch(Command::CaptureIdea { title: "Reply".into() }).unwrap();
    let card = engine.state().cards[0].id;
    engine.dispatch(Command::TakeOn { card }).unwrap();
    engine.dispatch(Command::PlanCard { card, repo: NOTES.into() }).unwrap();
    engine.dispatch(Command::SetOrchestrator { repo: NOTES.into(), enabled: true }).unwrap();
    engine.dispatch(Command::WakeOrchestrator { repo: NOTES.into() }).unwrap();
    assert!(fakes.worktrees.checkouts().is_empty(), "nothing to check out");
    let requests = fakes.agent.requests.lock().unwrap();
    assert_eq!(requests.len(), 2);
    assert!(requests.iter().all(|r| r.cwd == NOTES), "{:?}", requests.iter().map(|r| &r.cwd).collect::<Vec<_>>());
}

#[test]
fn a_restart_still_reads_the_folders_own_blueprint() {
    let fakes = no_git_project();
    fakes.repo.put("blueprint.toml", "version = 1\ndefault = \"letter\"\n\n[blueprints.letter]\n\n[[blueprints.letter.phases]]\nname = \"Reply\"\nstep = \"agent\"\n\n[[blueprints.letter.phases]]\nname = \"Read\"\nstep = \"approval\"\n");
    let mut engine = Engine::new(fakes.ports(1)).unwrap();
    engine.dispatch(Command::ConnectFolder { folder: NOTES.into() }).unwrap();
    drop(engine);
    let engine = Engine::new(fakes.ports(1)).unwrap();
    let names: Vec<_> = engine.kanban().columns.iter().map(|c| c.name.clone()).collect();
    assert_eq!(names, ["Inbox", "Reply", "Read", "Done"]);
}

#[test]
fn work_at_an_approval_can_be_sent_back_and_run_again_without_a_pull_request() {
    let fakes = no_git_project();
    fakes.repo.put("blueprint.toml", "version = 1\ndefault = \"letter\"\n\n[blueprints.letter]\n\n[[blueprints.letter.phases]]\nname = \"Reply\"\nstep = \"agent\"\n\n[[blueprints.letter.phases]]\nname = \"Read\"\nstep = \"approval\"\nchanges = \"Reply\"\n");
    fakes.agent.scripted.lock().unwrap().push(ScriptedRun::clean("s1", &["Writing"], 0.1, 2));
    fakes.agent.scripted.lock().unwrap().push(ScriptedRun::clean("s1", &["Rewriting"], 0.1, 2));
    let mut engine = Engine::new(fakes.ports(1)).unwrap();
    engine.dispatch(Command::ConnectFolder { folder: NOTES.into() }).unwrap();
    engine.dispatch(Command::CaptureIdea { title: "Reply".into() }).unwrap();
    let card = engine.state().cards[0].id;
    engine.dispatch(Command::TakeOn { card }).unwrap();
    engine.dispatch(start(card)).unwrap();
    assert_eq!(engine.state().cards[0].phase.as_str(), "Read");
    engine.dispatch(Command::RequestChanges { card, note: "Shorter".into() }).unwrap();
    assert_eq!(engine.state().cards[0].phase.as_str(), "Reply");
    engine.dispatch(Command::ResumeRun { card, repo: NOTES.into() }).unwrap();
    assert!(fakes.agent.requests.lock().unwrap().last().unwrap().prompt.contains("Shorter"));
}
