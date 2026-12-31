//! A Project whose work comes from dpaperwork Tasks: connecting, what comes in, the status and
//! result that go back, and capture.

use factory_board_engine::fakes::{Fakes, ScriptedRun};
use factory_board_engine::ports::{SecretStore, SourceWrite};
use factory_board_engine::{
    ChildDraft,
    CardKind, Command, Engine, Event, ImportFilter, ImportMode, Lapse, LapseChoice, Mover, Phase, Secret,
    Plan, PlanState, SourceChoice, Status, WorkStatus, Write,
};

const BODY: &str = "Do it.\n\n## Acceptance criteria\n\n1. It works\n";
const ADDRESS: &str = "https://work.example/api/workspaces/w1/mcp";
const TOKEN: &str = "dpw_a-token-that-must-not-leak";

fn connect(engine: &mut Engine, address: &str, token: &str) -> Result<Vec<Event>, factory_board_engine::EngineError> {
    engine.dispatch(Command::ConnectTasks {
        address: address.into(),
        token: Secret(token.into()),
        project_id: "p1".into(),
        project_name: "Acme".into(),
        more: vec![],
    })
}

fn connected() -> (Fakes, Engine) {
    let fakes = Fakes::new();
    let mut engine = Engine::new(fakes.ports(100)).unwrap();
    connect(&mut engine, ADDRESS, TOKEN).unwrap();
    (fakes, engine)
}

fn sync(engine: &mut Engine) {
    engine.dispatch(Command::Sync).unwrap();
}

fn card(engine: &Engine, key: &str) -> factory_board_engine::Card {
    engine.state().cards.iter().find(|c| c.origin.key == key).expect("a card for the Task").clone()
}

#[test]
fn the_token_is_in_the_keychain_and_nowhere_else() {
    let (fakes, mut engine) = connected();
    fakes.tasks.file("Export", BODY, &["factory"]);
    sync(&mut engine);

    assert_eq!(fakes.secrets.peek(&format!("source:{ADDRESS}")).as_deref(), Some(TOKEN));
    let saved = serde_json::to_string(&*fakes.store.saved.lock().unwrap()).unwrap();
    assert!(!saved.contains(TOKEN), "not in the saved board");
    assert!(!format!("{:?}", Secret(TOKEN.into())).contains(TOKEN), "not in a log");
    assert!(fakes.tasks.opened_with().iter().all(|(a, _, _)| a == ADDRESS), "only to its own address");
}

#[test]
fn only_https_or_this_computer_is_sent_the_token() {
    let fakes = Fakes::new();
    let mut engine = Engine::new(fakes.ports(100)).unwrap();
    for bad in ["http://work.example/mcp", "work.example", "https://me@work.example/mcp", "ftp://work.example"] {
        assert!(connect(&mut engine, bad, TOKEN).is_err(), "{bad}");
    }
    assert!(fakes.tasks.opened_with().is_empty(), "nothing was sent anywhere");

    connect(&mut engine, "http://localhost:3000/api/workspaces/w1/mcp", TOKEN).unwrap();
}

#[test]
fn a_token_that_does_not_work_is_said_plainly_and_not_kept() {
    let fakes = Fakes::new();
    let mut engine = Engine::new(fakes.ports(100)).unwrap();

    let refused = connect(&mut engine, ADDRESS, "wrong").unwrap_err().to_string();

    assert!(refused.contains("did not accept the token"), "{refused}");
    assert_eq!(fakes.secrets.peek(&format!("source:{ADDRESS}")), None);
    assert_eq!(engine.state().github.source, SourceChoice::Github);
}

#[test]
fn disconnecting_removes_the_token_and_keeps_the_cards() {
    let (fakes, mut engine) = connected();
    fakes.tasks.file("Export", BODY, &["factory"]);
    sync(&mut engine);

    engine.dispatch(Command::SetSource { source: SourceChoice::Github }).unwrap();

    assert_eq!(fakes.secrets.get(&format!("source:{ADDRESS}")).unwrap(), None);
    assert_eq!(engine.state().cards.len(), 1);
}

#[test]
fn tasks_are_taken_by_label_by_default_and_automations_are_left_alone() {
    let (fakes, mut engine) = connected();
    let marked = fakes.tasks.file("Export", BODY, &["factory"]);
    fakes.tasks.file("Unmarked", BODY, &[]);
    let automated = fakes.tasks.file("Robot's", BODY, &["factory"]);
    fakes.tasks.edit(&automated, |i| i.automated = true);

    sync(&mut engine);
    sync(&mut engine);

    assert_eq!(engine.state().cards.len(), 1);
    assert_eq!(card(&engine, &marked).kind, CardKind::Ticket);
    assert_eq!(engine.sync_status().skipped_automated, 1);
}

#[test]
fn a_project_can_take_its_own_tasks_or_all_open_ones_and_see_how_many_first() {
    let (fakes, mut engine) = connected();
    let mine = fakes.tasks.file("Mine", "", &[]);
    fakes.tasks.edit(&mine, |i| i.mine = true);
    fakes.tasks.file("Theirs", "", &[]);
    sync(&mut engine);
    let assigned = ImportFilter { mode: ImportMode::Assigned, include_closed: false };
    let all = ImportFilter { mode: ImportMode::AllOpen, include_closed: false };

    assert_eq!(engine.import_preview(&assigned), Some(1));
    assert_eq!(engine.import_preview(&all), Some(2));

    engine.dispatch(Command::SetImportFilter { filter: assigned }).unwrap();
    sync(&mut engine);
    assert_eq!(engine.state().cards.len(), 1);
}

#[test]
fn criteria_come_from_the_text_else_the_checklist_else_it_is_an_idea() {
    let (fakes, mut engine) = connected();
    let listed = fakes.tasks.file("Listed", "Do it.", &["factory"]);
    fakes.tasks.edit(&listed, |i| i.checklist = vec!["It exports".into()]);
    let bare = fakes.tasks.file("Bare", "Think about it.", &["factory"]);

    sync(&mut engine);

    let page = engine.card_page(card(&engine, &listed).id).unwrap();
    assert_eq!(page.criteria.iter().map(|c| c.text.as_str()).collect::<Vec<_>>(), ["It exports"]);
    assert_eq!(card(&engine, &bare).kind, CardKind::Idea);
}

#[test]
fn cards_follow_the_tasks_title_and_order() {
    let (fakes, mut engine) = connected();
    let first = fakes.tasks.file("First", "", &["factory"]);
    let urgent = fakes.tasks.file("Urgent", "", &["factory"]);
    fakes.tasks.edit(&urgent, |i| i.priority = 3);
    sync(&mut engine);
    let titles = |e: &Engine| e.state().cards.iter().map(|c| c.title.clone()).collect::<Vec<_>>();
    assert_eq!(titles(&engine), ["Urgent", "First"]);

    fakes.tasks.edit(&first, |i| {
        i.title = "Renamed".into();
        i.priority = 4;
    });
    sync(&mut engine);
    assert_eq!(titles(&engine), ["Renamed", "Urgent"]);
}

#[test]
fn a_task_that_goes_away_asks_what_to_do_and_loses_nothing() {
    let (fakes, mut engine) = connected();
    let key = fakes.tasks.file("Export", "", &["factory"]);
    sync(&mut engine);
    fakes.tasks.edit(&key, |i| i.gone = true);

    sync(&mut engine);

    let id = card(&engine, &key).id;
    assert_eq!(engine.card_page(id).unwrap().lapse, Some(Lapse::Gone));
    assert_eq!(card(&engine, &key).status, Status::NeedsYou);

    engine.dispatch(Command::AnswerLapse { card: id, choice: LapseChoice::Keep }).unwrap();
    sync(&mut engine);
    let kept = engine.state().cards[0].clone();
    assert_eq!((kept.origin.source.as_str(), kept.status), ("board", Status::Idle));
    assert_eq!(kept.origin.label, "T-1", "the number people know it by stays");
}

#[test]
fn a_task_that_stops_matching_asks_too_and_clears_when_it_matches_again() {
    let (fakes, mut engine) = connected();
    let key = fakes.tasks.file("Export", "", &["factory"]);
    sync(&mut engine);
    fakes.tasks.edit(&key, |i| i.labels.clear());
    sync(&mut engine);
    let id = card(&engine, &key).id;
    assert_eq!(engine.card_page(id).unwrap().lapse, Some(Lapse::Unmatched));

    fakes.tasks.edit(&key, |i| i.labels = vec!["factory".into()]);
    sync(&mut engine);
    assert_eq!(engine.card_page(id).unwrap().lapse, None);
    assert_eq!(card(&engine, &key).status, Status::Idle);
}

fn statuses(fakes: &Fakes) -> Vec<WorkStatus> {
    fakes
        .tasks
        .sent()
        .into_iter()
        .filter_map(|w| match w {
            SourceWrite::SetStatus { status, .. } => Some(status),
            _ => None,
        })
        .collect()
}

/// A project with a Blueprint and one Ticket from a Task, ready to build.
fn ticket() -> (Fakes, Engine, u64, String) {
    let fakes = Fakes::new();
    fakes.repo.put("factory.toml", "[repo]\nbase_branch = \"main\"\n[worktree]\nsetup = []\n[[checks]]\nname = \"tests\"\ncommand = \"cargo test\"\n[limits]\nretries = 2\n");
    fakes.agent.reviewer_finds_nothing();
    let key = fakes.tasks.file("Export", BODY, &["factory"]);
    let mut engine = Engine::new(fakes.ports(100)).unwrap();
    connect(&mut engine, ADDRESS, TOKEN).unwrap();
    sync(&mut engine);
    let id = card(&engine, &key).id;
    (fakes, engine, id, key)
}

fn move_to(engine: &mut Engine, card: u64, to: &str) {
    let to = if to == "Done" { Phase::done() } else { Phase::new(to) };
    engine.dispatch(Command::MoveCard { card, to, by: Mover::Founder }).unwrap();
}

/// The same Ticket with its plan approved, waiting to be built.
fn ready() -> (Fakes, Engine, u64, String) {
    let (fakes, engine, id, key) = ticket();
    let mut state = engine.state().clone();
    let card = state.cards.iter_mut().find(|c| c.id == id).unwrap();
    (card.phase, card.waiting, card.status) = (Phase::new("Build"), true, Status::Idle);
    state.plans.insert(
        id,
        Plan {
            summary: "Add the export".into(),
            proof_kinds: vec![],
            criteria: Default::default(),
            split: Default::default(),
            decisions: vec![], pr_group: vec![id],
            state: PlanState::Approved,
            notes: vec![],
            approved_at: Some(1),
        },
    );
    *fakes.store.saved.lock().unwrap() = state;
    let engine = Engine::new(fakes.ports(100)).unwrap();
    (fakes, engine, id, key)
}

/// Build and prove the Ticket and send it to Review.
fn build(fakes: &Fakes, engine: &mut Engine, id: u64) {
    fakes.worktrees.set_changed_files(&["src/app.ts"]);
    fakes.agent.scripted.lock().unwrap().push(ScriptedRun::clean("s", &["Built it"], 0.1, 3));
    engine.dispatch(Command::StartRun { card: id, repo: "/repo".into(), prompt: None }).unwrap();
    engine.dispatch(Command::MoveCard { card: id, to: Phase::new("Checks"), by: Mover::Agent }).unwrap();
    engine.dispatch(Command::RunProving { card: id, repo: "/repo".into() }).unwrap();
    engine.dispatch(Command::SendToReview { card: id, approve_unproved: true }).unwrap();
}

#[test]
fn each_change_of_stage_writes_the_tasks_status_once() {
    let (fakes, mut engine, id, key) = ready();
    sync(&mut engine);

    build(&fakes, &mut engine, id);
    sync(&mut engine);
    move_to(&mut engine, id, "Build");
    sync(&mut engine);
    move_to(&mut engine, id, "Done");
    sync(&mut engine);
    sync(&mut engine);

    use WorkStatus::*;
    let sent = statuses(&fakes);
    assert_eq!(sent.last(), Some(&Done), "{sent:?}");
    assert!(sent.windows(2).all(|w| w[0] != w[1]), "each change once: {sent:?}");
    assert!(sent.contains(&InProgress), "sent back returns to In progress: {sent:?}");
    assert_eq!(fakes.tasks.item(&key).status, Some(Done));
}

#[test]
fn only_the_latest_status_waits_while_offline() {
    let (fakes, mut engine, id, _) = ready();
    sync(&mut engine);
    let before = statuses(&fakes).len();
    fakes.tasks.refuse(Some("offline"));
    build(&fakes, &mut engine, id);
    let waiting = engine.state().github.outbox.iter().filter(|w| matches!(w, Write::SetStatus { .. })).count();
    assert_eq!(waiting, 1);
    fakes.tasks.refuse(None);

    sync(&mut engine);

    assert_eq!(statuses(&fakes)[before..], [WorkStatus::Review]);
}

#[test]
fn a_persons_status_wins_and_the_card_follows_it() {
    let (fakes, mut engine, id, key) = ticket();
    fakes.tasks.refuse(Some("offline"));
    move_to(&mut engine, id, "Build");
    fakes.tasks.refuse(None);
    fakes.tasks.edit(&key, |i| i.status = Some(WorkStatus::Done));

    sync(&mut engine);
    sync(&mut engine);

    assert!(statuses(&fakes).is_empty(), "nothing was written over theirs");
    assert_eq!(fakes.tasks.item(&key).status, Some(WorkStatus::Done));
    assert!(card(&engine, &key).phase.is_done());
}

#[test]
fn status_writing_can_be_turned_off() {
    let (fakes, mut engine, id, key) = ticket();
    engine.dispatch(Command::SetSourceWrites { status: false, results: true }).unwrap();

    move_to(&mut engine, id, "Build");
    move_to(&mut engine, id, "Done");
    sync(&mut engine);

    assert!(statuses(&fakes).is_empty());
    assert!(!fakes.tasks.item(&key).done);
    assert!(card(&engine, &key).phase.is_done(), "and the card stays where it was put");
}

fn finish(engine: &mut Engine, id: u64) {
    move_to(engine, id, "Build");
    move_to(engine, id, "Done");
}

#[test]
fn a_finished_card_leaves_its_result_once_and_shows_it() {
    let (fakes, mut engine, id, key) = ticket();
    finish(&mut engine, id);
    sync(&mut engine);
    let mut later = Engine::new(fakes.ports(200)).unwrap();
    move_to(&mut later, id, "Build");
    move_to(&mut later, id, "Done");
    sync(&mut later);

    let posted = fakes.tasks.results(&key);
    assert_eq!(posted.len(), 1, "{posted:?}");
    assert!(posted[0].1.contains("APPROVED WITHOUT PROOF: It works"), "{}", posted[0].1);
    assert!(!posted[0].1.contains("/repo"), "no path on this computer");
    assert_eq!(later.card_page(id).unwrap().result.map(|r| r.text), Some(posted[0].1.clone()));
}

#[test]
fn with_results_off_the_result_stays_on_the_card() {
    let (fakes, mut engine, id, key) = ticket();
    engine.dispatch(Command::SetSourceWrites { status: true, results: false }).unwrap();

    finish(&mut engine, id);
    sync(&mut engine);

    assert!(fakes.tasks.results(&key).is_empty());
    assert!(engine.card_page(id).unwrap().result.is_some());
}

#[test]
fn a_captured_thought_becomes_a_labelled_task() {
    let (fakes, mut engine) = connected();

    engine.dispatch(Command::CaptureIdea { title: "Export to CSV".into() }).unwrap();
    sync(&mut engine);

    let key = &fakes.tasks.keys()[0];
    assert_eq!(fakes.tasks.item(key).labels, ["factory"]);
    assert_eq!(engine.state().cards.len(), 1);
    assert_eq!(card(&engine, key).origin.label, "T-1");
}

#[test]
fn a_task_of_the_same_name_is_the_founders_choice() {
    let (fakes, mut engine) = connected();
    fakes.tasks.file("Export", "", &[]);

    let events = engine.dispatch(Command::CaptureIdea { title: "Export".into() }).unwrap();

    assert!(matches!(&events[0], Event::SameNameFound { label, .. } if label == "T-1"), "{events:?}");
    assert!(engine.state().cards.is_empty());
    assert_eq!(fakes.tasks.keys().len(), 1);

    engine.dispatch(Command::CaptureAsNew { title: "Export".into() }).unwrap();
    assert_eq!(fakes.tasks.keys().len(), 2);
}

#[test]
fn captured_offline_it_is_kept_and_sent_on_the_next_sync() {
    let (fakes, mut engine) = connected();
    fakes.tasks.refuse(Some("offline"));
    engine.dispatch(Command::CaptureIdea { title: "Export".into() }).unwrap();
    let id = engine.state().cards[0].id;
    assert_eq!(engine.state().ref_of(id), "L-1");

    fakes.tasks.refuse(None);
    sync(&mut engine);
    sync(&mut engine);

    assert_eq!(fakes.tasks.keys().len(), 1);
    assert_eq!(engine.state().cards.len(), 1);
    assert_eq!(engine.state().ref_of(id), "T-1");
}

#[test]
fn criteria_written_on_the_board_reach_the_tasks_text() {
    let (fakes, mut engine) = connected();
    engine.dispatch(Command::CaptureIdea { title: "Export".into() }).unwrap();
    let id = engine.state().cards[0].id;

    engine.dispatch(Command::PromoteToTicket { card: id, criteria: vec!["It exports".into()] }).unwrap();
    sync(&mut engine);

    assert!(fakes.tasks.item(&fakes.tasks.keys()[0]).body.contains("It exports"));
}

/// The Ticket in Plan with a plan that splits it in two.
fn split(fakes: &Fakes, engine: &Engine, id: u64) -> Engine {
    let mut state = engine.state().clone();
    state.cards.iter_mut().find(|c| c.id == id).unwrap().phase = Phase::new("Plan");
    let child = |title: &str| ChildDraft { title: title.into(), criteria: vec![format!("{title} works")], codebase: None, ..Default::default() };
    state.plans.insert(
        id,
        Plan {
            summary: "Too big".into(),
            proof_kinds: vec![],
            criteria: Default::default(),
            split: vec![child("One"), child("Two")],
            decisions: vec![], pr_group: vec![],
            state: PlanState::Proposed,
            notes: vec![],
            approved_at: None,
        },
    );
    *fakes.store.saved.lock().unwrap() = state;
    Engine::new(fakes.ports(100)).unwrap()
}

#[test]
fn an_approved_split_makes_subtasks_in_order_and_a_subtask_cannot_be_split() {
    let (fakes, engine, id, key) = ticket();
    let mut engine = split(&fakes, &engine, id);

    engine.dispatch(Command::ApprovePlan { card: id }).unwrap();
    sync(&mut engine);

    let keys = fakes.tasks.keys();
    let made: Vec<_> = keys.iter().filter(|k| **k != key).map(|k| fakes.tasks.item(k)).collect();
    assert_eq!(made.iter().map(|i| i.title.as_str()).collect::<Vec<_>>(), ["One", "Two"]);
    assert!(made.iter().all(|i| i.parent.as_deref() == Some(key.as_str())));
    assert!(made[0].body.contains("One works"));
    assert_eq!(engine.state().cards.len(), 3);

    let part = engine.state().cards.iter().find(|c| c.title == "One").unwrap().id;
    let mut engine = split(&fakes, &engine, part);
    let refused = engine.dispatch(Command::ApprovePlan { card: part }).unwrap_err().to_string();
    assert!(refused.contains("only one level deep"), "{refused}");
}

#[test]
fn a_task_that_is_gone_can_be_deleted_from_the_board_with_its_parts() {
    let (fakes, mut engine) = connected();
    let parent = fakes.tasks.file("Export", "", &["factory"]);
    let other = fakes.tasks.file("A part", "", &[]);
    let parent_key = parent.clone();
    fakes.tasks.edit(&other, |i| i.parent = Some(parent_key));
    sync(&mut engine);
    let parent_id = card(&engine, &parent).id;
    assert_eq!(engine.state().cards.len(), 2, "the part comes with its parent");
    fakes.tasks.edit(&parent, |i| i.gone = true);
    fakes.tasks.edit(&other, |i| i.gone = true);
    sync(&mut engine);

    engine.dispatch(Command::AnswerLapse { card: parent_id, choice: LapseChoice::Delete }).unwrap();
    sync(&mut engine);

    assert!(engine.state().cards.is_empty(), "{:?}", engine.state().cards);
    assert!(!engine.timeline(parent_id).is_empty(), "the record stays");
}

fn with_parts(parts: &[&str]) -> (Fakes, Engine, String, Vec<String>) {
    let (fakes, mut engine) = connected();
    let parent = fakes.tasks.file("Export", BODY, &["factory"]);
    let keys: Vec<String> = parts
        .iter()
        .map(|t| {
            let key = fakes.tasks.file(t, BODY, &[]);
            let p = parent.clone();
            fakes.tasks.edit(&key, |i| i.parent = Some(p));
            key
        })
        .collect();
    sync(&mut engine);
    (fakes, engine, parent, keys)
}

fn kind_of(engine: &Engine, key: &str) -> CardKind {
    card(engine, key).kind
}

#[test]
fn a_task_with_subtasks_is_a_spec_and_is_a_plain_card_again_when_the_subtasks_are_deleted_everywhere() {
    let (fakes, mut engine, parent, parts) = with_parts(&["One", "Two"]);
    assert_eq!(kind_of(&engine, &parent), CardKind::Spec);

    // Deleted in dpaperwork, then on the board.
    for p in &parts {
        fakes.tasks.edit(p, |i| i.gone = true);
    }
    sync(&mut engine);
    for p in &parts {
        let id = card(&engine, p).id;
        engine.dispatch(Command::AnswerLapse { card: id, choice: LapseChoice::Delete }).unwrap();
    }
    sync(&mut engine);

    assert_ne!(kind_of(&engine, &parent), CardKind::Spec, "{:?}", engine.state().cards);
    assert_eq!(engine.state().cards.len(), 1);
}

#[test]
fn a_task_stays_a_spec_while_any_subtask_is_left() {
    let (fakes, mut engine, parent, parts) = with_parts(&["One", "Two"]);
    fakes.tasks.edit(&parts[0], |i| i.gone = true);
    sync(&mut engine);
    let id = card(&engine, &parts[0]).id;
    engine.dispatch(Command::AnswerLapse { card: id, choice: LapseChoice::Delete }).unwrap();
    sync(&mut engine);

    assert_eq!(kind_of(&engine, &parent), CardKind::Spec);
}

#[test]
fn a_subtask_taken_out_of_its_parent_in_dpaperwork_leaves_a_plain_card_behind() {
    let (fakes, mut engine, parent, parts) = with_parts(&["One"]);
    assert_eq!(kind_of(&engine, &parent), CardKind::Spec);
    fakes.tasks.edit(&parts[0], |i| i.parent = None);
    sync(&mut engine);

    assert_ne!(kind_of(&engine, &parent), CardKind::Spec);
}

#[test]
fn a_subtask_moved_to_another_parent_moves_the_spec_with_it() {
    let (fakes, mut engine, parent, parts) = with_parts(&["One"]);
    let other = fakes.tasks.file("Billing", BODY, &["factory"]);
    sync(&mut engine);
    let o = other.clone();
    fakes.tasks.edit(&parts[0], |i| i.parent = Some(o));
    sync(&mut engine);

    assert_ne!(kind_of(&engine, &parent), CardKind::Spec);
    assert_eq!(kind_of(&engine, &other), CardKind::Spec);
}

#[test]
fn reading_again_and_again_changes_nothing() {
    let (fakes, mut engine, parent, _) = with_parts(&["One", "Two"]);
    fakes.tasks.file("Loose", BODY, &["factory"]);
    sync(&mut engine);
    let once = (engine.state().cards.clone(), engine.state().github.issues.len());
    for _ in 0..4 {
        sync(&mut engine);
    }
    assert_eq!((engine.state().cards.clone(), engine.state().github.issues.len()), once);
    assert_eq!(kind_of(&engine, &parent), CardKind::Spec);
}

#[test]
fn an_outage_in_the_middle_loses_nothing_and_the_next_read_catches_up() {
    let (fakes, mut engine, parent, parts) = with_parts(&["One"]);
    let before = engine.state().cards.len();
    fakes.tasks.refuse(Some("dpaperwork is down"));
    fakes.tasks.edit(&parts[0], |i| i.gone = true);
    let _ = engine.dispatch(Command::Sync);
    assert_eq!(engine.state().cards.len(), before, "a failed read removes no card");
    assert_eq!(kind_of(&engine, &parent), CardKind::Spec);

    fakes.tasks.refuse(None);
    sync(&mut engine);
    assert!(matches!(engine.state().github.lapsed.get(&card(&engine, &parts[0]).id), Some(Lapse::Gone)));
}

#[test]
fn a_task_deleted_and_made_again_with_the_same_name_is_a_new_card_and_the_old_one_asks() {
    let (fakes, mut engine) = connected();
    let first = fakes.tasks.file("Export", BODY, &["factory"]);
    sync(&mut engine);
    fakes.tasks.edit(&first, |i| i.gone = true);
    let second = fakes.tasks.file("Export", BODY, &["factory"]);
    sync(&mut engine);

    assert_eq!(engine.state().cards.len(), 2);
    assert!(engine.state().github.lapsed.contains_key(&card(&engine, &first).id));
    assert!(!engine.state().github.lapsed.contains_key(&card(&engine, &second).id));
}

#[test]
fn a_task_closed_in_dpaperwork_finishes_its_card_and_a_reopened_one_does_not_duplicate() {
    let (fakes, mut engine) = connected();
    let key = fakes.tasks.file("Export", BODY, &["factory"]);
    sync(&mut engine);
    fakes.tasks.edit(&key, |i| i.done = true);
    sync(&mut engine);
    fakes.tasks.edit(&key, |i| i.done = false);
    sync(&mut engine);

    assert_eq!(engine.state().cards.iter().filter(|c| c.origin.key == key).count(), 1);
}
