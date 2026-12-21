//! The person approving sees the files the work left behind, read from the Card's own folder.

use factory_board_engine::fakes::{Fakes, ScriptedRun};
use factory_board_engine::{Card, Command, Engine, Mover, Phase, Status};

const NOTES: &str = "/notes";
const FOLDER: &str = "/notes-cards/card-7";

const FLOW: &str = r#"
version = 2

[blueprints.post]
deliver = { commands = ["./publish.sh"] }

[[blueprints.post.steps]]
name = "Write"
"#;

/// A Card that has written in its folder and now waits at the approval.
fn at_the_approval() -> (Fakes, Engine) {
    let fakes = Fakes::new();
    fakes.folders.set_folder(NOTES, false);
    fakes.repo.put("blueprint.toml", FLOW);
    fakes.store.saved.lock().unwrap().cards.push(Card {
        id: 7,
        title: "Launch post".into(),
        phase: Phase::new("Write"),
        waiting: true,
        status: Status::Idle,
        kind: Default::default(),
        created_at: 0, origin: Default::default(),
    });
    fakes.agent.scripted.lock().unwrap().push(ScriptedRun::clean("s", &["Wrote"], 0.1, 1));
    let mut engine = Engine::new(fakes.ports(1)).unwrap();
    engine.dispatch(Command::ConnectFolder { folder: NOTES.into() }).unwrap();
    engine.dispatch(Command::StartRun { card: 7, repo: NOTES.into(), prompt: None }).unwrap();
    fakes.folders.put_file(FOLDER, "draft.md", "# Hello\n");
    fakes.folders.put_file(FOLDER, "sources/links.md", "one\n");
    assert_eq!(engine.state().cards[0].phase.as_str(), "Review");
    (fakes, engine)
}

#[test]
fn the_review_shows_the_files_in_the_cards_folder_and_no_other_cards() {
    let (fakes, engine) = at_the_approval();
    fakes.folders.put_file("/notes-cards/card-8", "other.md", "not mine");
    let files = engine.card_page(7).unwrap().proof_files;
    let found: Vec<_> = files.iter().map(|f| (f.phase.as_str(), f.name.as_str(), f.text.as_deref())).collect();
    assert_eq!(found, vec![("Review", "draft.md", Some("# Hello\n")), ("Review", "sources/links.md", Some("one\n"))]);
}

#[test]
fn nothing_is_shown_before_a_person_is_asked() {
    let (_fakes, mut engine) = at_the_approval();
    engine.dispatch(Command::MoveCard { card: 7, to: Phase::new("Write"), by: Mover::Founder }).unwrap();
    assert!(engine.card_page(7).unwrap().proof_files.is_empty());
}
