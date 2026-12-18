//! The new-factory flow, GitHub home: an existing repo (Create opens a pull request, never
//! pushes the default branch) or a new repo named after the Factory (Create makes it and its
//! first commit). Nothing is created on GitHub before Create. Through `Factories::dispatch`
//! with the fakes.

use factory_board_engine::fakes::Fakes;
use factory_board_engine::ports::{RepoPermission, RepoSummary, NOT_SIGNED_IN};
use factory_board_engine::{DraftCodebase, DraftHome, DraftStart, Factories, FactoryCommand, FactoryEvent, SourceChoice};

const LOCAL: &str = "/home/issues";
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

fn repo(name: &str, permission: RepoPermission, archived: bool) -> RepoSummary {
    RepoSummary {
        full_name: name.into(),
        description: None,
        private: false,
        default_branch: "main".into(),
        updated_at: "2026-01-01T00:00:00Z".into(),
        permission,
        archived,
    }
}

fn fakes_with_repos() -> Fakes {
    let fakes = Fakes::new();
    fakes.github.set_repos(vec![
        repo("gh-user/factories", RepoPermission::Admin, false),
        repo("acme/old", RepoPermission::Admin, true),
        repo("acme/handbook", RepoPermission::Pull, false),
    ]);
    fakes
}

fn fill_after_home(f: &mut Factories) {
    say(f, FactoryCommand::SetDraftFactory { name: "Issue Tracker factory".into(), description: "Builds the tracker.".into() });
    say(f, FactoryCommand::SetDraftCodebases { codebases: vec![DraftCodebase { name: "app".into(), folder: CODE.into(), repo: None, owns: "The React app".into() }] });
    say(f, FactoryCommand::ChooseDraftTemplate { template: "software".into() });
    say(f, FactoryCommand::ChooseDraftSource { source: SourceChoice::None });
}

fn start(fakes: &Fakes, f: &mut Factories, home: DraftHome) {
    // A local copy of a repo is a Git folder; the folder for a new repo is not one yet.
    fakes.folders.set_folder(CODE, true);
    fakes.folders.set_folder(LOCAL, matches!(home, DraftHome::ExistingRepo { .. }));
    say(f, FactoryCommand::StartDraft { start: DraftStart::Scratch });
    say(f, FactoryCommand::SetDraftHome { home });
    fill_after_home(f);
}

fn existing() -> DraftHome {
    DraftHome::ExistingRepo { repo: "gh-user/factories".into(), folder: LOCAL.into() }
}

fn new_repo() -> DraftHome {
    DraftHome::NewRepo { folder: LOCAL.into(), private: true, name: String::new() }
}

#[test]
fn unusable_repos_are_marked_with_the_reason_and_cannot_be_the_home() {
    let fakes = fakes_with_repos();
    let mut f = factories(&fakes);
    say(&mut f, FactoryCommand::StartDraft { start: DraftStart::Scratch });

    let choices = f.home_repo_choices(None).unwrap();
    let archived = choices.iter().find(|c| c.repo.full_name == "acme/old").unwrap();
    assert!(!archived.connectable && archived.reason.as_deref().unwrap().contains("archived"));
    let read_only = choices.iter().find(|c| c.repo.full_name == "acme/handbook").unwrap();
    assert!(!read_only.connectable && read_only.reason.as_deref().unwrap().contains("read access"));

    let why = refused(&mut f, FactoryCommand::SetDraftHome { home: DraftHome::ExistingRepo { repo: "acme/old".into(), folder: LOCAL.into() } });
    assert!(why.contains("archived") && why.contains("Fix:"), "{why}");
    let why = refused(&mut f, FactoryCommand::SetDraftHome { home: DraftHome::ExistingRepo { repo: "acme/handbook".into(), folder: LOCAL.into() } });
    assert!(why.contains("read access"), "{why}");
    let why = refused(&mut f, FactoryCommand::SetDraftHome { home: DraftHome::ExistingRepo { repo: "nobody/none".into(), folder: LOCAL.into() } });
    assert!(why.contains("Fix:"), "{why}");
}

#[test]
fn signed_out_says_so_in_the_existing_words() {
    let fakes = fakes_with_repos();
    fakes.github.sign_out();
    let mut f = factories(&fakes);
    say(&mut f, FactoryCommand::StartDraft { start: DraftStart::Scratch });
    assert!(f.home_repo_choices(None).unwrap_err().to_string().contains(NOT_SIGNED_IN));
    assert!(refused(&mut f, FactoryCommand::SetDraftHome { home: new_repo() }).contains(NOT_SIGNED_IN));
    assert!(refused(&mut f, FactoryCommand::SetDraftHome { home: existing() }).contains(NOT_SIGNED_IN));
}

#[test]
fn nothing_is_created_on_github_or_disk_before_create() {
    let fakes = fakes_with_repos();
    let mut f = factories(&fakes);
    start(&fakes, &mut f, new_repo());
    say(&mut f, FactoryCommand::ReviewDraft);
    assert!(fakes.github.created_repos().is_empty());
    assert!(fakes.github.pushes().is_empty() && fakes.github.pull_requests().is_empty() && fakes.github.first_commits().is_empty());
    assert!(fakes.repo.list_all().is_empty());

    let gfakes = fakes_with_repos();
    let mut g = factories(&gfakes);
    start(&gfakes, &mut g, existing());
    say(&mut g, FactoryCommand::ReviewDraft);
    // Review also touched nothing.
    assert!(g.draft_view().unwrap().unwrap().reviewed);
}

#[test]
fn a_new_repo_is_named_after_the_factory_and_review_says_what_create_will_do() {
    let fakes = fakes_with_repos();
    let mut f = factories(&fakes);
    start(&fakes, &mut f, new_repo());
    let v = f.draft_view().unwrap().unwrap();
    assert_eq!(v.new_repo_name.as_deref(), Some("issue-tracker-factory"));
    assert!(v.home_effect.as_deref().unwrap().contains("issue-tracker-factory"), "{:?}", v.home_effect);
}

#[test]
fn create_on_a_new_repo_makes_it_and_its_first_commit() {
    let fakes = fakes_with_repos();
    let mut f = factories(&fakes);
    start(&fakes, &mut f, new_repo());
    say(&mut f, FactoryCommand::ReviewDraft);
    let events = say(&mut f, FactoryCommand::CreateFactory);

    assert!(matches!(&events[0], FactoryEvent::FactoryCreated { .. }), "{events:?}");
    assert!(events.iter().any(|e| matches!(e, FactoryEvent::HomePublished { repo, pull_request: None } if repo == "gh-user/issue-tracker-factory")), "{events:?}");
    let created = fakes.github.created_repos();
    assert_eq!(created, vec![("issue-tracker-factory".to_string(), true)]);
    let commits = fakes.github.first_commits();
    assert_eq!(commits.len(), 1);
    assert_eq!(commits[0].0, "gh-user/issue-tracker-factory");
    assert_eq!(commits[0].1, LOCAL);
    assert!(commits[0].2.contains(&".factory/factory.toml".to_string()), "{:?}", commits[0].2);
    assert!(commits[0].2.iter().all(|p| p.starts_with(".factory/")), "only the home's files: {:?}", commits[0].2);
    assert!(fakes.github.pull_requests().is_empty());
    assert!(fakes.repo.get(".factory/factory.toml").is_some());

    let made = &f.list()[0];
    assert_eq!(made.home.as_deref(), Some(LOCAL));
    let h = made.home_repo.as_ref().unwrap();
    assert_eq!((h.repo.as_str(), h.pull_request.is_none(), h.problem.is_none()), ("gh-user/issue-tracker-factory", true, true));
}

#[test]
fn a_new_repo_name_that_is_taken_stops_before_anything_is_written() {
    let fakes = fakes_with_repos();
    fakes.github.set_repos(vec![repo("gh-user/issue-tracker-factory", RepoPermission::Admin, false)]);
    let mut f = factories(&fakes);
    start(&fakes, &mut f, new_repo());
    let why = refused(&mut f, FactoryCommand::ReviewDraft);
    assert!(why.contains("issue-tracker-factory") && why.contains("Fix:"), "{why}");
    assert!(fakes.repo.list_all().is_empty());
}

#[test]
fn a_failed_repo_creation_writes_nothing_and_keeps_the_draft() {
    let fakes = fakes_with_repos();
    let mut f = factories(&fakes);
    start(&fakes, &mut f, new_repo());
    say(&mut f, FactoryCommand::ReviewDraft);
    fakes.github.fail_writes(true);
    let why = refused(&mut f, FactoryCommand::CreateFactory);
    assert!(why.contains("Nothing was written"), "{why}");
    assert!(fakes.repo.list_all().is_empty());
    assert!(f.draft_view().unwrap().is_some());
}

#[test]
fn create_on_an_existing_repo_opens_a_pull_request_and_never_pushes_the_default_branch() {
    let fakes = fakes_with_repos();
    let mut f = factories(&fakes);
    start(&fakes, &mut f, existing());
    say(&mut f, FactoryCommand::ReviewDraft);
    assert!(fakes.github.pushes().is_empty() && fakes.github.pull_requests().is_empty());
    let events = say(&mut f, FactoryCommand::CreateFactory);

    let prs = fakes.github.pull_requests();
    assert_eq!(prs.len(), 1);
    assert_eq!(prs[0].base, "main");
    assert_ne!(prs[0].head, "main");
    assert!(events.iter().any(|e| matches!(e, FactoryEvent::HomePublished { pull_request: Some(url), .. } if *url == prs[0].url)), "{events:?}");
    let pushes = fakes.github.pushes();
    assert_eq!(pushes, vec![(LOCAL.to_string(), prs[0].head.clone())]);
    assert!(pushes.iter().all(|(_, b)| b != "main"));
    assert!(fakes.github.created_repos().is_empty() && fakes.github.first_commits().is_empty());
    assert!(prs[0].body.contains(".factory/factory.toml"), "{}", prs[0].body);
}

#[test]
fn the_factory_works_from_the_local_files_while_the_pull_request_is_open() {
    let fakes = fakes_with_repos();
    let mut f = factories(&fakes);
    start(&fakes, &mut f, existing());
    say(&mut f, FactoryCommand::ReviewDraft);
    say(&mut f, FactoryCommand::CreateFactory);

    // Not merged, and the Factory is open and reads its file from the local copy.
    assert!(!fakes.github.pull_requests()[0].merged);
    assert!(f.factory_file().unwrap().is_some());
    assert_eq!(f.engine().state().project.as_ref().unwrap().folder, CODE);
    let h = f.list()[0].home_repo.clone().unwrap();
    assert_eq!(h.repo, "gh-user/factories");
    assert_eq!(h.pull_request.as_deref(), Some(fakes.github.pull_requests()[0].url.as_str()));
}

#[test]
fn a_failed_push_still_leaves_a_working_factory_and_says_why() {
    let fakes = fakes_with_repos();
    let mut f = factories(&fakes);
    start(&fakes, &mut f, existing());
    say(&mut f, FactoryCommand::ReviewDraft);
    fakes.github.fail_push(true);
    let events = say(&mut f, FactoryCommand::CreateFactory);
    assert!(events.iter().any(|e| matches!(e, FactoryEvent::HomePublishFailed { reason } if reason.contains("push"))), "{events:?}");
    assert!(fakes.repo.get(".factory/factory.toml").is_some());
    assert!(f.factory_file().unwrap().is_some());
    assert!(f.list()[0].home_repo.as_ref().unwrap().problem.as_deref().unwrap().contains("push"));
    assert!(fakes.github.pull_requests().is_empty());
}

#[test]
fn the_draft_keeps_its_github_home_across_a_reload() {
    let fakes = fakes_with_repos();
    let mut f = factories(&fakes);
    start(&fakes, &mut f, existing());
    drop(f);
    let again = factories(&fakes);
    assert_eq!(again.draft_view().unwrap().unwrap().draft.home, Some(existing()));
}

#[test]
fn a_repo_that_became_archived_since_it_was_chosen_stops_review() {
    let fakes = fakes_with_repos();
    let mut f = factories(&fakes);
    start(&fakes, &mut f, existing());
    fakes.github.set_repos(vec![repo("gh-user/factories", RepoPermission::Admin, true)]);
    let why = refused(&mut f, FactoryCommand::ReviewDraft);
    assert!(why.contains("archived"), "{why}");
}

fn named_repo(name: &str) -> DraftHome {
    DraftHome::NewRepo { folder: LOCAL.into(), private: false, name: name.into() }
}

#[test]
fn a_typed_repo_name_is_used_not_the_factorys() {
    let fakes = fakes_with_repos();
    fakes.github.set_repos(vec![repo("gh-user/issue-tracker-factory", RepoPermission::Admin, false)]);
    let mut f = factories(&fakes);
    start(&fakes, &mut f, named_repo("Factory Demo"));
    assert_eq!(f.draft_view().unwrap().unwrap().new_repo_name.as_deref(), Some("factory-demo"));
    say(&mut f, FactoryCommand::ReviewDraft);
    say(&mut f, FactoryCommand::CreateFactory);
    assert_eq!(fakes.github.created_repos(), vec![("factory-demo".to_string(), false)]);
}

#[test]
fn a_typed_repo_name_that_is_taken_is_refused_when_it_is_chosen() {
    let fakes = fakes_with_repos();
    fakes.github.set_repos(vec![repo("gh-user/factory-board", RepoPermission::Admin, false)]);
    let mut f = factories(&fakes);
    say(&mut f, FactoryCommand::StartDraft { start: DraftStart::Scratch });
    let why = refused(&mut f, FactoryCommand::SetDraftHome { home: named_repo("factory-board") });
    assert!(why.contains("factory-board") && why.contains("another name") && why.contains("Fix:"), "{why}");
    // A free name is taken.
    say(&mut f, FactoryCommand::SetDraftHome { home: named_repo("factory-demo") });
}
