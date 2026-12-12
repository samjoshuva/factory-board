//! Delivery by saving to a folder a person chose: after approval, by the board, never over an
//! existing file without a clear yes, and recorded on the Card.

use factory_board_engine::fakes::{Fakes, ScriptedRun};
use factory_board_engine::{Card, Command, Engine, Event, Mover, Phase, Status, TimelineKind};

const NOTES: &str = "/notes";
const CARD_DIR: &str = "/notes-cards/card-7";
const WORKFLOW: &str = r#"version = 1
default = "software"

[workflows.software]
agent = "claude"

[[workflows.software.phases]]
name = "Writing"
step = "agent"

[[workflows.software.phases]]
name = "Review"
step = "approval"

[[workflows.software.phases]]
name = "Save"
step = "deliver"
save_to_folder = true
"#;

fn board() -> (Fakes, Engine) {
    let fakes = Fakes::new();
    fakes.folders.set_folder(NOTES, false);
    fakes.repo.put("workflow.toml", WORKFLOW);
    fakes.store.saved.lock().unwrap().cards.push(Card {
        id: 7,
        title: "Launch post".into(),
        phase: Phase::inbox(),
        waiting: false,
        status: Status::Idle,
        kind: Default::default(),
        created_at: 0,
    });
    fakes.agent.scripted.lock().unwrap().push(ScriptedRun::clean("s1", &["Drafting"], 0.1, 2));
    let mut engine = Engine::new(fakes.ports(1)).unwrap();
    engine.dispatch(Command::ConnectFolder { folder: NOTES.into() }).unwrap();
    assert_eq!(engine.workflow_problem(NOTES), None);
    engine.dispatch(Command::Tick { repo: NOTES.into() }).unwrap();
    engine.dispatch(Command::MoveCard { card: 7, to: Phase::new("Writing"), by: Mover::Founder }).unwrap();
    engine.dispatch(Command::StartRun { card: 7, repo: NOTES.into(), prompt: None }).unwrap();
    fakes.folders.put_file(CARD_DIR, "post.md", "hello");
    fakes.folders.put_file(CARD_DIR, "img/a.png", "png");
    engine.dispatch(Command::MoveCard { card: 7, to: Phase::new("Review"), by: Mover::Founder }).unwrap();
    (fakes, engine)
}

fn save(folder: Option<&str>, overwrite: bool) -> Command {
    Command::SaveToFolder { card: 7, repo: NOTES.into(), folder: folder.map(Into::into), overwrite }
}

fn phase_of(engine: &Engine) -> Phase {
    engine.state().cards.iter().find(|c| c.id == 7).unwrap().phase.clone()
}

#[test]
fn saving_copies_the_cards_files_to_the_chosen_folder_and_records_it() {
    let (fakes, mut engine) = board();
    assert_eq!(phase_of(&engine).as_str(), "Review");
    let events = engine.dispatch(save(Some("/out/posts"), false)).unwrap();
    assert!(events.iter().any(|e| matches!(e, Event::SavedToFolder { card: 7, folder, files } if folder == "/out/posts" && files.len() == 2)));
    assert_eq!(fakes.folders.file("/out/posts", "post.md").as_deref(), Some("hello"));
    assert_eq!(fakes.folders.file("/out/posts", "img/a.png").as_deref(), Some("png"));
    assert!(phase_of(&engine).is_done());
    let note = engine.timeline(7).iter().find(|e| e.kind == TimelineKind::SavedToFolder).unwrap();
    assert!(note.text.contains("/out/posts") && note.text.contains("post.md"), "{}", note.text);
}

#[test]
fn the_destination_chosen_once_is_remembered_for_the_phase() {
    let (fakes, mut engine) = board();
    engine.dispatch(Command::ChooseDestination { phase: "Save".into(), folder: "/out/posts".into() }).unwrap();
    assert_eq!(engine.card_page(7).unwrap().save_delivery.unwrap().folder.as_deref(), Some("/out/posts"));
    engine.dispatch(save(None, false)).unwrap();
    assert_eq!(fakes.folders.file("/out/posts", "post.md").as_deref(), Some("hello"));
}

#[test]
fn no_destination_is_refused_with_the_fix() {
    let (_f, mut engine) = board();
    let err = engine.dispatch(save(None, false)).unwrap_err();
    assert!(err.to_string().contains("Fix:"), "{err}");
    assert!(!phase_of(&engine).is_done());
}

#[test]
fn an_existing_file_is_not_overwritten_without_a_clear_yes() {
    let (fakes, mut engine) = board();
    fakes.folders.put_file("/out/posts", "post.md", "older");
    let events = engine.dispatch(save(Some("/out/posts"), false)).unwrap();
    assert!(events.iter().any(|e| matches!(e, Event::SaveNeedsYes { card: 7, existing } if existing == &vec!["post.md".to_string()])));
    assert_eq!(fakes.folders.file("/out/posts", "post.md").as_deref(), Some("older"));
    assert_eq!(fakes.folders.file("/out/posts", "img/a.png"), None, "nothing is saved while a file waits for a yes");
    assert!(!phase_of(&engine).is_done());

    engine.dispatch(save(Some("/out/posts"), true)).unwrap();
    assert_eq!(fakes.folders.file("/out/posts", "post.md").as_deref(), Some("hello"));
    assert!(phase_of(&engine).is_done());
}

#[test]
fn saving_waits_for_approval_and_a_plain_move_cannot_deliver() {
    let (_f, mut engine) = board();
    engine.dispatch(Command::MoveCard { card: 7, to: Phase::new("Writing"), by: Mover::Founder }).unwrap();
    assert!(engine.dispatch(save(Some("/out/posts"), false)).is_err(), "not at the approval phase");
    engine.dispatch(Command::MoveCard { card: 7, to: Phase::new("Review"), by: Mover::Founder }).unwrap();
    let events = engine.dispatch(Command::MoveCard { card: 7, to: Phase::done(), by: Mover::Agent }).unwrap();
    assert!(matches!(events[0], Event::MoveRefused { .. }));
    let events = engine.dispatch(Command::MoveCard { card: 7, to: Phase::done(), by: Mover::Founder }).unwrap();
    assert!(matches!(events[0], Event::MoveRefused { .. }), "a move does not save; Save to folder does");
    assert!(!phase_of(&engine).is_done());
}

#[test]
fn a_destination_inside_the_cards_folders_is_refused() {
    let (_f, mut engine) = board();
    assert!(engine.dispatch(save(Some("/notes-cards/card-8"), false)).is_err());
    assert!(engine.dispatch(save(Some("relative/dir"), false)).is_err());
}

#[test]
fn a_test_card_saves_nothing() {
    let (fakes, mut engine) = board();
    let events = engine.dispatch(Command::StartTestCard { repo: NOTES.into(), workflow: "software".into() }).unwrap();
    let Event::TestCardStarted { card, .. } = &events[0] else { panic!("{events:?}") };
    let card = card.id;
    engine.dispatch(Command::MoveCard { card, to: Phase::new("Review"), by: Mover::Founder }).unwrap();
    let events = engine
        .dispatch(Command::SaveToFolder { card, repo: NOTES.into(), folder: Some("/out/posts".into()), overwrite: false })
        .unwrap();
    assert!(events.iter().any(|e| matches!(e, Event::DeliverySkipped { .. })));
    assert_eq!(fakes.folders.saved_count(), 0);
}

#[test]
fn a_delivery_names_one_way_only() {
    let both = WORKFLOW.replace("save_to_folder = true", "save_to_folder = true\npull_request = true");
    assert!(factory_board_engine::workflow::parse(&both).is_err());
    let on_agent = WORKFLOW.replace("name = \"Writing\"\nstep = \"agent\"", "name = \"Writing\"\nstep = \"agent\"\nsave_to_folder = true");
    assert!(factory_board_engine::workflow::parse(&on_agent).is_err());
}

const GATED_FLOW: &str = r#"version = 1
default = "writing"

[workflows.writing]

[[workflows.writing.phases]]
name = "Draft"
step = "agent"

[[workflows.writing.phases]]
name = "Sign off"
step = "approval"

[[workflows.writing.phases]]
name = "Save"
step = "deliver"
save_to_folder = true
"#;

#[test]
fn saving_waits_for_the_founders_approval_of_gated_paths() {
    let fakes = Fakes::new();
    fakes.repo.put("factory.toml", "[repo]\nbase_branch = \"main\"\n");
    fakes.repo.put("workflow.toml", GATED_FLOW);
    fakes.worktrees.set_changed_files(&["factory.toml"]);
    let mut engine = Engine::new(fakes.ports(100)).unwrap();
    engine.dispatch(Command::ConnectRepo { repo: "me/app".into() }).unwrap();
    fakes.github.file_issue("Essay", "Write it.\n\n## Acceptance criteria\n\n1. Reads well\n", &["inbox"]);
    engine.dispatch(Command::Sync).unwrap();
    engine.dispatch(Command::ApproveAsWritten { card: 1, proof_kinds: vec![] }).unwrap();
    fakes.agent.scripted.lock().unwrap().push(ScriptedRun::clean("s1", &["Drafting"], 0.1, 2));
    engine.dispatch(Command::StartRun { card: 1, repo: "/repo".into(), prompt: None }).unwrap();
    engine
        .dispatch(Command::SetCriterion { card: 1, number: 1, state: factory_board_engine::CriterionState::NotApplicable, evidence: None })
        .unwrap();
    engine.dispatch(Command::MoveCard { card: 1, to: Phase::new("Sign off"), by: Mover::Founder }).unwrap();
    fakes.folders.put_file("/fake/worktrees/card-1", "post.md", "hello");

    let save = || Command::SaveToFolder { card: 1, repo: "/repo".into(), folder: Some("/out/posts".into()), overwrite: false };
    let err = engine.dispatch(save()).unwrap_err().to_string();
    assert!(err.contains("gated paths") && err.contains("factory.toml") && err.contains("Fix:"), "{err}");
    assert_eq!(fakes.folders.file("/out/posts", "post.md"), None, "nothing was saved");

    engine.dispatch(Command::ApproveMergeGate { card: 1 }).unwrap();
    engine.dispatch(save()).unwrap();
    assert_eq!(fakes.folders.file("/out/posts", "post.md").as_deref(), Some("hello"));
}

#[test]
fn saving_waits_for_the_founders_approval_of_a_changed_skill_or_orchestrator_instruction_file() {
    for path in [".claude/skills/write/SKILL.md", ".claude/orchestrator/writing.md"] {
        let fakes = Fakes::new();
        fakes.repo.put("factory.toml", "[repo]\nbase_branch = \"main\"\n");
        fakes.repo.put("workflow.toml", GATED_FLOW);
        fakes.worktrees.set_changed_files(&[path]);
        let mut engine = Engine::new(fakes.ports(100)).unwrap();
        engine.dispatch(Command::ConnectRepo { repo: "me/app".into() }).unwrap();
        fakes.github.file_issue("Essay", "Write it.\n\n## Acceptance criteria\n\n1. Reads well\n", &["inbox"]);
        engine.dispatch(Command::Sync).unwrap();
        engine.dispatch(Command::ApproveAsWritten { card: 1, proof_kinds: vec![] }).unwrap();
        fakes.agent.scripted.lock().unwrap().push(ScriptedRun::clean("s1", &["Drafting"], 0.1, 2));
        engine.dispatch(Command::StartRun { card: 1, repo: "/repo".into(), prompt: None }).unwrap();
        engine
            .dispatch(Command::SetCriterion { card: 1, number: 1, state: factory_board_engine::CriterionState::NotApplicable, evidence: None })
            .unwrap();
        engine.dispatch(Command::MoveCard { card: 1, to: Phase::new("Sign off"), by: Mover::Founder }).unwrap();
        fakes.folders.put_file("/fake/worktrees/card-1", "post.md", "hello");

        let save = || Command::SaveToFolder { card: 1, repo: "/repo".into(), folder: Some("/out/posts".into()), overwrite: false };
        let err = engine.dispatch(save()).unwrap_err().to_string();
        assert!(err.contains("gated paths") && err.contains(path) && err.contains("Fix:"), "{err}");
        assert_eq!(fakes.folders.file("/out/posts", "post.md"), None, "nothing was saved");

        engine.dispatch(Command::ApproveMergeGate { card: 1 }).unwrap();
        engine.dispatch(save()).unwrap();
        assert_eq!(fakes.folders.file("/out/posts", "post.md").as_deref(), Some("hello"));
    }
}
