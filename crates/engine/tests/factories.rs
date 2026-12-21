//! The Factories seam above one Engine: listing, opening, and an old board loading as a Factory.

use factory_board_engine::fakes::Fakes;
use factory_board_engine::{Command, Event, FactoryCommand, FactoryEvent, Factories};

/// A board saved before Factories: one folder, one card.
fn old_board() -> Fakes {
    let fakes = Fakes::new();
    let mut engine = factory_board_engine::Engine::new(fakes.ports(1_000)).unwrap();
    engine.dispatch(Command::ConnectFolder { folder: "/work/acme-app".into() }).unwrap();
    engine.dispatch(Command::CaptureIdea { title: "Keep me".into() }).unwrap();
    fakes
}

fn factories(fakes: &Fakes) -> Factories {
    Factories::new(fakes.ports(2_000), fakes.factory_store.clone()).unwrap()
}

#[test]
fn an_old_board_loads_as_one_factory_with_one_codebase_named_after_its_folder() {
    let fakes = old_board();
    let f = factories(&fakes);

    let list = f.list();
    assert_eq!(list.len(), 1);
    assert_eq!(f.open_id(), list[0].id);
    assert_eq!(list[0].codebases.len(), 1);
    assert_eq!(list[0].codebases[0].name, "acme-app");
    assert_eq!(list[0].codebases[0].folder, "/work/acme-app");
}

#[test]
fn the_old_boards_cards_and_folder_are_unchanged() {
    let fakes = old_board();
    let f = factories(&fakes);

    let state = f.engine().state();
    assert_eq!(state.cards.iter().map(|c| c.title.as_str()).collect::<Vec<_>>(), vec!["Keep me"]);
    assert_eq!(state.project.as_ref().unwrap().folder, "/work/acme-app");
}

#[test]
fn a_fresh_install_has_one_empty_factory() {
    let fakes = Fakes::new();
    let f = factories(&fakes);
    assert_eq!(f.list().len(), 1);
    assert!(f.list()[0].codebases.is_empty());
    assert!(f.engine().state().cards.is_empty());
}

#[test]
fn board_commands_go_through_the_open_factory_and_are_saved_on_its_own() {
    let fakes = old_board();
    let mut f = factories(&fakes);

    let events = f.dispatch(FactoryCommand::Board(Command::CaptureIdea { title: "Second".into() })).unwrap();
    assert!(matches!(&events[0], FactoryEvent::Board(e) if matches!(e.first(), Some(Event::CardCaptured { .. }))), "{events:?}");

    let id = f.open_id().to_string();
    let saved = fakes.factory_store.board_of(&id);
    assert_eq!(saved.cards.len(), 2);
    // The old board is read once and left as it was.
    assert_eq!(fakes.store.saved.lock().unwrap().cards.len(), 1);
}

#[test]
fn the_old_board_is_read_once_then_the_factorys_own_board_wins() {
    let fakes = old_board();
    let mut f = factories(&fakes);
    f.dispatch(FactoryCommand::Board(Command::CaptureIdea { title: "Second".into() })).unwrap();
    drop(f);

    let again = factories(&fakes);
    assert_eq!(again.list().len(), 1);
    assert_eq!(again.engine().state().cards.len(), 2);
}

#[test]
fn opening_a_factory_that_does_not_exist_is_refused() {
    let fakes = Fakes::new();
    let mut f = factories(&fakes);
    assert!(f.dispatch(FactoryCommand::OpenFactory { id: "nope".into() }).is_err());
    let id = f.open_id().to_string();
    let events = f.dispatch(FactoryCommand::OpenFactory { id: id.clone() }).unwrap();
    assert_eq!(events, vec![FactoryEvent::FactoryOpened { id }]);
}

// --- The Factory file: .factory/factory.toml in the Factory's home ---

use factory_board_engine::{FactoryCodebase, FactoryFile, SourceChoice};

fn sample_file() -> FactoryFile {
    FactoryFile {
        name: "Issue tracker factory".into(),
        description: "The tracker product.".into(),
        default_blueprint: Some("build".into()),
        review_children: false,
        codebases: vec![
            FactoryCodebase { name: "api".into(), folder: "/work/api".into(), repo: Some("acme/api".into()), owns: "The HTTP API".into() },
            FactoryCodebase { name: "ui".into(), folder: "/work/ui".into(), repo: None, owns: "The React app".into() },
        ],
        source: Some(SourceChoice::None),
        issues_repo: None,
        orchestrator: None,
    }
}

fn save_file(f: &mut Factories, file: FactoryFile) -> Result<Vec<FactoryEvent>, String> {
    f.dispatch(FactoryCommand::SaveFactoryFile { file }).map_err(|e| e.to_string())
}

#[test]
fn a_factory_file_is_written_to_the_homes_dot_factory_folder_and_read_back() {
    let fakes = old_board();
    let mut f = factories(&fakes);
    assert_eq!(f.factory_file().unwrap(), None, "no file until one is written");

    save_file(&mut f, sample_file()).unwrap();

    let text = fakes.repo.get(".factory/factory.toml").expect("written in .factory");
    assert!(text.contains("name = \"Issue tracker factory\""), "{text}");
    assert_eq!(f.factory_file().unwrap(), Some(sample_file()));
    let listed = &f.list()[0];
    assert_eq!(listed.name, "Issue tracker factory");
    assert_eq!(listed.codebases.iter().map(|c| c.name.as_str()).collect::<Vec<_>>(), vec!["api", "ui"]);
    assert_eq!(listed.codebases[0].owns, "The HTTP API");
}

#[test]
fn a_factory_file_a_person_wrote_by_hand_is_read() {
    let fakes = old_board();
    fakes.repo.put(
        ".factory/factory.toml",
        "name = \"Hand\"\n\n[[codebase]]\nname = \"app\"\nfolder = \"/work/app\"\nowns = \"all of it\"\n\n[orchestrator]\nopen_pull_request = true\n",
    );
    let f = factories(&fakes);
    let file = f.factory_file().unwrap().unwrap();
    assert_eq!(file.name, "Hand");
    assert_eq!(file.codebases[0].folder, "/work/app");
    assert!(file.orchestrator.unwrap().open_pull_request);
}

#[test]
fn a_bad_factory_file_is_refused_in_plain_words_naming_the_line() {
    let fakes = old_board();
    fakes.repo.put(".factory/factory.toml", "name = \"Hand\"\ndescripton = \"typo\"\n");
    let f = factories(&fakes);
    let err = f.factory_file().unwrap_err().to_string();
    assert!(err.contains("line 2"), "{err}");
    assert!(err.contains("descripton"), "{err}");
    assert!(err.contains("Fix:"), "{err}");
}

#[test]
fn a_factory_file_with_a_value_that_makes_no_sense_names_what_to_fix() {
    let fakes = old_board();
    fakes.repo.put(
        ".factory/factory.toml",
        "name = \"\"\n\n[[codebase]]\nname = \"a\"\nfolder = \"/x\"\n\n[[codebase]]\nname = \"a\"\nfolder = \"/y\"\n",
    );
    let err = factories(&fakes).factory_file().unwrap_err().to_string();
    assert!(err.contains("name is empty"), "{err}");
    assert!(err.contains("\"a\""), "two Codebases with one name: {err}");
}

#[test]
fn saving_a_factory_file_with_no_name_writes_nothing() {
    let fakes = old_board();
    let mut f = factories(&fakes);
    let mut file = sample_file();
    file.name = " ".into();
    assert!(save_file(&mut f, file).unwrap_err().contains("name"));
    assert!(fakes.repo.get(".factory/factory.toml").is_none());
}

#[test]
fn a_codebase_entry_with_no_folder_names_its_line() {
    let fakes = old_board();
    fakes.repo.put(".factory/factory.toml", "name = \"Hand\"\n\n[[codebase]]\nname = \"a\"\nfolder = \"/x\"\n\n[[codebase]]\nname = \"b\"\nfolder = \"\"\n");
    let err = factories(&fakes).factory_file().unwrap_err().to_string();
    assert!(err.contains("line 7"), "the entry starts on line 7: {err}");

    fakes.repo.put(".factory/factory.toml", "name = \"Hand\"\n\n[[codebase]]\nname = \"a\"\n");
    let err = factories(&fakes).factory_file().unwrap_err().to_string();
    assert!(err.contains("line "), "a missing folder is placed too: {err}");
}
