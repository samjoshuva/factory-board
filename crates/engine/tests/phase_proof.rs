//! A phase names the files that are its evidence; the person approving sees them, read from the
//! Card's own folder.

use factory_board_engine::workflow::{parse, DEFAULT_WORKFLOW};
use factory_board_engine::fakes::{Fakes, ScriptedRun};
use factory_board_engine::{Card, Command, Engine, Mover, Phase, Status};

const NOTES: &str = "/notes";
const FOLDER: &str = "/notes-cards/card-7";

const FLOW: &str = r#"
version = 1
default = "post"

[workflows.post]

[[workflows.post.phases]]
name = "Write"
step = "agent"
proof = ["draft.md", "sources/links.md", "missing.md"]

[[workflows.post.phases]]
name = "Look"
step = "approval"

[[workflows.post.phases]]
name = "Publish"
step = "deliver"
commands = ["./publish.sh"]
"#;

/// A Card that has written in its folder and now waits at the approval.
fn at_the_approval() -> (Fakes, Engine) {
    let fakes = Fakes::new();
    fakes.folders.set_folder(NOTES, false);
    fakes.repo.put("workflow.toml", FLOW);
    fakes.store.saved.lock().unwrap().cards.push(Card {
        id: 7,
        title: "Launch post".into(),
        phase: Phase::new("Write"),
        waiting: true,
        status: Status::Idle,
        kind: Default::default(),
        created_at: 0,
    });
    fakes.agent.scripted.lock().unwrap().push(ScriptedRun::clean("s", &["Wrote"], 0.1, 1));
    let mut engine = Engine::new(fakes.ports(1)).unwrap();
    engine.dispatch(Command::ConnectFolder { folder: NOTES.into() }).unwrap();
    engine.dispatch(Command::StartRun { card: 7, repo: NOTES.into(), prompt: None }).unwrap();
    fakes.folders.put_file(FOLDER, "draft.md", "# Hello\n");
    fakes.folders.put_file(FOLDER, "sources/links.md", "one\n");
    engine.dispatch(Command::MoveCard { card: 7, to: Phase::new("Look"), by: Mover::Founder }).unwrap();
    (fakes, engine)
}

#[test]
fn the_approval_shows_the_named_files_from_the_cards_folder() {
    let (_fakes, engine) = at_the_approval();
    let files = engine.card_page(7).unwrap().proof_files;
    let found: Vec<_> = files.iter().filter(|f| !f.missing).map(|f| (f.phase.as_str(), f.name.as_str(), f.text.as_deref())).collect();
    assert_eq!(found, vec![("Write", "draft.md", Some("# Hello\n")), ("Write", "sources/links.md", Some("one\n"))]);
}

#[test]
fn a_named_file_that_is_missing_is_called_out() {
    let (_fakes, engine) = at_the_approval();
    let files = engine.card_page(7).unwrap().proof_files;
    let missing: Vec<_> = files.iter().filter(|f| f.missing).map(|f| f.name.as_str()).collect();
    assert_eq!(missing, vec!["missing.md"]);
}

#[test]
fn another_cards_files_are_not_shown() {
    let (fakes, engine) = at_the_approval();
    fakes.folders.put_file("/notes-cards/card-8", "missing.md", "not mine");
    let files = engine.card_page(7).unwrap().proof_files;
    assert!(files.iter().any(|f| f.name == "missing.md" && f.missing));
}

#[test]
fn nothing_is_shown_before_a_person_is_asked() {
    let (_fakes, mut engine) = at_the_approval();
    engine.dispatch(Command::MoveCard { card: 7, to: Phase::new("Write"), by: Mover::Founder }).unwrap();
    assert!(engine.card_page(7).unwrap().proof_files.is_empty());
}

#[test]
fn a_file_outside_the_cards_folder_cannot_be_named() {
    for bad in ["../card-8/draft.md", "/etc/passwd", "a/../../b.md", ""] {
        let text = FLOW.replacen("\"draft.md\"", &format!("\"{bad}\""), 1);
        let why = parse(&text).unwrap_err().join("\n");
        assert!(why.contains("Card's own folder"), "{bad}: {why}");
    }
    assert!(parse(DEFAULT_WORKFLOW).is_ok());
}
