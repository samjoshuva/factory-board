//! Sync status, the import filter and local cards, through `dispatch` against the fake GitHub.

use factory_board_engine::fakes::Fakes;
use factory_board_engine::{
    CardKind, Command, Engine, ImportFilter, ImportMode, IssueState, Mover, Phase, RepoLabel, SyncResult, LOCAL_ID_BASE,
};

const REPO: &str = "me/app";

fn connected() -> (Fakes, Engine) {
    let fakes = Fakes::new();
    let mut engine = Engine::new(fakes.ports(1_000)).unwrap();
    engine.dispatch(Command::ConnectRepo { repo: REPO.into() }).unwrap();
    (fakes, engine)
}

fn filter(mode: ImportMode, include_closed: bool) -> Command {
    Command::SetImportFilter { filter: ImportFilter { mode, include_closed } }
}

fn titles(e: &Engine) -> Vec<String> {
    let mut t: Vec<String> = e.state().cards.iter().map(|c| c.title.clone()).collect();
    t.sort();
    t
}

// ---- status ----

#[test]
fn a_new_board_has_never_synced() {
    let (_, engine) = connected();
    let s = engine.sync_status();
    assert_eq!((s.last_attempt_at, s.last_success_at, s.last_result), (None, None, None));
}

#[test]
fn a_pull_that_imports_records_when_it_ran_and_how_many() {
    let (fakes, mut engine) = connected();
    fakes.github.file_issue("A", "", &["inbox"]);
    fakes.github.file_issue("B", "", &["bug"]);

    engine.dispatch(Command::Sync).unwrap();

    let s = engine.sync_status();
    assert_eq!(s.last_attempt_at, Some(1_000));
    assert_eq!(s.last_success_at, Some(1_000));
    assert_eq!(s.last_result, Some(SyncResult::Imported(1)));
    assert_eq!((s.issues_seen, s.imported_total, s.pending_writes), (2, 1, 0));
}

#[test]
fn a_304_is_recorded_as_unchanged_so_the_user_can_tell_sync_is_alive() {
    let (fakes, mut engine) = connected();
    fakes.github.file_issue("A", "", &["inbox"]);
    engine.dispatch(Command::Sync).unwrap();
    engine.dispatch(Command::Sync).unwrap(); // re-read after the label removal
    let mut later = Engine::new(fakes.ports(2_000)).unwrap();

    later.dispatch(Command::Sync).unwrap();

    let s = later.sync_status();
    assert_eq!(s.last_result, Some(SyncResult::Unchanged));
    assert_eq!((s.last_attempt_at, s.last_success_at), (Some(2_000), Some(2_000)));
    assert_eq!((s.issues_seen, s.imported_total), (1, 1));
}

#[test]
fn a_failed_pull_records_a_plain_error_and_keeps_everything_else() {
    let (fakes, mut engine) = connected();
    fakes.github.file_issue("A", "", &["inbox"]);
    engine.dispatch(Command::Sync).unwrap();
    let cards = engine.state().cards.clone();
    let mut later = Engine::new(fakes.ports(2_000)).unwrap();
    fakes.github.fail_listing(true);

    assert!(later.dispatch(Command::Sync).is_err());

    let s = later.sync_status();
    assert_eq!(s.last_attempt_at, Some(2_000));
    assert_eq!(s.last_success_at, Some(1_000), "the last success stays");
    match s.last_result {
        Some(SyncResult::Error(msg)) => assert!(msg.contains("retry"), "no next step: {msg}"),
        other => panic!("expected an error, got {other:?}"),
    }
    assert_eq!(later.state().cards, cards);
    // Saved: a restart still shows why.
    let restarted = Engine::new(fakes.ports(3_000)).unwrap();
    assert!(matches!(restarted.sync_status().last_result, Some(SyncResult::Error(_))));
}

#[test]
fn a_pull_that_cannot_send_its_writes_reports_an_error_and_the_queue_size() {
    let (fakes, mut engine) = connected();
    fakes.github.file_issue("A", "", &["inbox"]);
    fakes.github.fail_writes(true);

    engine.dispatch(Command::Sync).unwrap();

    let s = engine.sync_status();
    assert_eq!(s.pending_writes, 1);
    assert!(matches!(s.last_result, Some(SyncResult::Error(_))));
    assert_eq!(s.last_success_at, None);
}

// ---- import filter ----

#[test]
fn the_default_filter_is_inbox_and_only_inbox() {
    let (fakes, mut engine) = connected();
    fakes.github.file_issue("Idea", "", &["inbox"]);
    fakes.github.file_issue("Plain", "", &[]);
    fakes.github.file_issue("Ready", "", &["ready-for-agent"]);
    assert_eq!(engine.state().github.import_filter, ImportFilter::default());

    engine.dispatch(Command::Sync).unwrap();

    assert_eq!(titles(&engine), vec!["Idea"]);
}

#[test]
fn labels_mode_imports_issues_with_any_chosen_label_and_leaves_github_alone() {
    let (fakes, mut engine) = connected();
    let a = fakes.github.file_issue("Ready one", "", &["ready-for-agent", "ui"]);
    fakes.github.file_issue("Other", "", &["bug"]);
    fakes.github.file_issue("Inbox one", "", &["inbox"]);
    engine.dispatch(filter(ImportMode::Labels(vec!["Ready-For-Agent".into()]), false)).unwrap();

    engine.dispatch(Command::Sync).unwrap();

    assert_eq!(titles(&engine), vec!["Ready one"]);
    assert_eq!(engine.state().cards[0].phase, Phase::inbox());
    assert_eq!(fakes.github.issue(a).labels, vec!["ready-for-agent".to_string(), "ui".to_string()]);
    assert!(fakes.github.writes().is_empty(), "nothing is written to GitHub: {:?}", fakes.github.writes());
    assert!(engine.state().github.outbox.is_empty());
}

#[test]
fn all_open_mode_imports_every_open_issue_and_does_not_remove_the_inbox_label() {
    let (fakes, mut engine) = connected();
    let a = fakes.github.file_issue("Idea", "", &["inbox"]);
    fakes.github.file_issue("Plain", "", &[]);
    let closed = fakes.github.file_issue("Old", "", &[]);
    fakes.github.edit(closed, |i| i.state = IssueState::Closed);
    engine.dispatch(filter(ImportMode::AllOpen, false)).unwrap();

    engine.dispatch(Command::Sync).unwrap();

    assert_eq!(titles(&engine), vec!["Idea", "Plain"]);
    assert_eq!(fakes.github.issue(a).labels, vec!["inbox".to_string()]);
    assert!(fakes.github.writes().is_empty());
}

#[test]
fn closed_issues_import_as_shipped_only_when_asked() {
    let (fakes, mut engine) = connected();
    fakes.github.file_issue("Open", "", &[]);
    let closed = fakes.github.file_issue("Done long ago", "", &[]);
    fakes.github.edit(closed, |i| i.state = IssueState::Closed);

    engine.dispatch(filter(ImportMode::AllOpen, true)).unwrap();
    engine.dispatch(Command::Sync).unwrap();

    let by = |t: &str| engine.state().cards.iter().find(|c| c.title == t).unwrap().phase.clone();
    assert_eq!(by("Open"), Phase::inbox());
    assert_eq!(by("Done long ago"), Phase::done());
    assert_eq!(engine.state().github.issues[&closed].state, IssueState::Closed);
}

#[test]
fn changing_the_filter_pulls_again_without_duplicating_or_removing_cards() {
    let (fakes, mut engine) = connected();
    fakes.github.file_issue("Idea", "", &["inbox"]);
    fakes.github.file_issue("Plain", "", &[]);
    engine.dispatch(Command::Sync).unwrap();
    engine.dispatch(Command::Sync).unwrap();
    assert_eq!(titles(&engine), vec!["Idea"]);
    let before = fakes.github.full_fetches();

    engine.dispatch(filter(ImportMode::AllOpen, false)).unwrap();
    engine.dispatch(Command::Sync).unwrap();

    assert!(fakes.github.full_fetches() > before, "the list is read from scratch");
    assert_eq!(titles(&engine), vec!["Idea", "Plain"]);

    // Narrowing again keeps every card.
    engine.dispatch(filter(ImportMode::Inbox, false)).unwrap();
    engine.dispatch(Command::Sync).unwrap();
    assert_eq!(titles(&engine), vec!["Idea", "Plain"]);
}

#[test]
fn a_labels_filter_needs_at_least_one_label() {
    let (_, mut engine) = connected();
    assert!(engine.dispatch(filter(ImportMode::Labels(vec!["  ".into()]), false)).is_err());
}

#[test]
fn the_labels_of_the_repo_come_with_their_open_issue_counts() {
    let (fakes, mut engine) = connected();
    fakes.github.file_issue("A", "", &["ready-for-agent", "ui"]);
    fakes.github.file_issue("B", "", &["ready-for-agent"]);
    let c = fakes.github.file_issue("C", "", &["ui"]);
    fakes.github.edit(c, |i| i.state = IssueState::Closed);
    engine.dispatch(Command::Sync).unwrap();

    assert_eq!(
        engine.repo_labels(),
        vec![
            RepoLabel { name: "ready-for-agent".into(), count: 2 },
            RepoLabel { name: "ui".into(), count: 1 },
        ]
    );
}

#[test]
fn the_import_preview_counts_what_a_filter_would_add() {
    let (fakes, mut engine) = connected();
    assert_eq!(engine.import_preview(&ImportFilter::default()), None, "nothing pulled yet");
    fakes.github.file_issue("A", "", &["inbox"]);
    fakes.github.file_issue("B", "", &[]);
    let c = fakes.github.file_issue("C", "", &[]);
    fakes.github.edit(c, |i| i.state = IssueState::Closed);
    engine.dispatch(Command::Sync).unwrap();

    let all = |closed| ImportFilter { mode: ImportMode::AllOpen, include_closed: closed };
    // A is already a card; only B (and C if closed ones count) would be new.
    assert_eq!(engine.import_preview(&all(false)), Some(1));
    assert_eq!(engine.import_preview(&all(true)), Some(2));
}

// ---- local cards ----

#[test]
fn an_idea_captured_before_connecting_gets_a_local_id_that_no_issue_can_have() {
    let fakes = Fakes::new();
    fakes.github.local_issue_numbers(true);
    let mut engine = Engine::new(fakes.ports(1)).unwrap();

    engine.dispatch(Command::CaptureIdea { title: "test".into() }).unwrap();

    let card = &engine.state().cards[0];
    assert!(card.id >= LOCAL_ID_BASE);
    assert!(engine.state().github.local_cards.contains(&card.id));
}

fn capture_local(fakes: &Fakes, engine: &mut Engine, title: &str) -> u64 {
    fakes.github.local_issue_numbers(true);
    engine.dispatch(Command::CaptureIdea { title: title.into() }).unwrap();
    engine.state().cards.iter().find(|c| c.title == title).unwrap().id
}

fn promote(engine: &mut Engine, card: u64) {
    let criteria = vec!["it says hello".to_string()];
    engine.dispatch(Command::PromoteToTicket { card, criteria }).unwrap();
}

#[test]
fn a_local_idea_is_promoted_and_keeps_its_criteria_on_the_board() {
    let fakes = Fakes::new();
    let mut engine = Engine::new(fakes.ports(1)).unwrap();
    let card = capture_local(&fakes, &mut engine, "fix the greeting");

    promote(&mut engine, card);

    let page = engine.card_page(card).unwrap();
    assert_eq!(page.card.kind, CardKind::Ticket);
    assert_eq!(page.criteria.len(), 1);
    assert_eq!(page.issue_url, None);
    assert!(engine.state().github.outbox.is_empty());
}

#[test]
fn nothing_about_a_local_ticket_is_ever_sent_to_github() {
    let fakes = Fakes::new();
    let mut engine = Engine::new(fakes.ports(1)).unwrap();
    let card = capture_local(&fakes, &mut engine, "fix the greeting");
    promote(&mut engine, card);
    engine.dispatch(Command::ConnectRepo { repo: REPO.into() }).unwrap();

    engine.dispatch(Command::AddLabel { card, label: "bug".into() }).unwrap();
    engine.dispatch(Command::SetBody { card, body: "## Acceptance criteria\n1. it waves".into() }).unwrap();
    engine.dispatch(Command::Sync).unwrap();

    assert!(engine.state().github.outbox.is_empty());
    assert!(matches!(engine.state().github.sync_status.last_result, Some(SyncResult::Unchanged | SyncResult::Imported(_))));
    assert_eq!(engine.card_page(card).unwrap().criteria.len(), 1);
}

#[test]
fn a_finished_local_blocker_no_longer_blocks() {
    let fakes = Fakes::new();
    let mut engine = Engine::new(fakes.ports(1)).unwrap();
    let blocker = capture_local(&fakes, &mut engine, "first");
    let card = capture_local(&fakes, &mut engine, "second");
    promote(&mut engine, blocker);
    promote(&mut engine, card);
    engine.dispatch(Command::AddBlockedBy { card, blocker }).unwrap();

    engine.dispatch(Command::MoveCard { card: blocker, to: Phase::done(), by: Mover::Founder }).unwrap();

    assert_eq!(engine.state().github.issues[&blocker].state, IssueState::Closed);
    assert!(engine.state().github.outbox.is_empty());
}

#[test]
fn a_local_card_is_never_overwritten_by_an_issue_with_the_same_number() {
    // The founder's case: local card #1 "test", and the repo has a real issue #1.
    let fakes = Fakes::new();
    fakes.github.local_issue_numbers(true);
    let mut engine = Engine::new(fakes.ports(1)).unwrap();
    engine.dispatch(Command::CaptureIdea { title: "test".into() }).unwrap();
    fakes.github.file_issue("Real issue one", "", &["inbox"]);
    engine.dispatch(Command::ConnectRepo { repo: REPO.into() }).unwrap();

    engine.dispatch(Command::Sync).unwrap();

    assert_eq!(titles(&engine), vec!["Real issue one", "test"]);
    let real = engine.state().cards.iter().find(|c| c.title == "Real issue one").unwrap();
    assert_eq!(real.id, 1);
    let local = engine.state().cards.iter().find(|c| c.title == "test").unwrap();
    assert!(local.id >= LOCAL_ID_BASE);
}

#[test]
fn a_board_saved_before_the_local_id_rule_is_moved_over_on_the_first_pull() {
    // An old board.json: Idea #1 "test" with timeline, no mirror, repo connected afterwards.
    let fakes = Fakes::new();
    {
        let mut s = fakes.store.saved.lock().unwrap();
        s.cards.push(factory_board_engine::Card {
            id: 1,
            title: "test".into(),
            phase: Phase::inbox(),
            status: Default::default(),
            kind: Default::default(),
            created_at: 0, origin: Default::default(), ..Default::default()
        });
        s.timelines.insert(
            1,
            vec![factory_board_engine::TimelineEntry {
                at: 0,
                kind: factory_board_engine::TimelineKind::Captured,
                text: "Captured as an idea".into(),
                delivered: false,
            }],
        );
        s.waiting_order.push(1);
    }
    fakes.github.file_issue("Real issue one", "", &["inbox"]);
    let mut engine = Engine::new(fakes.ports(1)).unwrap();
    engine.dispatch(Command::ConnectRepo { repo: REPO.into() }).unwrap();

    engine.dispatch(Command::Sync).unwrap();

    let local = engine.state().cards.iter().find(|c| c.title == "test").unwrap().id;
    assert_eq!(local, LOCAL_ID_BASE + 1);
    assert_eq!(engine.timeline(local).len(), 1);
    assert!(engine.timeline(1).iter().all(|e| e.text != "Captured as an idea"));
    assert_eq!(engine.state().waiting_order, vec![local]);
    assert_eq!(engine.state().cards.iter().find(|c| c.id == 1).unwrap().title, "Real issue one");
}

// ---- fetching without holding the engine ----

#[test]
fn a_pull_in_steps_imports_what_was_fetched() {
    let (fakes, mut engine) = connected();
    fakes.github.file_issue("A", "", &["inbox"]);

    let prepared = engine.prepare_sync().unwrap();
    let fetched = prepared.execute();
    engine.finish_sync(prepared, fetched).unwrap();

    assert_eq!(titles(&engine), vec!["A"]);
    assert_eq!(engine.sync_status().last_result, Some(SyncResult::Imported(1)));
}

#[test]
fn a_read_overtaken_by_a_board_change_is_read_again() {
    let (fakes, mut engine) = connected();
    fakes.github.file_issue("A", "", &["inbox"]);

    let prepared = engine.prepare_sync().unwrap();
    let fetched = prepared.execute();
    engine.dispatch(Command::CaptureIdea { title: "local".into() }).unwrap();
    fakes.github.file_issue("B", "", &["inbox"]);
    engine.finish_sync(prepared, fetched).unwrap();

    assert_eq!(titles(&engine), vec!["A", "B", "local"]);
}

#[test]
fn a_failed_read_in_steps_is_recorded() {
    let (fakes, mut engine) = connected();
    fakes.github.fail_listing(true);

    let prepared = engine.prepare_sync().unwrap();
    let fetched = prepared.execute();

    assert!(engine.finish_sync(prepared, fetched).is_err());
    assert!(matches!(engine.sync_status().last_result, Some(SyncResult::Error(_))));
}

#[test]
fn a_fresh_pull_reads_everything_even_when_github_says_nothing_changed() {
    let (fakes, mut engine) = connected();
    let a = fakes.github.file_issue("A", "", &["inbox"]);
    engine.dispatch(Command::Sync).unwrap();
    engine.dispatch(Command::Sync).unwrap();
    fakes.github.edit_quietly(a, |i| i.title = "A, renamed".into());
    engine.dispatch(Command::Sync).unwrap();
    assert_eq!(titles(&engine), vec!["A"], "the conditional pull cannot see it");

    let prepared = engine.prepare_fresh_sync().unwrap();
    let fetched = prepared.execute();
    engine.finish_sync(prepared, fetched).unwrap();

    assert_eq!(titles(&engine), vec!["A, renamed"]);
    assert_eq!(engine.sync_status().updated, 1);
}

#[test]
fn a_client_can_tell_a_read_was_overtaken() {
    let (_fakes, mut engine) = connected();
    let prepared = engine.prepare_sync().unwrap();
    assert!(!engine.overtaken(&prepared));
    engine.dispatch(Command::CaptureIdea { title: "local".into() }).unwrap();
    assert!(engine.overtaken(&prepared));
}
