//! GitHub sync scenarios through the engine interface, against the fake GitHub.

use factory_board_engine::fakes::Fakes;
use factory_board_engine::{
    BodyChoice, Command, Engine, EngineError, Event, IssueState, Phase,
};

const REPO: &str = "me/app";

fn connected() -> (Fakes, Engine) {
    let fakes = Fakes::new();
    let mut engine = Engine::new(fakes.ports(1)).unwrap();
    engine.dispatch(Command::ConnectRepo { repo: REPO.into() }).unwrap();
    (fakes, engine)
}

fn synced(events: &[Event]) -> (usize, usize, Option<String>) {
    match events.last() {
        Some(Event::Synced { imported, pending_writes, error }) => {
            (*imported, *pending_writes, error.clone())
        }
        other => panic!("expected Synced, got {other:?}"),
    }
}

fn card_titled<'a>(e: &'a Engine, title: &str) -> &'a factory_board_engine::Card {
    e.state().cards.iter().find(|c| c.title == title).expect("card not on board")
}

#[test]
fn connecting_uses_the_gh_login_and_remembers_the_repo() {
    let (fakes, engine) = connected();
    assert_eq!(fakes.github.connected_repo().as_deref(), Some(REPO));
    assert_eq!(engine.state().github.repo.as_deref(), Some(REPO));

    let restarted = Engine::new(fakes.ports(2)).unwrap();
    assert_eq!(restarted.state().github.repo.as_deref(), Some(REPO));
}

#[test]
fn connecting_without_a_gh_login_fails_plainly_and_changes_nothing() {
    let fakes = Fakes::new();
    fakes.github.sign_out();
    let mut engine = Engine::new(fakes.ports(1)).unwrap();

    let err = engine.dispatch(Command::ConnectRepo { repo: REPO.into() }).unwrap_err();

    assert!(err.to_string().contains("gh auth login"), "unhelpful message: {err}");
    assert_eq!(engine.state().github.repo, None);
}

#[test]
fn a_repo_must_be_owner_slash_name() {
    let mut engine = Engine::new(Fakes::new().ports(1)).unwrap();
    let err = engine.dispatch(Command::ConnectRepo { repo: "just-a-name".into() }).unwrap_err();
    assert!(matches!(err, EngineError::Invalid(_)));
}

#[test]
fn syncing_before_connecting_says_what_to_do() {
    let mut engine = Engine::new(Fakes::new().ports(1)).unwrap();
    let err = engine.dispatch(Command::Sync).unwrap_err();
    assert_eq!(err, EngineError::Invalid("connect a GitHub repo first".into()));
}

#[test]
fn an_idea_captured_on_the_board_is_an_issue_on_github() {
    let (fakes, mut engine) = connected();
    engine.dispatch(Command::CaptureIdea { title: "Dark mode".into() }).unwrap();

    let id = card_titled(&engine, "Dark mode").id;
    assert_eq!(fakes.github.issue(id).title, "Dark mode");

    // Syncing does not import it a second time.
    engine.dispatch(Command::Sync).unwrap();
    assert_eq!(engine.state().cards.len(), 1);
}

#[test]
fn an_issue_labelled_inbox_becomes_an_idea_and_the_label_is_removed() {
    let (fakes, mut engine) = connected();
    let n = fakes.github.file_issue("From my phone", "details", &["inbox", "ui"]);

    let events = engine.dispatch(Command::Sync).unwrap();

    let card = card_titled(&engine, "From my phone");
    assert_eq!((card.id, card.phase.clone()), (n, Phase::inbox()));
    assert!(events.contains(&Event::IdeaImported { card: card.clone() }));
    assert_eq!(synced(&events), (1, 0, None));
    assert_eq!(fakes.github.issue(n).labels, vec!["ui".to_string()]);
    assert_eq!(engine.state().github.issues[&n].labels, vec!["ui".to_string()]);
    assert_eq!(engine.state().github.issues[&n].body, "details");
}

#[test]
fn a_card_page_carries_its_issue_text_and_link() {
    let (fakes, mut engine) = connected();
    let n = fakes.github.file_issue("From my phone", "The header wraps on a narrow screen.", &["inbox"]);
    engine.dispatch(Command::Sync).unwrap();

    let page = engine.card_page(n).unwrap();

    assert_eq!(page.body, "The header wraps on a narrow screen.");
    assert_eq!(page.issue_url.as_deref(), Some(format!("https://github.com/{REPO}/issues/{n}").as_str()));
}

#[test]
fn a_card_without_an_issue_has_no_text_and_no_link() {
    let mut engine = Engine::new(Fakes::new().ports(1)).unwrap();
    engine.dispatch(Command::CaptureIdea { title: "Dark mode".into() }).unwrap();
    let id = engine.state().cards[0].id;

    let page = engine.card_page(id).unwrap();

    assert_eq!((page.body.as_str(), page.issue_url), ("", None));
}

#[test]
fn issues_without_the_inbox_label_are_not_imported() {
    let (fakes, mut engine) = connected();
    fakes.github.file_issue("Not an idea", "", &["bug"]);
    engine.dispatch(Command::Sync).unwrap();
    assert!(engine.state().cards.is_empty());
}

#[test]
fn an_unchanged_repo_costs_one_conditional_request_and_no_work() {
    let (fakes, mut engine) = connected();
    fakes.github.file_issue("One", "", &["inbox"]);
    engine.dispatch(Command::Sync).unwrap();
    // The label removal changed the repo, so the next pull re-reads once, then settles.
    engine.dispatch(Command::Sync).unwrap();
    let fetched = fakes.github.full_fetches();

    let events = engine.dispatch(Command::Sync).unwrap();

    assert_eq!(fakes.github.full_fetches(), fetched);
    assert_eq!(synced(&events), (0, 0, None));
}

#[test]
fn the_sync_cursor_survives_a_restart() {
    let (fakes, mut engine) = connected();
    engine.dispatch(Command::Sync).unwrap();
    let fetched = fakes.github.full_fetches();
    drop(engine);

    let mut restarted = Engine::new(fakes.ports(2)).unwrap();
    restarted.dispatch(Command::Sync).unwrap();

    assert_eq!(fakes.github.full_fetches(), fetched);
}

#[test]
fn a_failed_pull_changes_nothing() {
    let (fakes, mut engine) = connected();
    fakes.github.file_issue("One", "", &["inbox"]);
    fakes.github.fail_listing(true);

    assert!(engine.dispatch(Command::Sync).is_err());

    assert!(engine.state().cards.is_empty());
    fakes.github.fail_listing(false);
    engine.dispatch(Command::Sync).unwrap();
    assert_eq!(engine.state().cards.len(), 1);
}

#[test]
fn writes_are_sent_serially_and_a_failure_keeps_the_rest_queued() {
    let (fakes, mut engine) = connected();
    let a = fakes.github.file_issue("A", "", &["inbox"]);
    let b = fakes.github.file_issue("B", "", &["inbox"]);
    fakes.github.fail_writes(true);

    let events = engine.dispatch(Command::Sync).unwrap();

    // Both ideas were imported, but neither label could be removed yet.
    assert_eq!(engine.state().cards.len(), 2);
    let (imported, pending, error) = synced(&events);
    assert_eq!((imported, pending), (2, 2));
    assert!(error.is_some());
    assert!(fakes.github.writes().is_empty());

    fakes.github.fail_writes(false);
    let events = engine.dispatch(Command::Sync).unwrap();

    assert_eq!(synced(&events), (0, 0, None));
    assert_eq!(
        fakes.github.writes(),
        vec![format!("remove_label #{a} inbox"), format!("remove_label #{b} inbox")]
    );
    assert_eq!(engine.state().cards.len(), 2, "no duplicate import while the label lingered");
}

#[test]
fn board_edits_are_pushed_on_the_next_sync() {
    let (fakes, mut engine) = connected();
    engine.dispatch(Command::CaptureIdea { title: "Idea".into() }).unwrap();
    let id = engine.state().cards[0].id;

    engine.dispatch(Command::SetBody { card: id, body: "Why we want it".into() }).unwrap();
    engine.dispatch(Command::AddLabel { card: id, label: "ui".into() }).unwrap();
    assert_eq!(fakes.github.issue(id).body, "");
    engine.dispatch(Command::Sync).unwrap();

    let issue = fakes.github.issue(id);
    assert_eq!(issue.body, "Why we want it");
    assert_eq!(issue.labels, vec!["ui".to_string()]);
    assert_eq!(engine.state().github.issues[&id].synced_body, "Why we want it");
}

#[test]
fn github_wins_open_or_closed() {
    let (fakes, mut engine) = connected();
    let n = fakes.github.file_issue("Task", "", &["inbox"]);
    engine.dispatch(Command::Sync).unwrap();
    assert_eq!(engine.state().github.issues[&n].state, IssueState::Open);

    fakes.github.edit(n, |i| i.state = IssueState::Closed);
    engine.dispatch(Command::Sync).unwrap();
    assert_eq!(engine.state().github.issues[&n].state, IssueState::Closed);

    fakes.github.edit(n, |i| i.state = IssueState::Open);
    engine.dispatch(Command::Sync).unwrap();
    assert_eq!(engine.state().github.issues[&n].state, IssueState::Open);
}

#[test]
fn labels_are_unioned_when_both_sides_added_one() {
    let (fakes, mut engine) = connected();
    let n = fakes.github.file_issue("Task", "", &["inbox"]);
    engine.dispatch(Command::Sync).unwrap();

    engine.dispatch(Command::AddLabel { card: n, label: "from-board".into() }).unwrap();
    fakes.github.edit(n, |i| i.labels.push("from-github".into()));
    engine.dispatch(Command::Sync).unwrap();

    let mut on_github = fakes.github.issue(n).labels;
    on_github.sort();
    assert_eq!(on_github, vec!["from-board".to_string(), "from-github".to_string()]);
    let mut on_board = engine.state().github.issues[&n].labels.clone();
    on_board.sort();
    assert_eq!(on_board, on_github);
}

#[test]
fn a_body_changed_only_on_github_is_taken_without_a_flag() {
    let (fakes, mut engine) = connected();
    let n = fakes.github.file_issue("Task", "old", &["inbox"]);
    engine.dispatch(Command::Sync).unwrap();

    fakes.github.edit(n, |i| i.body = "new".into());
    engine.dispatch(Command::Sync).unwrap();

    let mirror = &engine.state().github.issues[&n];
    assert_eq!((mirror.body.as_str(), mirror.body_conflict.clone()), ("new", None));
}

#[test]
fn a_body_changed_on_both_sides_is_never_merged_and_is_flagged() {
    let (fakes, mut engine) = connected();
    let n = fakes.github.file_issue("Task", "original", &["inbox"]);
    engine.dispatch(Command::Sync).unwrap();

    engine.dispatch(Command::SetBody { card: n, body: "board version".into() }).unwrap();
    fakes.github.edit(n, |i| i.body = "github version".into());
    let events = engine.dispatch(Command::Sync).unwrap();

    assert!(events.contains(&Event::BodyConflictFlagged { card: n }));
    let mirror = &engine.state().github.issues[&n];
    assert_eq!(mirror.body, "board version");
    assert_eq!(mirror.body_conflict.as_deref(), Some("github version"));
    // GitHub's text is never overwritten automatically.
    assert_eq!(fakes.github.issue(n).body, "github version");

    // A later sync neither re-flags nor pushes.
    let events = engine.dispatch(Command::Sync).unwrap();
    assert!(!events.iter().any(|e| matches!(e, Event::BodyConflictFlagged { .. })));
    assert_eq!(fakes.github.issue(n).body, "github version");
}

#[test]
fn a_flagged_conflict_is_settled_by_choosing_a_side() {
    let build = || {
        let (fakes, mut engine) = connected();
        let n = fakes.github.file_issue("Task", "original", &["inbox"]);
        engine.dispatch(Command::Sync).unwrap();
        engine.dispatch(Command::SetBody { card: n, body: "board version".into() }).unwrap();
        fakes.github.edit(n, |i| i.body = "github version".into());
        engine.dispatch(Command::Sync).unwrap();
        (fakes, engine, n)
    };

    let (fakes, mut engine, n) = build();
    engine.dispatch(Command::ResolveBodyConflict { card: n, keep: BodyChoice::GitHub }).unwrap();
    let mirror = &engine.state().github.issues[&n];
    assert_eq!((mirror.body.as_str(), mirror.body_conflict.clone()), ("github version", None));
    engine.dispatch(Command::Sync).unwrap();
    assert_eq!(fakes.github.issue(n).body, "github version");

    let (fakes, mut engine, n) = build();
    engine.dispatch(Command::ResolveBodyConflict { card: n, keep: BodyChoice::Board }).unwrap();
    engine.dispatch(Command::Sync).unwrap();
    assert_eq!(fakes.github.issue(n).body, "board version");
    assert_eq!(engine.state().github.issues[&n].body_conflict, None);
}

#[test]
fn closing_an_issue_on_github_moves_its_card_to_done_and_reopening_brings_it_back() {
    use factory_board_engine::{fakes::Fakes, Command, Engine, IssueState, Phase};
    let fakes = Fakes::new();
    let mut engine = Engine::new(fakes.ports(1_000)).unwrap();
    engine.dispatch(Command::ConnectRepo { repo: "me/app".into() }).unwrap();
    let id = fakes.github.file_issue("A", "", &["inbox"]);
    engine.dispatch(Command::Sync).unwrap();
    let phase = |e: &Engine| e.state().cards.iter().find(|c| c.id == id).unwrap().phase.clone();
    assert_eq!(phase(&engine), Phase::inbox());

    fakes.github.set_issue_state(id, IssueState::Closed);
    engine.dispatch(Command::Sync).unwrap();
    assert_eq!(phase(&engine), Phase::done());

    fakes.github.set_issue_state(id, IssueState::Open);
    engine.dispatch(Command::Sync).unwrap();
    assert_eq!(phase(&engine), Phase::inbox());
}

#[test]
fn waiting_is_counted_from_the_last_change_not_from_when_the_card_was_made() {
    let (fakes, mut engine) = connected();
    engine.dispatch(Command::CaptureIdea { title: "Dark mode".into() }).unwrap();
    let id = engine.state().cards[0].id;

    // The clock is fixed per start, so "later" is the same board started later.
    let mut later = Engine::new(fakes.ports(500_000)).unwrap();
    later.dispatch(Command::PromoteToTicket { card: id, criteria: vec!["It is dark".into()] }).unwrap();
    assert_eq!(later.card_page(id).unwrap().since, 500_000);
    assert_eq!(later.kanban().since[&id], 500_000);

    // A change that is not to its phase or status does not reset the wait.
    let mut latest = Engine::new(fakes.ports(900_000)).unwrap();
    latest.dispatch(Command::AddComment { card: id, text: "Soon".into() }).unwrap();
    assert_eq!(latest.card_page(id).unwrap().since, 500_000);
}

#[test]
fn moving_a_card_to_done_closes_its_issue_and_moving_it_back_reopens_it() {
    use factory_board_engine::{Mover, Phase};
    let (fakes, mut engine) = connected();
    let id = fakes.github.file_issue("A", "", &["inbox"]);
    engine.dispatch(Command::Sync).unwrap();
    let move_to = |e: &mut Engine, to: Phase| e.dispatch(Command::MoveCard { card: id, to, by: Mover::Founder }).unwrap();
    let phase = |e: &Engine| e.state().cards.iter().find(|c| c.id == id).unwrap().phase.clone();

    move_to(&mut engine, Phase::done());
    engine.dispatch(Command::Sync).unwrap();
    assert_eq!(fakes.github.issue(id).state, IssueState::Closed);
    assert_eq!(phase(&engine), Phase::done());

    move_to(&mut engine, Phase::inbox());
    engine.dispatch(Command::Sync).unwrap();
    assert_eq!(fakes.github.issue(id).state, IssueState::Open);
    assert_eq!(phase(&engine), Phase::inbox());

    // Moved there and back before a pull: nothing is left saying the opposite.
    move_to(&mut engine, Phase::done());
    move_to(&mut engine, Phase::inbox());
    engine.dispatch(Command::Sync).unwrap();
    assert_eq!(fakes.github.issue(id).state, IssueState::Open);
    assert_eq!(phase(&engine), Phase::inbox());
    assert!(engine.state().github.outbox.is_empty());
}

#[test]
fn a_label_removed_on_github_leaves_the_card() {
    let (fakes, mut engine) = connected();
    let n = fakes.github.file_issue("Task", "", &["inbox", "bug"]);
    engine.dispatch(Command::Sync).unwrap();
    assert_eq!(engine.state().github.issues[&n].labels, vec!["bug".to_string()]);

    fakes.github.edit(n, |i| i.labels.retain(|l| l != "bug"));
    engine.dispatch(Command::Sync).unwrap();
    assert!(engine.state().github.issues[&n].labels.is_empty());
}

/// Boards from versions that could sign in with an OAuth App carry its client id.
#[test]
fn a_board_with_a_saved_oauth_client_id_still_opens() {
    let mut saved = serde_json::to_value(factory_board_engine::BoardState::default()).unwrap();
    saved["github"]["client_id"] = "Iv1.abc".into();
    saved["github"]["repo"] = "o/r".into();
    let state: factory_board_engine::BoardState = serde_json::from_value(saved).unwrap();
    assert_eq!(state.github.repo.as_deref(), Some("o/r"));
}
