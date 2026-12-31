//! The new-factory flow, local path: start from scratch, a home on this machine, a name and a
//! Codebase, a Template, no Source, review, create. Through `Factories::dispatch` and its read
//! accessors, with the fakes.

use factory_board_engine::fakes::{Fakes, ScriptedRun};
use factory_board_engine::{
    DraftCodebase, DraftHome, DraftStart, DraftStep, DraftView, Factories, FactoryCommand, FactoryEvent, SourceChoice,
};

const HOME: &str = "/home/issues";
const CODE: &str = "/code/app";

fn factories(fakes: &Fakes) -> Factories {
    Factories::new(fakes.ports(5_000), fakes.factory_store.clone()).unwrap()
}

fn say(f: &mut Factories, c: FactoryCommand) -> Vec<FactoryEvent> {
    f.dispatch(c).unwrap_or_else(|e| panic!("{e}"))
}

fn refused(f: &mut Factories, c: FactoryCommand) -> String {
    f.dispatch(c).expect_err("should be refused").to_string()
}

fn codebase(owns: &str) -> DraftCodebase {
    DraftCodebase { name: "app".into(), folder: CODE.into(), repo: None, owns: owns.into() }
}

/// Everything entered, up to the point of reviewing.
fn filled(f: &mut Factories) {
    say(f, FactoryCommand::StartDraft { start: DraftStart::Scratch });
    say(f, FactoryCommand::SetDraftHome { home: DraftHome::Local { folder: HOME.into() } });
    say(f, FactoryCommand::SetDraftFactory { name: "Issue tracker factory".into(), description: "Builds the tracker.".into() });
    say(f, FactoryCommand::SetDraftCodebases { codebases: vec![codebase("The React app")] });
    say(f, FactoryCommand::ChooseDraftTemplate { template: "software".into() });
    say(f, FactoryCommand::ChooseDraftSource { source: SourceChoice::None });
}

fn view(f: &Factories) -> DraftView {
    f.draft_view().unwrap().expect("a draft")
}

#[test]
fn a_fresh_install_is_a_first_visit_with_no_draft() {
    let fakes = Fakes::new();
    let f = factories(&fakes);
    assert!(f.first_visit());
    assert!(f.draft_view().unwrap().is_none());
}

#[test]
fn nothing_is_written_anywhere_before_create() {
    let fakes = Fakes::new();
    let mut f = factories(&fakes);
    filled(&mut f);
    say(&mut f, FactoryCommand::ReviewDraft);

    assert!(fakes.repo.list_all().is_empty(), "{:?}", fakes.repo.list_all());
    assert!(fakes.agent.requests.lock().unwrap().is_empty());
    assert_eq!(f.list().len(), 1);
    assert!(f.list()[0].codebases.is_empty(), "the Factory is not made yet");
}

#[test]
fn the_draft_survives_a_reload_and_discard_removes_it() {
    let fakes = Fakes::new();
    let mut f = factories(&fakes);
    filled(&mut f);
    drop(f);

    let mut again = factories(&fakes);
    let v = view(&again);
    assert_eq!(v.draft.name, "Issue tracker factory");
    assert_eq!(v.draft.codebases[0].folder, CODE);
    assert_eq!(v.draft.template.as_deref(), Some("software"));

    say(&mut again, FactoryCommand::DiscardDraft);
    assert!(again.draft_view().unwrap().is_none());
    drop(again);
    assert!(factories(&fakes).draft_view().unwrap().is_none());
}

#[test]
fn going_back_keeps_what_was_entered_and_the_view_says_which_steps_are_done() {
    let fakes = Fakes::new();
    let mut f = factories(&fakes);
    say(&mut f, FactoryCommand::StartDraft { start: DraftStart::Scratch });
    assert!(view(&f).done.contains(&DraftStep::Start));
    assert!(!view(&f).done.contains(&DraftStep::Home));

    filled(&mut f);
    say(&mut f, FactoryCommand::ReviewDraft);
    assert_eq!(view(&f).draft.step, DraftStep::Review);

    say(&mut f, FactoryCommand::GoToStep { step: DraftStep::Home });
    let v = view(&f);
    assert_eq!(v.draft.step, DraftStep::Home);
    assert_eq!(v.draft.name, "Issue tracker factory");
    assert_eq!(v.draft.home, Some(DraftHome::Local { folder: HOME.into() }));
    for step in [DraftStep::Start, DraftStep::Home, DraftStep::Factory, DraftStep::Blueprint, DraftStep::Source] {
        assert!(v.done.contains(&step), "{step:?}");
    }
}

#[test]
fn a_step_cannot_be_skipped_to() {
    let fakes = Fakes::new();
    let mut f = factories(&fakes);
    say(&mut f, FactoryCommand::StartDraft { start: DraftStart::Scratch });
    let why = refused(&mut f, FactoryCommand::GoToStep { step: DraftStep::Factory });
    assert!(why.contains("Fix:"), "{why}");
}

#[test]
fn review_shows_every_file_in_full_and_every_command_read_from_the_drafted_files() {
    let fakes = Fakes::new();
    let mut f = factories(&fakes);
    filled(&mut f);
    say(&mut f, FactoryCommand::ReviewDraft);
    let v = view(&f);

    let paths: Vec<(&str, &str)> = v.files.iter().map(|x| (x.folder.as_str(), x.path.as_str())).collect();
    assert!(paths.contains(&(HOME, ".factory/factory.toml")), "{paths:?}");
    assert!(paths.contains(&(HOME, ".factory/blueprint.toml")), "{paths:?}");
    assert!(paths.contains(&(CODE, "project.toml")), "{paths:?}");
    assert!(paths.iter().any(|(d, p)| *d == CODE && p.starts_with(".claude/skills/")), "{paths:?}");

    let factory_file = &v.files.iter().find(|x| x.path == ".factory/factory.toml").unwrap().text;
    assert!(factory_file.contains("Issue tracker factory") && factory_file.contains("The React app"), "{factory_file}");
    assert!(v.files.iter().all(|x| x.before.is_none()));

    let template_text = v.files.iter().find(|x| x.path == ".factory/blueprint.toml").unwrap().text.clone();
    let software = f.engine().blueprint_templates().into_iter().find(|t| t.id == "software").unwrap();

    let way = v.way.expect("read from the drafted files");
    let drafted: Vec<&str> = way.outline.blueprints[0].steps.iter().map(|s| s.step.name.as_str()).collect();
    assert_eq!(drafted, software.steps.iter().map(|s| s.step.name.as_str()).collect::<Vec<_>>());
    assert!(factory_board_engine::blueprint::parse(&template_text).is_ok());
    assert!(way.commands.iter().flat_map(|p| &p.commands).all(|c| !c.approved));
    assert!(v.problems.is_empty(), "{:?}", v.problems);
}

#[test]
fn create_writes_the_files_and_lands_on_the_new_factorys_board() {
    let fakes = Fakes::new();
    let mut f = factories(&fakes);
    filled(&mut f);
    say(&mut f, FactoryCommand::ReviewDraft);
    let reviewed: Vec<_> = view(&f).files.iter().map(|x| (x.path.clone(), x.text.clone())).collect();
    let commands: Vec<String> = view(&f).way.unwrap().commands.iter().flat_map(|p| p.commands.iter().map(|c| c.command.clone())).collect();

    let events = say(&mut f, FactoryCommand::CreateFactory);
    assert!(matches!(&events[0], FactoryEvent::FactoryCreated { .. }), "{events:?}");

    for (path, text) in &reviewed {
        assert_eq!(fakes.repo.get(path).as_deref(), Some(text.as_str()), "{path}");
    }
    assert!(f.draft_view().unwrap().is_none());
    assert!(!f.first_visit());
    // The empty one that stood in for a first visit is replaced, not kept beside it.
    assert_eq!(f.list().len(), 1);
    let made = &f.list()[0];
    assert_eq!(made.name, "Issue tracker factory");
    assert_eq!(made.home.as_deref(), Some(HOME));
    assert_eq!(made.codebases[0].folder, CODE);
    assert_eq!(made.codebases[0].owns, "The React app");
    assert_eq!(f.open_id(), made.id);
    assert_eq!(f.engine().state().project.as_ref().unwrap().folder, CODE);
    assert_eq!(f.engine().state().github.source, SourceChoice::None);

    // Accepting approved the commands that were shown.
    let approved: Vec<String> = f.engine().state().command_approvals.iter().map(|a| a.command.clone()).collect();
    for c in &commands {
        assert!(approved.contains(c), "{c} not approved");
    }
    // The Factory reads from its home from now on.
    assert!(f.factory_file().unwrap().is_some());
}

#[test]
fn a_second_factory_is_added_beside_one_that_has_work() {
    let fakes = Fakes::new();
    let mut f = factories(&fakes);
    filled(&mut f);
    say(&mut f, FactoryCommand::ReviewDraft);
    say(&mut f, FactoryCommand::CreateFactory);
    let first = f.open_id().to_string();
    // The fake repo is one flat folder: the second home is a different folder, so clear the first's.
    use factory_board_engine::ports::RepoFiles;
    fakes.repo.remove_dir(HOME, ".factory").unwrap();

    say(&mut f, FactoryCommand::StartDraft { start: DraftStart::Scratch });
    say(&mut f, FactoryCommand::SetDraftHome { home: DraftHome::Local { folder: "/home/seo".into() } });
    say(&mut f, FactoryCommand::SetDraftFactory { name: "SEO factory".into(), description: String::new() });
    say(&mut f, FactoryCommand::SetDraftCodebases { codebases: vec![DraftCodebase { name: "site".into(), folder: "/code/site".into(), repo: None, owns: String::new() }] });
    say(&mut f, FactoryCommand::ChooseDraftTemplate { template: "software".into() });
    say(&mut f, FactoryCommand::ChooseDraftSource { source: SourceChoice::None });
    say(&mut f, FactoryCommand::ReviewDraft);
    say(&mut f, FactoryCommand::CreateFactory);

    assert_eq!(f.list().len(), 2);
    assert_ne!(f.open_id(), first);
    assert_eq!(f.list().iter().find(|x| x.id == first).unwrap().name, "Issue tracker factory");
}

#[test]
fn create_is_refused_if_a_reviewed_file_changed_on_disk_since_review() {
    let fakes = Fakes::new();
    let mut f = factories(&fakes);
    filled(&mut f);
    say(&mut f, FactoryCommand::ReviewDraft);

    fakes.repo.put(".factory/blueprint.toml", "someone edited this\n");
    let why = refused(&mut f, FactoryCommand::CreateFactory);
    assert!(why.contains(".factory/blueprint.toml") && why.contains("changed"), "{why}");
    assert!(why.contains("Fix:"), "{why}");
    // Nothing else was written, and the draft is still there to read again.
    assert!(fakes.repo.get(".factory/factory.toml").is_none());
    assert!(fakes.repo.get("project.toml").is_none());
    assert!(f.draft_view().unwrap().is_some());
}

#[test]
fn a_file_that_appeared_after_review_also_stops_create() {
    let fakes = Fakes::new();
    let mut f = factories(&fakes);
    filled(&mut f);
    say(&mut f, FactoryCommand::ReviewDraft);
    fakes.repo.put("project.toml", "[repo]\nbase_branch = \"trunk\"\n");
    let why = refused(&mut f, FactoryCommand::CreateFactory);
    assert!(why.contains("changed"), "{why}");
    assert!(fakes.repo.get(".factory/factory.toml").is_none());
}

#[test]
fn create_needs_a_review_and_a_change_after_it_means_reviewing_again() {
    let fakes = Fakes::new();
    let mut f = factories(&fakes);
    filled(&mut f);
    assert!(refused(&mut f, FactoryCommand::CreateFactory).contains("review"));

    say(&mut f, FactoryCommand::ReviewDraft);
    say(&mut f, FactoryCommand::SetDraftFactory { name: "Renamed".into(), description: String::new() });
    assert!(!view(&f).reviewed);
    assert!(refused(&mut f, FactoryCommand::CreateFactory).contains("review"));
    assert!(fakes.repo.list_all().is_empty());
}

#[test]
fn a_home_that_already_holds_a_factory_is_not_overwritten() {
    let fakes = Fakes::new();
    fakes.repo.put(".factory/factory.toml", "name = \"Theirs\"\n");
    let mut f = factories(&fakes);
    filled(&mut f);
    assert!(view(&f).problems.iter().any(|p| p.contains("already holds a Factory")), "{:?}", view(&f).problems);
    assert!(f.dispatch(FactoryCommand::ReviewDraft).is_err());
    assert_eq!(fakes.repo.get(".factory/factory.toml").as_deref(), Some("name = \"Theirs\"\n"));
}

#[test]
fn an_existing_codebase_file_and_skill_are_left_alone() {
    let fakes = Fakes::new();
    fakes.repo.put("project.toml", "[repo]\nbase_branch = \"trunk\"\n");
    fakes.repo.put(".claude/skills/plan-ticket/SKILL.md", "mine\n");
    let mut f = factories(&fakes);
    filled(&mut f);
    say(&mut f, FactoryCommand::ReviewDraft);
    let paths: Vec<String> = view(&f).files.iter().map(|x| x.path.clone()).collect();
    assert!(!paths.contains(&"project.toml".to_string()), "{paths:?}");
    assert!(!paths.contains(&".claude/skills/plan-ticket/SKILL.md".to_string()), "{paths:?}");
    say(&mut f, FactoryCommand::CreateFactory);
    assert_eq!(fakes.repo.get("project.toml").as_deref(), Some("[repo]\nbase_branch = \"trunk\"\n"));
    assert_eq!(fakes.repo.get(".claude/skills/plan-ticket/SKILL.md").as_deref(), Some("mine\n"));
}

#[test]
fn what_each_step_needs_is_said_in_plain_words() {
    let fakes = Fakes::new();
    let mut f = factories(&fakes);
    say(&mut f, FactoryCommand::StartDraft { start: DraftStart::Scratch });
    assert!(refused(&mut f, FactoryCommand::SetDraftHome { home: DraftHome::Local { folder: " ".into() } }).contains("Fix:"));
    assert!(refused(&mut f, FactoryCommand::ChooseDraftTemplate { template: "nope".into() }).contains("template"));
    say(&mut f, FactoryCommand::SetDraftHome { home: DraftHome::Local { folder: HOME.into() } });
    assert!(refused(&mut f, FactoryCommand::SetDraftFactory { name: " ".into(), description: String::new() }).contains("name"));
    let two = vec![codebase("a"), DraftCodebase { name: "app".into(), folder: "/code/other".into(), repo: None, owns: "b".into() }];
    assert!(refused(&mut f, FactoryCommand::SetDraftCodebases { codebases: two }).contains("called"));
    assert!(refused(&mut f, FactoryCommand::ReviewDraft).contains("Fix:"));
}

#[test]
fn two_codebases_need_an_owns_sentence_each_before_create() {
    let fakes = Fakes::new();
    let mut f = factories(&fakes);
    filled(&mut f);
    let other = DraftCodebase { name: "api".into(), folder: "/code/api".into(), repo: None, owns: String::new() };
    say(&mut f, FactoryCommand::SetDraftCodebases { codebases: vec![codebase("The React app"), other] });
    assert!(view(&f).problems.iter().any(|p| p.contains("api") && p.contains("owns")), "{:?}", view(&f).problems);
    assert!(f.dispatch(FactoryCommand::ReviewDraft).is_err());
}

#[test]
fn dpaperwork_cannot_be_chosen_without_its_token() {
    let fakes = Fakes::new();
    let mut f = factories(&fakes);
    say(&mut f, FactoryCommand::StartDraft { start: DraftStart::Scratch });
    let tasks = SourceChoice::Dpaperwork { address: "https://work.example".into(), project_id: "p1".into(), project_name: "Acme".into(), more: vec![] };
    assert!(refused(&mut f, FactoryCommand::ChooseDraftSource { source: tasks }).contains("Fix:"));
}

fn api(repo: Option<&str>, owns: &str) -> DraftCodebase {
    DraftCodebase { name: "api".into(), folder: "/code/api".into(), repo: repo.map(Into::into), owns: owns.into() }
}

/// What an owns-drafting agent answers: the sentence, in `owns.txt`.
fn owns_answer(sentence: &str) -> String {
    format!("=== factory setup ===\n=== file: owns.txt ===\n{sentence}\n=== end of setup ===\n")
}

fn script_owns(fakes: &Fakes, texts: &[&str]) {
    fakes.agent.scripted.lock().unwrap().extend(texts.iter().map(|t| ScriptedRun::setting_up("o1", t, 0.1)));
}

fn two(f: &mut Factories) {
    filled(f);
    say(f, FactoryCommand::SetDraftCodebases { codebases: vec![codebase(""), api(Some("acme/api"), "")] });
}

#[test]
fn several_codebases_can_be_added_and_removed_in_the_draft() {
    let fakes = Fakes::new();
    let mut f = factories(&fakes);
    two(&mut f);
    let v = view(&f);
    assert_eq!(v.draft.codebases.len(), 2);
    assert_eq!(v.draft.codebases[1].repo.as_deref(), Some("acme/api"));

    say(&mut f, FactoryCommand::SetDraftCodebases { codebases: vec![codebase("")] });
    assert_eq!(view(&f).draft.codebases.len(), 1);
    assert!(view(&f).problems.is_empty(), "one Codebase needs no sentence");
}

#[test]
fn a_repo_codebase_is_written_with_its_repo_and_a_bad_repo_name_is_refused() {
    let fakes = Fakes::new();
    let mut f = factories(&fakes);
    two(&mut f);
    say(&mut f, FactoryCommand::SetDraftCodebases { codebases: vec![codebase("The React app"), api(Some("acme/api"), "The HTTP API")] });
    say(&mut f, FactoryCommand::ReviewDraft);
    let toml = view(&f).files.into_iter().find(|x| x.path == ".factory/factory.toml").unwrap().text;
    assert!(toml.contains("repo = \"acme/api\""), "{toml}");
    say(&mut f, FactoryCommand::CreateFactory);
    assert!(fakes.repo.get(".factory/factory.toml").unwrap_or_default().contains("repo = \"acme/api\""));
    assert_eq!(f.factory_file().unwrap().unwrap().codebases[1].repo.as_deref(), Some("acme/api"));

    let mut g = factories(&Fakes::new());
    filled(&mut g);
    let why = refused(&mut g, FactoryCommand::SetDraftCodebases { codebases: vec![api(Some("not a repo"), "x")] });
    assert!(why.contains("owner/name") && why.contains("Fix:"), "{why}");
    let same = vec![api(Some("acme/api"), "x"), DraftCodebase { name: "api2".into(), folder: "/code/api2".into(), repo: Some("Acme/API".into()), owns: "y".into() }];
    assert!(refused(&mut g, FactoryCommand::SetDraftCodebases { codebases: same }).to_lowercase().contains("acme/api"));
}

#[test]
fn drafting_owns_reads_each_codebase_read_only_and_fills_only_empty_sentences() {
    let fakes = Fakes::new();
    let mut f = factories(&fakes);
    filled(&mut f);
    say(&mut f, FactoryCommand::SetDraftCodebases { codebases: vec![codebase("Mine, typed by hand"), api(None, "")] });
    script_owns(&fakes, &[&owns_answer("The HTTP API: routes and the database.")]);

    let events = say(&mut f, FactoryCommand::DraftOwns { names: vec![] });
    assert!(events.iter().any(|e| matches!(e, FactoryEvent::OwnsDrafted { drafted, failed } if drafted == &vec!["api".to_string()] && failed.is_empty())), "{events:?}");

    let v = view(&f);
    assert_eq!(v.draft.codebases[0].owns, "Mine, typed by hand", "what a person wrote is kept");
    assert_eq!(v.draft.codebases[1].owns, "The HTTP API: routes and the database.");
    assert!(v.problems.is_empty(), "{:?}", v.problems);

    let requests = fakes.agent.requests.lock().unwrap();
    assert_eq!(requests.len(), 1, "one run for the one Codebase without a sentence");
    assert_eq!(requests[0].cwd, "/code/api");
    assert!(requests[0].gate.read_only);
    assert!(fakes.repo.list_all().is_empty(), "drafting writes nothing");
}

#[test]
fn a_sentence_that_was_typed_while_drafting_is_not_replaced() {
    let fakes = Fakes::new();
    let mut f = factories(&fakes);
    filled(&mut f);
    say(&mut f, FactoryCommand::SetDraftCodebases { codebases: vec![codebase(""), api(None, "")] });
    script_owns(&fakes, &[&owns_answer("Drafted app."), &owns_answer("Drafted api.")]);

    // The job as the shell runs it: taken, run with no Factories held, then recorded.
    let job = f.prepare_owns(vec![]).unwrap().expect("a job");
    assert!(view(&f).draft.drafting_owns.contains(&"app".to_string()), "the draft says it is being drafted");
    assert!(f.prepare_owns(vec![]).is_err(), "not twice at once");
    say(&mut f, FactoryCommand::SetDraftCodebases { codebases: vec![codebase("Typed meanwhile"), api(None, "")] });
    let report = job.execute();
    say_events(f.finish_owns(report));

    let v = view(&f);
    assert_eq!(v.draft.codebases[0].owns, "Typed meanwhile");
    assert!(v.draft.drafting_owns.is_empty());
}

fn say_events(r: Result<Vec<FactoryEvent>, factory_board_engine::EngineError>) -> Vec<FactoryEvent> {
    r.unwrap_or_else(|e| panic!("{e}"))
}

#[test]
fn a_draft_that_fails_says_why_and_leaves_the_sentence_to_be_typed() {
    let fakes = Fakes::new();
    let mut f = factories(&fakes);
    two(&mut f);
    // No scripted answer: the agent finishes without a block.
    let events = say(&mut f, FactoryCommand::DraftOwns { names: vec!["api".into()] });
    let failed = events.iter().find_map(|e| match e { FactoryEvent::OwnsDrafted { failed, .. } => Some(failed.clone()), _ => None }).unwrap();
    assert_eq!(failed.len(), 1);
    assert_eq!(failed[0].0, "api");
    assert!(failed[0].1.contains("Fix:"), "{}", failed[0].1);
    let v = view(&f);
    assert!(v.draft.codebases[1].owns.is_empty());
    assert!(v.problems.iter().any(|p| p.contains("api")), "Create is still refused");
    assert!(v.draft.drafting_owns.is_empty());
}

#[test]
fn create_is_refused_while_a_multi_codebase_draft_lacks_a_sentence_and_allowed_once_drafted() {
    let fakes = Fakes::new();
    let mut f = factories(&fakes);
    two(&mut f);
    assert!(refused(&mut f, FactoryCommand::ReviewDraft).contains("owns"));
    script_owns(&fakes, &[&owns_answer("The React app."), &owns_answer("The HTTP API.")]);
    say(&mut f, FactoryCommand::DraftOwns { names: vec![] });
    say(&mut f, FactoryCommand::ReviewDraft);
    say(&mut f, FactoryCommand::CreateFactory);
    assert_eq!(f.list().last().unwrap().codebases.len(), 2);
}

#[test]
fn drafting_for_a_codebase_that_is_not_in_the_draft_is_refused() {
    let fakes = Fakes::new();
    let mut f = factories(&fakes);
    two(&mut f);
    assert!(refused(&mut f, FactoryCommand::DraftOwns { names: vec!["ghost".into()] }).contains("ghost"));
}

#[test]
fn a_draft_that_chose_a_template_that_no_longer_ships_opens_to_choose_again() {
    use factory_board_engine::ports::FactoryStore;
    let fakes = Fakes::new();
    let mut f = factories(&fakes);
    filled(&mut f);
    drop(f);
    let mut index = fakes.factory_store.load_index().unwrap().unwrap();
    index.draft.as_mut().unwrap().template = Some("seo-article".into());
    fakes.factory_store.save_index(&index).unwrap();

    let again = factories(&fakes);
    let v = view(&again);
    assert_eq!(v.draft.template, None);
    assert!(v.draft.step <= DraftStep::Blueprint);
    assert_eq!(v.draft.name, "Issue tracker factory");
}

/// An unfinished draft is saved with the list of Factories, so one that cannot be read would keep
/// the whole app from opening. Bundles are gone; a draft begun from one opens as one from scratch.
#[test]
fn a_saved_draft_begun_from_a_bundle_still_opens() {
    let start = serde_json::json!({ "type": "bundle", "text": "# factory-board blueprint bundle 1" });
    assert_eq!(serde_json::from_value::<factory_board_engine::DraftStart>(start).unwrap(), factory_board_engine::DraftStart::Scratch);
}
