//! The new-factory flow, linking a home that already holds a Factory: the draft fills in from
//! its Factory file, Codebases still need a local folder each, and Create writes nothing that is
//! already in the home. Through `Factories::dispatch` and its read accessors, with the fakes.

use factory_board_engine::fakes::Fakes;
use factory_board_engine::{DraftCodebase, DraftStart, DraftStep, DraftView, Factories, FactoryCommand, SourceChoice};

const HOME: &str = "/home/issues";
const BLUEPRINT: &str = include_str!("../src/software.toml");
const FACTORY: &str = r#"name = "Issue tracker factory"
description = "Builds the tracker."

[[codebase]]
name = "api"
folder = "/teammate/api"
owns = "The HTTP API"

[[codebase]]
name = "ui"
folder = "/teammate/ui"
owns = "The React app"
"#;

fn factories(fakes: &Fakes) -> Factories {
    Factories::new(fakes.ports(5_000), fakes.factory_store.clone()).unwrap()
}

fn say(f: &mut Factories, c: FactoryCommand) {
    f.dispatch(c).unwrap_or_else(|e| panic!("{e}"));
}

fn refused(f: &mut Factories, c: FactoryCommand) -> String {
    f.dispatch(c).expect_err("should be refused").to_string()
}

fn view(f: &Factories) -> DraftView {
    f.draft_view().unwrap().expect("a draft")
}

fn link() -> FactoryCommand {
    FactoryCommand::StartDraft { start: DraftStart::Link { folder: HOME.into() } }
}

fn cb(name: &str, folder: &str, owns: &str) -> DraftCodebase {
    DraftCodebase { name: name.into(), folder: folder.into(), repo: None, owns: owns.into() }
}

fn with_factory_home(fakes: &Fakes) {
    fakes.repo.put(".factory/factory.toml", FACTORY);
    fakes.repo.put(".factory/blueprint.toml", BLUEPRINT);
    // The Codebases carry the skills the Blueprint names.
    for skill in ["triage-bug", "plan-ticket", "build-ticket"] {
        fakes.repo.put(&format!(".claude/skills/{skill}/SKILL.md"), "mine\n");
    }
    fakes.folders.set_folder("/mine/api", true);
    fakes.folders.set_folder("/mine/ui", true);
}

#[test]
fn linking_a_home_with_a_factory_fills_the_draft_from_its_file() {
    let fakes = Fakes::new();
    with_factory_home(&fakes);
    let before = fakes.repo.list_all();
    let mut f = factories(&fakes);
    say(&mut f, link());
    let v = view(&f);
    assert_eq!(v.draft.name, "Issue tracker factory");
    assert_eq!(v.draft.description, "Builds the tracker.");
    assert_eq!(v.draft.codebases.len(), 2);
    assert_eq!(v.draft.codebases[1].owns, "The React app");
    assert_eq!(v.draft.source, Some(SourceChoice::None));
    assert!(v.draft.blueprint_in_home);
    assert!(v.done.contains(&DraftStep::Home) && v.done.contains(&DraftStep::Blueprint));
    // Nothing was written by linking.
    assert_eq!(fakes.repo.list_all(), before);
}

#[test]
fn a_home_without_a_factory_says_so_in_plain_words() {
    let fakes = Fakes::new();
    let mut f = factories(&fakes);
    let why = refused(&mut f, link());
    assert!(why.contains(HOME) && why.contains(".factory") && why.contains("Fix:"), "{why}");
    assert!(f.draft_view().unwrap().is_none());
}

#[test]
fn a_factory_file_that_cannot_be_read_is_said_with_the_fix() {
    let fakes = Fakes::new();
    fakes.repo.put(".factory/factory.toml", "name = \n");
    let mut f = factories(&fakes);
    let why = refused(&mut f, link());
    assert!(why.contains("Fix:"), "{why}");
}

#[test]
fn the_codebases_need_a_folder_on_this_machine_before_the_step_is_done() {
    let fakes = Fakes::new();
    with_factory_home(&fakes);
    let mut f = factories(&fakes);
    say(&mut f, link());
    let v = view(&f);
    assert!(!v.done.contains(&DraftStep::Factory), "the teammate's folders are not ours");
    assert_eq!(v.absent_folders, vec!["/teammate/api".to_string(), "/teammate/ui".to_string()]);

    let why = refused(
        &mut f,
        FactoryCommand::SetDraftCodebases { codebases: vec![cb("api", "/nowhere/api", "The HTTP API"), cb("ui", "/mine/ui", "The React app")] },
    );
    assert!(why.contains("/nowhere/api") && why.contains("Fix:"), "{why}");

    say(
        &mut f,
        FactoryCommand::SetDraftCodebases { codebases: vec![cb("api", "/mine/api", "The HTTP API"), cb("ui", "/mine/ui", "The React app")] },
    );
    let v = view(&f);
    assert!(v.done.contains(&DraftStep::Factory));
    assert!(v.absent_folders.is_empty());
}

#[test]
fn create_opens_the_factory_without_writing_what_is_already_in_the_home() {
    let fakes = Fakes::new();
    with_factory_home(&fakes);
    let mut f = factories(&fakes);
    say(&mut f, link());
    say(
        &mut f,
        FactoryCommand::SetDraftCodebases { codebases: vec![cb("api", "/mine/api", "The HTTP API"), cb("ui", "/mine/ui", "The React app")] },
    );
    say(&mut f, FactoryCommand::ReviewDraft);
    let v = view(&f);
    assert!(!v.files.iter().any(|x| x.path.starts_with(".factory/")), "{:?}", v.files.iter().map(|x| &x.path).collect::<Vec<_>>());
    let way = v.way.expect("the home's Blueprint is still read and shown");
    assert!(!way.outline.blueprints[0].phases.is_empty());

    say(&mut f, FactoryCommand::CreateFactory);
    assert_eq!(fakes.repo.get(".factory/factory.toml").as_deref(), Some(FACTORY));
    assert_eq!(fakes.repo.get(".factory/blueprint.toml").as_deref(), Some(BLUEPRINT));
    assert_eq!(f.list().last().unwrap().name, "Issue tracker factory");
    assert_eq!(f.list().last().unwrap().home.as_deref(), Some(HOME));
    assert_eq!(f.list().last().unwrap().codebases[0].folder, "/mine/api");
    assert!(f.draft_view().unwrap().is_none());
}

#[test]
fn linking_does_not_trip_the_already_holds_a_factory_check_and_the_home_cannot_change() {
    let fakes = Fakes::new();
    with_factory_home(&fakes);
    let mut f = factories(&fakes);
    say(&mut f, link());
    assert!(view(&f).problems.iter().all(|p| !p.contains("already holds")), "{:?}", view(&f).problems);
    let why = refused(&mut f, FactoryCommand::SetDraftHome { home: factory_board_engine::DraftHome::Local { folder: "/elsewhere".into() } });
    assert!(why.contains("Fix:"), "{why}");
}

#[test]
fn a_linked_home_with_no_blueprint_asks_for_a_template_and_writes_only_that() {
    let fakes = Fakes::new();
    fakes.repo.put(".factory/factory.toml", FACTORY);
    fakes.folders.set_folder("/mine/api", true);
    fakes.folders.set_folder("/mine/ui", true);
    let mut f = factories(&fakes);
    say(&mut f, link());
    assert!(!view(&f).draft.blueprint_in_home);
    assert!(!view(&f).done.contains(&DraftStep::Blueprint));
    say(&mut f, FactoryCommand::ChooseDraftTemplate { template: "software".into() });
    say(
        &mut f,
        FactoryCommand::SetDraftCodebases { codebases: vec![cb("api", "/mine/api", "The HTTP API"), cb("ui", "/mine/ui", "The React app")] },
    );
    say(&mut f, FactoryCommand::ReviewDraft);
    let paths: Vec<String> = view(&f).files.iter().filter(|x| x.path.starts_with(".factory/")).map(|x| x.path.clone()).collect();
    assert_eq!(paths, vec![".factory/blueprint.toml".to_string()]);
}
