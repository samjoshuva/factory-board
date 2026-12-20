//! The one-folder start: choose a folder, and the draft fills itself and opens at the review.

use factory_board_engine::fakes::Fakes;
use factory_board_engine::{
    DraftStart, DraftStep, DraftView, Factories, FactoryCommand, FactoryEvent, SourceChoice,
};

const CODE: &str = "/code/app";

fn factories(fakes: &Fakes) -> Factories {
    Factories::new(fakes.ports(5_000), fakes.factory_store.clone()).unwrap()
}

fn choose(f: &mut Factories, folder: &str) -> Result<Vec<FactoryEvent>, String> {
    f.dispatch(FactoryCommand::StartDraft { start: DraftStart::Folder { folder: folder.into() } }).map_err(|e| e.to_string())
}

fn view(f: &Factories) -> DraftView {
    f.draft_view().unwrap().expect("a draft")
}

fn origin(fakes: &Fakes, url: &str) {
    fakes.repo.put_in(CODE, ".git/config", &format!("[core]\n\tbare = false\n[remote \"origin\"]\n\turl = {url}\n"));
}

#[test]
fn one_folder_is_enough_to_reach_the_review_and_create() {
    let fakes = Fakes::new();
    let mut f = factories(&fakes);
    choose(&mut f, "/code/app/").unwrap();

    let v = view(&f);
    assert_eq!(v.draft.step, DraftStep::Review, "{:?}", v.problems);
    assert!(v.reviewed);
    assert_eq!(v.draft.name, "app factory");
    assert_eq!(v.draft.codebases[0].folder, CODE);
    assert_eq!(v.draft.template.as_deref(), Some("software"));
    assert!(v.files.iter().any(|x| x.path == ".factory/factory.toml"));
    assert!(fakes.repo.list_all().is_empty(), "nothing is written before Create");

    f.dispatch(FactoryCommand::CreateFactory).unwrap();
    assert_eq!(f.list().last().unwrap().name, "app factory");
}

#[test]
fn a_github_copy_takes_its_issues_from_its_repo() {
    for url in ["git@github.com:acme/app.git", "https://github.com/acme/app", "ssh://git@github.com/acme/app.git"] {
        let fakes = Fakes::new();
        origin(&fakes, url);
        let mut f = factories(&fakes);
        choose(&mut f, CODE).unwrap();
        let v = view(&f);
        assert_eq!(v.draft.source, Some(SourceChoice::Github), "{url}");
        assert_eq!(v.draft.codebases[0].repo.as_deref(), Some("acme/app"), "{url}");
    }
}

#[test]
fn another_host_or_signed_out_means_no_source() {
    let fakes = Fakes::new();
    origin(&fakes, "git@gitlab.com:acme/app.git");
    let mut f = factories(&fakes);
    choose(&mut f, CODE).unwrap();
    assert_eq!(view(&f).draft.source, Some(SourceChoice::None));

    let fakes = Fakes::new();
    origin(&fakes, "git@github.com:acme/app.git");
    fakes.github.sign_out();
    let mut f = factories(&fakes);
    choose(&mut f, CODE).unwrap();
    assert_eq!(view(&f).draft.source, Some(SourceChoice::None));
}

#[test]
fn a_blueprint_already_in_the_folder_is_kept() {
    let fakes = Fakes::new();
    let mine = factory_board_engine::fakes::Fakes::new();
    let mut other = factories(&mine);
    choose(&mut other, CODE).unwrap();
    for file in view(&other).files.into_iter().filter(|x| x.path == ".factory/blueprint.toml" || x.path.starts_with(".claude/")) {
        // Unscoped: the fake lists a skill folder only for files put this way.
        fakes.repo.put(&file.path, &file.text);
    }

    let mut f = factories(&fakes);
    choose(&mut f, CODE).unwrap();
    let v = view(&f);
    assert_eq!(v.draft.step, DraftStep::Review, "{:?}", v.problems);
    assert!(!v.files.iter().any(|x| x.path == ".factory/blueprint.toml"));
}

#[test]
fn a_folder_that_already_holds_a_factory_is_linked() {
    let fakes = Fakes::new();
    fakes.repo.put_in(CODE, ".factory/factory.toml", "name = \"Theirs\"\n\n[[codebase]]\nname = \"app\"\nfolder = \"/code/app\"\n");
    let mut f = factories(&fakes);
    choose(&mut f, CODE).unwrap();
    let v = view(&f);
    assert_eq!(v.draft.name, "Theirs");
    assert!(matches!(v.draft.start, DraftStart::Link { .. }));
    assert_ne!(v.draft.step, DraftStep::Review);
}

#[test]
fn a_folder_that_is_not_there_is_refused_and_no_draft_starts() {
    let fakes = Fakes::new();
    fakes.folders.set_folder("/code/app", true);
    let mut f = factories(&fakes);
    assert!(choose(&mut f, "/code/gone").unwrap_err().contains("not a folder"));
    assert!(f.draft_view().unwrap().is_none());
}
