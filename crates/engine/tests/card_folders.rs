//! Projects without Git: a typed Card runs in a folder of its own, no worktree, no GitHub.

use factory_board_engine::fakes::{Attempt, Fakes, ScriptedRun};
use factory_board_engine::{Card, Command, Engine, Event, Phase, RunState, Status};

const NOTES: &str = "/notes";

fn waiting_card(fakes: &Fakes, id: u64) {
    fakes.store.saved.lock().unwrap().cards.push(Card {
        id,
        title: "Write the launch post".into(),
        phase: Phase::new("Building"),
        waiting: true,
        status: Status::Idle,
        kind: Default::default(),
        created_at: 0,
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
