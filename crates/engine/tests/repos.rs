//! The repo picker through `Engine::list_repos`, with the fake GitHub. No network.

use factory_board_engine::fakes::Fakes;
use factory_board_engine::ports::{RepoPermission, RepoSummary, NOT_SIGNED_IN};
use factory_board_engine::Engine;

fn repo(name: &str, description: Option<&str>, permission: RepoPermission) -> RepoSummary {
    RepoSummary {
        full_name: name.into(),
        description: description.map(String::from),
        private: false,
        default_branch: "main".into(),
        updated_at: "2026-12-01T10:00:00Z".into(),
        permission,
        archived: false,
    }
}

fn setup() -> (Fakes, Engine) {
    let fakes = Fakes::new();
    fakes.github.set_repos(vec![
        repo("octocat/factory-board", Some("The board"), RepoPermission::Admin),
        repo("acme/billing", Some("Invoices and payments"), RepoPermission::Push),
        repo("acme/handbook", None, RepoPermission::Pull),
    ]);
    let engine = Engine::new(fakes.ports(1)).unwrap();
    (fakes, engine)
}

#[test]
fn lists_the_founders_repos_in_github_order() {
    let (_f, engine) = setup();
    let names: Vec<_> = engine.list_repos(None).unwrap().into_iter().map(|r| r.repo.full_name).collect();
    assert_eq!(names, ["octocat/factory-board", "acme/billing", "acme/handbook"]);
}

#[test]
fn filters_by_name_or_description_ignoring_case() {
    let (_f, engine) = setup();
    let by_name = engine.list_repos(Some("BILL")).unwrap();
    assert_eq!(by_name.len(), 1);
    assert_eq!(by_name[0].repo.full_name, "acme/billing");
    let by_description = engine.list_repos(Some("the board")).unwrap();
    assert_eq!(by_description[0].repo.full_name, "octocat/factory-board");
    assert!(engine.list_repos(Some("nothing like this")).unwrap().is_empty());
    assert_eq!(engine.list_repos(Some("   ")).unwrap().len(), 3);
}

#[test]
fn a_repo_without_push_access_is_listed_but_not_connectable() {
    let (_f, engine) = setup();
    let repos = engine.list_repos(None).unwrap();
    assert!(repos[0].connectable && repos[0].reason.is_none());
    assert!(repos[1].connectable);
    let handbook = &repos[2];
    assert!(!handbook.connectable);
    let reason = handbook.reason.as_deref().unwrap();
    assert!(reason.contains("read access") && reason.contains("write access"), "{reason}");
}

#[test]
fn an_archived_repo_is_not_connectable() {
    let (f, engine) = setup();
    let mut old = repo("acme/old", None, RepoPermission::Admin);
    old.archived = true;
    f.github.set_repos(vec![old]);
    let repos = engine.list_repos(None).unwrap();
    assert!(!repos[0].connectable);
    assert!(repos[0].reason.as_deref().unwrap().contains("archived"));
}

#[test]
fn signed_out_is_a_plain_error() {
    let (f, engine) = setup();
    f.github.sign_out();
    let err = engine.list_repos(None).unwrap_err().to_string();
    assert!(err.contains(NOT_SIGNED_IN), "{err}");
}

#[test]
fn a_rate_limit_or_failure_message_is_passed_on_in_plain_words() {
    let (f, engine) = setup();
    f.github.fail_repo_listing(Some("GitHub is limiting requests right now. Try again in a few minutes."));
    let err = engine.list_repos(None).unwrap_err().to_string();
    assert!(err.contains("Try again in a few minutes"), "{err}");
    f.github.fail_repo_listing(None);
    assert_eq!(engine.list_repos(None).unwrap().len(), 3);
}

#[test]
fn the_picker_data_serialises_flat_for_the_ui() {
    let (_f, engine) = setup();
    let json = serde_json::to_value(&engine.list_repos(None).unwrap()[2]).unwrap();
    assert_eq!(json["full_name"], "acme/handbook");
    assert_eq!(json["permission"], "pull");
    assert_eq!(json["connectable"], false);
}
