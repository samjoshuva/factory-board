//! The card page through the engine interface: criteria, timeline and comments.

use factory_board_engine::fakes::Fakes;
use factory_board_engine::{CardKind, Command, CriterionState, Engine, Event, TimelineKind};

const REPO: &str = "me/app";

fn ticket(clock: u64) -> (Fakes, Engine, u64) {
    let fakes = Fakes::new();
    let mut engine = Engine::new(fakes.ports(clock)).unwrap();
    engine.dispatch(Command::ConnectRepo { repo: REPO.into() }).unwrap();
    let n = fakes.github.file_issue("Dark mode", "", &["inbox"]);
    engine.dispatch(Command::Sync).unwrap();
    engine
        .dispatch(Command::PromoteToTicket {
            card: n,
            criteria: vec!["Toggle switches theme".into(), "Choice survives restart".into()],
        })
        .unwrap();
    (fakes, engine, n)
}

#[test]
fn the_page_lists_numbered_criteria_as_pending_with_no_evidence() {
    let (_f, engine, n) = ticket(10);
    let page = engine.card_page(n).unwrap();
    assert_eq!(page.card.title, "Dark mode");
    let got: Vec<_> = page
        .criteria
        .iter()
        .map(|c| (c.number, c.text.as_str(), c.state, c.evidence.clone()))
        .collect();
    assert_eq!(
        got,
        vec![
            (1, "Toggle switches theme", CriterionState::Pending, None),
            (2, "Choice survives restart", CriterionState::Pending, None),
        ]
    );
}

#[test]
fn criteria_are_read_from_checkbox_lists_too() {
    let fakes = Fakes::new();
    let mut engine = Engine::new(fakes.ports(1)).unwrap();
    engine.dispatch(Command::ConnectRepo { repo: REPO.into() }).unwrap();
    let n = fakes.github.file_issue(
        "Card page",
        "## What\nx\n\n## Acceptance criteria\n- [ ] Shows state\n- [x] Works in dark\n\n## Notes\n1. not a criterion",
        &["inbox"],
    );
    engine.dispatch(Command::Sync).unwrap();
    let texts: Vec<_> = engine.card_page(n).unwrap().criteria.into_iter().map(|c| c.text).collect();
    assert_eq!(texts, vec!["Shows state", "Works in dark"]);
}

#[test]
fn a_criterion_takes_a_state_and_evidence_link_and_the_change_is_on_the_timeline() {
    let (_f, mut engine, n) = ticket(10);
    engine
        .dispatch(Command::SetCriterion {
            card: n,
            number: 2,
            state: CriterionState::Proved,
            evidence: Some("https://example.com/proof/2.png".into()),
        })
        .unwrap();
    let page = engine.card_page(n).unwrap();
    assert_eq!(page.criteria[1].state, CriterionState::Proved);
    assert_eq!(page.criteria[1].evidence.as_deref(), Some("https://example.com/proof/2.png"));
    assert_eq!(page.criteria[0].state, CriterionState::Pending);
    let last = page.timeline.last().unwrap();
    assert_eq!(last.kind, TimelineKind::CriterionUpdated);
    assert!(last.text.contains('2') && last.text.contains("proved"), "{}", last.text);
}

#[test]
fn an_unknown_criterion_is_refused_and_changes_nothing() {
    let (_f, mut engine, n) = ticket(10);
    let before = engine.state().clone();
    let err = engine
        .dispatch(Command::SetCriterion { card: n, number: 9, state: CriterionState::Proved, evidence: None })
        .unwrap_err();
    assert!(err.to_string().contains("criterion 9"), "{err}");
    assert_eq!(engine.state(), &before);
}

#[test]
fn a_comment_lands_on_the_timeline_with_its_time_and_is_pending_for_the_next_run() {
    let (_f, mut engine, n) = ticket(42);
    let events = engine
        .dispatch(Command::AddComment { card: n, text: "  Use the system font  ".into() })
        .unwrap();
    assert!(matches!(events.as_slice(), [Event::CommentAdded { card, .. }] if *card == n));
    let page = engine.card_page(n).unwrap();
    let last = page.timeline.last().unwrap();
    assert_eq!(
        (last.kind.clone(), last.text.as_str(), last.at),
        (TimelineKind::Comment, "Use the system font", 42)
    );
    let pending: Vec<_> = engine.pending_comments(n).into_iter().map(|e| e.text).collect();
    assert_eq!(pending, vec!["Use the system font"]);
}

#[test]
fn delivering_comments_to_a_run_empties_the_queue_but_keeps_the_timeline() {
    let (_f, mut engine, n) = ticket(1);
    engine.dispatch(Command::AddComment { card: n, text: "first".into() }).unwrap();
    engine.dispatch(Command::AddComment { card: n, text: "second".into() }).unwrap();
    engine.dispatch(Command::MarkCommentsDelivered { card: n }).unwrap();
    assert!(engine.pending_comments(n).is_empty());
    let page = engine.card_page(n).unwrap();
    assert_eq!(page.timeline.iter().filter(|e| e.kind == TimelineKind::Comment).count(), 2);
    assert_eq!(page.timeline.last().unwrap().kind, TimelineKind::CommentsDelivered);

    engine.dispatch(Command::AddComment { card: n, text: "third".into() }).unwrap();
    assert_eq!(engine.pending_comments(n).len(), 1);
}

#[test]
fn a_blank_comment_or_unknown_card_is_refused_with_what_to_do() {
    let (_f, mut engine, n) = ticket(1);
    let err = engine.dispatch(Command::AddComment { card: n, text: "   ".into() }).unwrap_err();
    assert!(err.to_string().contains("Fix:"), "{err}");
    let err = engine.dispatch(Command::AddComment { card: 999, text: "hi".into() }).unwrap_err();
    assert!(err.to_string().contains("999"), "{err}");
    assert!(engine.card_page(999).is_err());
}

#[test]
fn the_timeline_records_capture_and_promotion_in_order() {
    let fakes = Fakes::new();
    let mut engine = Engine::new(fakes.ports(5)).unwrap();
    engine.dispatch(Command::ConnectRepo { repo: REPO.into() }).unwrap();
    engine.dispatch(Command::CaptureIdea { title: "Idea".into() }).unwrap();
    let id = engine.state().cards[0].id;
    engine.dispatch(Command::PromoteToTicket { card: id, criteria: vec!["Works".into()] }).unwrap();
    let kinds: Vec<_> = engine.card_page(id).unwrap().timeline.iter().map(|e| e.kind.clone()).collect();
    assert_eq!(kinds, vec![TimelineKind::Captured, TimelineKind::Promoted]);
}

#[test]
fn a_review_card_page_lists_the_tickets_it_carries() {
    let (fakes, mut engine, a) = ticket(1);
    let pr = fakes.github.file_issue("PR: dark mode", "", &["inbox"]);
    engine.dispatch(Command::Sync).unwrap();
    engine.dispatch(Command::CarryTickets { review: pr, tickets: vec![a] }).unwrap();
    let page = engine.card_page(pr).unwrap();
    assert_eq!(page.card.kind, CardKind::Review);
    assert_eq!(page.carries.iter().map(|c| c.id).collect::<Vec<_>>(), vec![a]);
    assert!(engine.card_page(a).unwrap().carries.is_empty());

    let err = engine.dispatch(Command::CarryTickets { review: pr, tickets: vec![pr] }).unwrap_err();
    assert!(err.to_string().contains("Fix:"), "{err}");
}
