//! Several Factories: each keeps its own Cards, switching shows the other's board, and the open
//! one is remembered across a restart. Through `Factories::dispatch` and its read accessors.

use factory_board_engine::fakes::Fakes;
use factory_board_engine::ports::RepoFiles;
use factory_board_engine::{Command, DraftCodebase, DraftHome, DraftStart, Factories, FactoryCommand, SourceChoice};

fn factories(fakes: &Fakes) -> Factories {
    Factories::new(fakes.ports(5_000), fakes.factory_store.clone()).unwrap()
}

fn say(f: &mut Factories, c: FactoryCommand) {
    f.dispatch(c).unwrap_or_else(|e| panic!("{e}"));
}

fn make(f: &mut Factories, fakes: &Fakes, name: &str, home: &str, code: &str, template: &str) {
    say(f, FactoryCommand::StartDraft { start: DraftStart::Scratch });
    say(f, FactoryCommand::SetDraftHome { home: DraftHome::Local { folder: home.into() } });
    say(f, FactoryCommand::SetDraftFactory { name: name.into(), description: String::new() });
    say(f, FactoryCommand::SetDraftCodebases { codebases: vec![DraftCodebase { name: "code".into(), folder: code.into(), repo: None, owns: String::new() }] });
    say(f, FactoryCommand::ChooseDraftTemplate { template: template.into() });
    say(f, FactoryCommand::ChooseDraftSource { source: SourceChoice::None });
    say(f, FactoryCommand::ReviewDraft);
    say(f, FactoryCommand::CreateFactory);
    // The fake repo is one flat folder: clear what Create wrote so the next Factory starts clean.
    fakes.repo.remove_dir(home, ".factory").unwrap();
}

fn two() -> (Fakes, Factories, String, String) {
    let fakes = Fakes::new();
    let mut f = factories(&fakes);
    make(&mut f, &fakes, "Issue tracker factory", "/home/issues", "/code/app", "software");
    let first = f.open_id().to_string();
    say(&mut f, FactoryCommand::Board(Command::CaptureIdea { title: "Fix the login".into() }));
    make(&mut f, &fakes, "SEO factory", "/home/seo", "/code/site", "seo-article");
    let second = f.open_id().to_string();
    say(&mut f, FactoryCommand::Board(Command::CaptureIdea { title: "Write the pricing article".into() }));
    (fakes, f, first, second)
}

fn titles(f: &Factories) -> Vec<String> {
    f.engine().state().cards.iter().map(|c| c.title.clone()).collect()
}

#[test]
fn two_factories_exist_and_switching_shows_the_others_board_with_nothing_shared() {
    let (_fakes, mut f, first, second) = two();
    assert_eq!(f.list().len(), 2);
    assert_eq!(titles(&f), vec!["Write the pricing article"]);
    assert_eq!(f.engine().state().project.as_ref().unwrap().folder, "/code/site");

    say(&mut f, FactoryCommand::OpenFactory { id: first.clone() });
    assert_eq!(f.open_id(), first);
    assert_eq!(titles(&f), vec!["Fix the login"]);
    assert_eq!(f.engine().state().project.as_ref().unwrap().folder, "/code/app");

    // A change in one is not seen in the other.
    say(&mut f, FactoryCommand::Board(Command::CaptureIdea { title: "Only here".into() }));
    say(&mut f, FactoryCommand::OpenFactory { id: second });
    assert_eq!(titles(&f), vec!["Write the pricing article"]);
}

#[test]
fn the_open_factory_is_remembered_across_a_restart() {
    let (fakes, mut f, first, _second) = two();
    say(&mut f, FactoryCommand::OpenFactory { id: first.clone() });
    drop(f);

    let again = factories(&fakes);
    assert_eq!(again.open_id(), first);
    assert_eq!(titles(&again), vec!["Fix the login"]);
    assert_eq!(again.list().len(), 2);
}

#[test]
fn create_adds_a_factory_and_opens_it_with_an_empty_board() {
    let (_fakes, f, first, second) = two();
    assert_eq!(f.list().len(), 2);
    assert_ne!(first, second);
    // The second was made last: it is the open one, and its board began empty of the first's cards.
    assert_eq!(f.open_id(), second);
    assert_eq!(titles(&f), vec!["Write the pricing article"]);
    let names: Vec<&str> = f.list().iter().map(|s| s.name.as_str()).collect();
    assert_eq!(names, vec!["Issue tracker factory", "SEO factory"]);
}

#[test]
fn each_factory_keeps_its_own_codebases() {
    let (_fakes, mut f, first, _second) = two();
    let seo_folders: Vec<String> = f.list().iter().find(|s| s.name == "SEO factory").unwrap().codebases.iter().map(|c| c.folder.clone()).collect();
    assert_eq!(seo_folders, vec!["/code/site"]);
    say(&mut f, FactoryCommand::OpenFactory { id: first });
    assert_eq!(f.engine().state().project.as_ref().unwrap().folder, "/code/app");
}

#[test]
fn opening_a_factory_that_does_not_exist_is_refused_and_keeps_the_open_one() {
    let (_fakes, mut f, _first, second) = two();
    assert!(f.dispatch(FactoryCommand::OpenFactory { id: "nope".into() }).is_err());
    assert_eq!(f.open_id(), second);
}

#[test]
fn removing_the_open_factory_opens_the_other_and_drops_the_removed_ones_board() {
    let (fakes, mut f, first, second) = two();
    let events = f.dispatch(FactoryCommand::RemoveFactory { id: second.clone() }).unwrap();
    assert!(events.iter().any(|e| matches!(e, factory_board_engine::FactoryEvent::FactoryRemoved { id } if *id == second)));
    assert_eq!(f.list().len(), 1);
    assert_eq!(f.open_id(), first);
    assert_eq!(titles(&f), vec!["Fix the login"]);
    assert_eq!(f.engine().state().project.as_ref().unwrap().folder, "/code/app");
    // What it saved is gone, and a restart does not bring it back.
    assert!(fakes.factory_store.board_of(&second).cards.is_empty());
    drop(f);
    let again = factories(&fakes);
    assert_eq!((again.list().len(), again.open_id()), (1, first.as_str()));
}

#[test]
fn removing_one_that_is_not_open_leaves_the_open_board_alone() {
    let (_fakes, mut f, first, second) = two();
    say(&mut f, FactoryCommand::Board(Command::CaptureIdea { title: "Still here".into() }));
    say(&mut f, FactoryCommand::RemoveFactory { id: first.clone() });
    assert_eq!(f.open_id(), second);
    assert!(titles(&f).contains(&"Still here".to_string()));
    assert!(f.list().iter().all(|s| s.id != first));
}

#[test]
fn the_only_factory_and_an_unknown_one_cannot_be_removed_and_nothing_changes() {
    let (_fakes, mut f, first, second) = two();
    assert!(f.dispatch(FactoryCommand::RemoveFactory { id: "nope".into() }).is_err());
    say(&mut f, FactoryCommand::RemoveFactory { id: first });
    let e = f.dispatch(FactoryCommand::RemoveFactory { id: second }).unwrap_err().to_string();
    assert!(e.contains("only Factory"), "{e}");
    assert_eq!(f.list().len(), 1);
    assert_eq!(titles(&f), vec!["Write the pricing article"]);
}

#[test]
fn removing_a_factory_does_not_touch_its_files() {
    let (fakes, mut f, _first, second) = two();
    fakes.repo.write("/home/seo", "keep.txt", "still mine").unwrap();
    say(&mut f, FactoryCommand::RemoveFactory { id: second });
    assert_eq!(fakes.repo.read("/home/seo", "keep.txt").unwrap().as_deref(), Some("still mine"));
}
