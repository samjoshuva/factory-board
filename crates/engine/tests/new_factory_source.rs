//! The new-factory flow, Source step: GitHub issues read from every Codebase's repo and an
//! optional issues-only repo, dpaperwork, or none. Through `Factories::dispatch` and its read
//! accessors, with the fakes.

use std::collections::BTreeMap;

use factory_board_engine::fakes::Fakes;
use factory_board_engine::ports::SecretStore;
use factory_board_engine::{
    Command, DraftCodebase, DraftHome, DraftStart, Factories, FactoryCommand, Secret, SourceChoice,
};

const HOME: &str = "/home/issues";

fn factories(fakes: &Fakes) -> Factories {
    Factories::new(fakes.ports(5_000), fakes.factory_store.clone()).unwrap()
}

fn say(f: &mut Factories, c: FactoryCommand) {
    f.dispatch(c).unwrap_or_else(|e| panic!("{e}"));
}

fn refused(f: &mut Factories, c: FactoryCommand) -> String {
    f.dispatch(c).expect_err("should be refused").to_string()
}

fn cb(name: &str, folder: &str, owns: &str) -> DraftCodebase {
    DraftCodebase { name: name.into(), folder: folder.into(), repo: None, owns: owns.into() }
}

/// Two Codebases entered, a Template chosen, the Source not chosen by the person yet.
fn two_codebases(f: &mut Factories) {
    say(f, FactoryCommand::StartDraft { start: DraftStart::Scratch });
    say(f, FactoryCommand::SetDraftHome { home: DraftHome::Local { folder: HOME.into() } });
    say(f, FactoryCommand::SetDraftFactory { name: "Tracker".into(), description: String::new() });
    say(f, FactoryCommand::SetDraftCodebases { codebases: vec![cb("api", "/code/api", "The API"), cb("ui", "/code/ui", "The React app")] });
    say(f, FactoryCommand::ChooseDraftTemplate { template: "software".into() });
}

fn repos(api: &str, ui: &str, issues: Option<&str>) -> FactoryCommand {
    FactoryCommand::SetDraftGithubRepos {
        codebase_repos: BTreeMap::from([("api".to_string(), api.to_string()), ("ui".to_string(), ui.to_string())]),
        issues_repo: issues.map(String::from),
    }
}

fn create(f: &mut Factories) {
    say(f, FactoryCommand::ReviewDraft);
    say(f, FactoryCommand::CreateFactory);
}

fn sync(f: &mut Factories) {
    f.dispatch(FactoryCommand::Board(Command::Sync)).unwrap_or_else(|e| panic!("{e}"));
}

fn titles(f: &Factories) -> Vec<String> {
    let mut t: Vec<String> = f.engine().state().cards.iter().map(|c| c.title.clone()).collect();
    t.sort();
    t
}

#[test]
fn github_issues_are_read_from_every_codebase_repo_and_the_issues_only_repo() {
    let fakes = Fakes::new();
    fakes.github.repo("me/api").file_issue("API: add paging", "", &["inbox"]);
    fakes.github.repo("me/ui").file_issue("UI: dark mode", "", &["inbox"]);
    fakes.github.repo("me/tracker").file_issue("Central: plan Q3", "", &["inbox"]);
    let mut f = factories(&fakes);
    two_codebases(&mut f);
    say(&mut f, repos("me/api", "me/ui", Some("me/tracker")));
    say(&mut f, FactoryCommand::ChooseDraftSource { source: SourceChoice::Github });
    create(&mut f);

    sync(&mut f);
    assert_eq!(titles(&f), ["API: add paging", "Central: plan Q3", "UI: dark mode"]);
    // Each card says which repo its issue is in.
    let ui = f.engine().state().cards.iter().find(|c| c.title.starts_with("UI")).unwrap();
    assert_eq!(ui.origin.url.as_deref(), Some("https://github.com/me/ui/issues/1"));
    assert!(ui.origin.label.contains("ui#1"), "{}", ui.origin.label);
}

#[test]
fn issues_with_the_same_number_in_two_repos_are_two_cards() {
    let fakes = Fakes::new();
    fakes.github.repo("me/api").file_issue("First in api", "", &["inbox"]);
    fakes.github.repo("me/ui").file_issue("First in ui", "", &["inbox"]);
    let mut f = factories(&fakes);
    two_codebases(&mut f);
    say(&mut f, repos("me/api", "me/ui", None));
    say(&mut f, FactoryCommand::ChooseDraftSource { source: SourceChoice::Github });
    create(&mut f);
    sync(&mut f);
    assert_eq!(titles(&f), ["First in api", "First in ui"]);
}

#[test]
fn a_write_goes_to_the_repo_the_issue_is_in_and_a_later_pull_reads_the_change() {
    let fakes = Fakes::new();
    fakes.github.repo("me/api").file_issue("API work", "", &["inbox"]);
    fakes.github.repo("me/ui").file_issue("UI work", "", &["inbox"]);
    let mut f = factories(&fakes);
    two_codebases(&mut f);
    say(&mut f, repos("me/api", "me/ui", None));
    say(&mut f, FactoryCommand::ChooseDraftSource { source: SourceChoice::Github });
    create(&mut f);
    sync(&mut f);
    // Taking an inbox issue removes the label at its own repo only.
    assert_eq!(fakes.github.repo("me/api").writes(), ["remove_label #1 inbox"]);
    assert_eq!(fakes.github.repo("me/ui").writes(), ["remove_label #1 inbox"]);
    assert!(fakes.github.writes().is_empty());

    fakes.github.repo("me/ui").file_issue("Later UI work", "", &["inbox"]);
    sync(&mut f);
    assert_eq!(titles(&f).len(), 3, "{:?}", titles(&f));
}

#[test]
fn review_shows_each_codebases_repo_and_the_issues_repo_in_the_factory_file() {
    let fakes = Fakes::new();
    let mut f = factories(&fakes);
    two_codebases(&mut f);
    say(&mut f, repos("me/api", "me/ui", Some("me/tracker")));
    say(&mut f, FactoryCommand::ChooseDraftSource { source: SourceChoice::Github });
    say(&mut f, FactoryCommand::ReviewDraft);
    let v = f.draft_view().unwrap().unwrap();
    let file = v.files.iter().find(|x| x.path == ".factory/factory.toml").unwrap();
    for needle in ["repo = \"me/api\"", "repo = \"me/ui\"", "issues_repo = \"me/tracker\"", "kind = \"github\""] {
        assert!(file.text.contains(needle), "{needle} in\n{}", file.text);
    }
    assert!(fakes.github.writes().is_empty());
}

#[test]
fn github_issues_with_no_repo_anywhere_cannot_be_created() {
    let fakes = Fakes::new();
    let mut f = factories(&fakes);
    two_codebases(&mut f);
    say(&mut f, FactoryCommand::ChooseDraftSource { source: SourceChoice::Github });
    let why = refused(&mut f, FactoryCommand::ReviewDraft);
    assert!(why.contains("repo") && why.contains("Fix:"), "{why}");
}

#[test]
fn a_repo_is_written_owner_slash_name() {
    let fakes = Fakes::new();
    let mut f = factories(&fakes);
    two_codebases(&mut f);
    let why = refused(&mut f, repos("api", "me/ui", None));
    assert!(why.contains("owner/name"), "{why}");
    let why = refused(&mut f, repos("me/api", "me/ui", Some("tracker")));
    assert!(why.contains("owner/name"), "{why}");
}

#[test]
fn a_repo_for_a_codebase_that_is_not_in_the_draft_is_refused() {
    let fakes = Fakes::new();
    let mut f = factories(&fakes);
    two_codebases(&mut f);
    let why = refused(
        &mut f,
        FactoryCommand::SetDraftGithubRepos {
            codebase_repos: BTreeMap::from([("docs".to_string(), "me/docs".to_string())]),
            issues_repo: None,
        },
    );
    assert!(why.contains("docs") && why.contains("Fix:"), "{why}");
}

#[test]
fn dpaperwork_connects_at_create_and_nothing_is_kept_before_it() {
    let fakes = Fakes::new();
    fakes.tasks.file("Write the docs", "", &["factory"]);
    let mut f = factories(&fakes);
    two_codebases(&mut f);
    say(
        &mut f,
        FactoryCommand::ConnectDraftDpaperwork {
            address: "https://work.example".into(),
            token: Secret("tok".into()),
            project_id: "p1".into(),
            project_name: "Acme".into(),
        },
    );
    say(&mut f, FactoryCommand::ReviewDraft);
    assert!(fakes.secrets.get("source:https://work.example").unwrap().is_none(), "the token waits for Create");
    assert!(f.draft_view().unwrap().unwrap().draft.source.is_some());
    // The draft as saved holds no token.
    let saved = serde_json::to_string(&f.draft_view().unwrap().unwrap().draft).unwrap();
    assert!(!saved.contains("tok\""), "{saved}");

    say(&mut f, FactoryCommand::CreateFactory);
    assert_eq!(fakes.secrets.get("source:https://work.example").unwrap().as_deref(), Some("tok"));
    assert!(matches!(f.engine().state().github.source, SourceChoice::Dpaperwork { .. }));
    sync(&mut f);
    assert_eq!(titles(&f), ["Write the docs"]);
}

#[test]
fn dpaperwork_with_a_token_it_does_not_accept_is_refused_in_plain_words() {
    let fakes = Fakes::new();
    let mut f = factories(&fakes);
    two_codebases(&mut f);
    let before = f.draft_view().unwrap().unwrap().draft.source;
    let why = refused(
        &mut f,
        FactoryCommand::ConnectDraftDpaperwork {
            address: "https://work.example".into(),
            token: Secret("wrong".into()),
            project_id: "p1".into(),
            project_name: "Acme".into(),
        },
    );
    assert!(why.contains("token"), "{why}");
    assert_eq!(f.draft_view().unwrap().unwrap().draft.source, before, "a refused sign-in changes nothing");
}

#[test]
fn dpaperwork_over_plain_http_is_refused() {
    let fakes = Fakes::new();
    let mut f = factories(&fakes);
    two_codebases(&mut f);
    let why = refused(
        &mut f,
        FactoryCommand::ConnectDraftDpaperwork {
            address: "http://work.example".into(),
            token: Secret("tok".into()),
            project_id: "p1".into(),
            project_name: "Acme".into(),
        },
    );
    assert!(why.contains("https"), "{why}");
}

#[test]
fn a_dpaperwork_draft_reloaded_asks_for_the_token_again_before_create() {
    let fakes = Fakes::new();
    let mut f = factories(&fakes);
    two_codebases(&mut f);
    say(
        &mut f,
        FactoryCommand::ConnectDraftDpaperwork {
            address: "https://work.example".into(),
            token: Secret("tok".into()),
            project_id: "p1".into(),
            project_name: "Acme".into(),
        },
    );
    drop(f);
    let mut again = factories(&fakes);
    let why = refused(&mut again, FactoryCommand::ReviewDraft);
    assert!(why.contains("token") && why.contains("Fix:"), "{why}");
}

#[test]
fn no_source_still_works() {
    let fakes = Fakes::new();
    let mut f = factories(&fakes);
    two_codebases(&mut f);
    say(&mut f, FactoryCommand::ChooseDraftSource { source: SourceChoice::None });
    create(&mut f);
    assert_eq!(f.engine().state().github.source, SourceChoice::None);
}

#[test]
fn a_token_already_in_the_keychain_lets_a_reloaded_draft_create() {
    let fakes = Fakes::new();
    let mut f = factories(&fakes);
    two_codebases(&mut f);
    say(
        &mut f,
        FactoryCommand::ConnectDraftDpaperwork {
            address: "https://work.example".into(),
            token: Secret("tok".into()),
            project_id: "p1".into(),
            project_name: "Acme".into(),
        },
    );
    drop(f);
    // The token is now on this computer from an earlier connection, so the reloaded draft may go on.
    fakes.secrets.set("source:https://work.example", "tok").unwrap();
    let mut again = factories(&fakes);
    say(&mut again, FactoryCommand::ReviewDraft);
    say(&mut again, FactoryCommand::CreateFactory);
    assert!(matches!(again.engine().state().github.source, SourceChoice::Dpaperwork { .. }));
}
