//! Tickets, Specs and dependencies through the engine interface, against the fake GitHub.

use factory_board_engine::fakes::Fakes;
use factory_board_engine::{CardKind, Command, Engine, IssueState, Phase, Status};

const REPO: &str = "me/app";

fn connected() -> (Fakes, Engine) {
    let fakes = Fakes::new();
    let mut engine = Engine::new(fakes.ports(1)).unwrap();
    engine.dispatch(Command::ConnectRepo { repo: REPO.into() }).unwrap();
    (fakes, engine)
}

fn idea(fakes: &Fakes, engine: &mut Engine, title: &str) -> u64 {
    let n = fakes.github.file_issue(title, "", &["inbox"]);
    engine.dispatch(Command::Sync).unwrap();
    n
}

fn card(e: &Engine, id: u64) -> &factory_board_engine::Card {
    e.state().cards.iter().find(|c| c.id == id).expect("card not on board")
}

#[test]
fn promoting_an_idea_needs_at_least_one_numbered_criterion() {
    let (fakes, mut engine) = connected();
    let n = idea(&fakes, &mut engine, "Dark mode");

    for criteria in [vec![], vec!["  ".to_string()]] {
        let err = engine.dispatch(Command::PromoteToTicket { card: n, criteria }).unwrap_err();
        assert!(err.to_string().contains("acceptance criterion"), "unhelpful: {err}");
    }
    assert_eq!(card(&engine, n).kind, CardKind::Idea);
}

#[test]
fn promoting_with_no_criteria_uses_the_ones_already_in_the_issue() {
    let (fakes, mut engine) = connected();
    let body = "Rate-limit the webhook.\n\n## Acceptance criteria\n- [ ] Over-limit calls get a 429\n- [ ] The limit is per key\n\n## Notes\nSee the incident.";
    let n = fakes.github.file_issue("Rate limit", body, &["inbox"]);
    engine.dispatch(Command::Sync).unwrap();

    engine.dispatch(Command::PromoteToTicket { card: n, criteria: vec![] }).unwrap();
    assert_eq!(card(&engine, n).kind, CardKind::Ticket);
    assert_eq!(card(&engine, n).phase, Phase::new("Planning"));
    let page = engine.card_page(n).unwrap();
    assert_eq!(page.criteria.len(), 2);
    // The issue is left exactly as written: nothing to send back.
    engine.dispatch(Command::Sync).unwrap();
    assert_eq!(fakes.github.issue(n).body, body);
}

#[test]
fn edited_criteria_replace_the_issues_section_and_keep_the_rest() {
    let (fakes, mut engine) = connected();
    let body = "Intro.\n\n## Acceptance criteria\n- [ ] Old one\n\n## Notes\nKeep me.";
    let n = fakes.github.file_issue("Thing", body, &["inbox"]);
    engine.dispatch(Command::Sync).unwrap();

    engine.dispatch(Command::PromoteToTicket { card: n, criteria: vec!["New one".into(), "New two".into()] }).unwrap();
    engine.dispatch(Command::Sync).unwrap();
    let sent = fakes.github.issue(n).body;
    assert!(sent.contains("## Acceptance criteria\n1. New one\n2. New two"), "{sent}");
    assert!(!sent.contains("Old one"), "{sent}");
    assert!(sent.contains("Intro.") && sent.contains("## Notes\nKeep me."), "{sent}");
    assert_eq!(sent.matches("Acceptance criteria").count(), 1, "{sent}");
}

#[test]
fn a_promoted_idea_is_a_ticket_with_numbered_criteria_in_its_issue() {
    let (fakes, mut engine) = connected();
    let n = idea(&fakes, &mut engine, "Dark mode");

    engine
        .dispatch(Command::PromoteToTicket {
            card: n,
            criteria: vec!["Toggle switches theme".into(), "Choice survives restart".into()],
        })
        .unwrap();
    assert_eq!(card(&engine, n).kind, CardKind::Ticket);
    assert_eq!(card(&engine, n).phase, Phase::new("Planning"));

    engine.dispatch(Command::Sync).unwrap();
    let body = fakes.github.issue(n).body;
    assert!(body.contains("1. Toggle switches theme\n2. Choice survives restart"), "{body}");
}

#[test]
fn only_an_idea_can_be_promoted() {
    let (fakes, mut engine) = connected();
    let n = idea(&fakes, &mut engine, "Dark mode");
    let cmd = Command::PromoteToTicket { card: n, criteria: vec!["Works".into()] };
    engine.dispatch(cmd.clone()).unwrap();
    assert!(engine.dispatch(cmd).is_err());
}

#[test]
fn a_spec_is_a_progress_rollup_and_not_a_card_in_a_column() {
    let (fakes, mut engine) = connected();
    let spec = fakes.github.file_issue("Spec: theming", "", &[]);
    let a = fakes.github.file_issue("A", "", &["inbox"]);
    let b = fakes.github.file_issue("B", "", &["inbox"]);
    fakes.github.link_sub_issue(spec, a);
    fakes.github.link_sub_issue(spec, b);
    engine.dispatch(Command::Sync).unwrap();

    let rollup = engine.specs();
    assert_eq!(rollup.len(), 1);
    assert_eq!((rollup[0].id, rollup[0].title.as_str()), (spec, "Spec: theming"));
    assert_eq!((rollup[0].shipped, rollup[0].total), (0, 2));
    let queued: Vec<u64> = engine.morning_review().inbox_ideas.iter().map(|c| c.id).collect();
    assert_eq!(queued, vec![a, b]);

    fakes.github.edit(a, |i| i.state = IssueState::Closed);
    engine.dispatch(Command::Sync).unwrap();
    assert_eq!((engine.specs()[0].shipped, engine.specs()[0].total), (1, 2));
}

#[test]
fn sub_issue_edges_are_sent_with_database_ids_and_read_back() {
    let (fakes, mut engine) = connected();
    let spec = idea(&fakes, &mut engine, "Spec: theming");
    let child = idea(&fakes, &mut engine, "Toggle");

    engine.dispatch(Command::AddSubIssue { parent: spec, child }).unwrap();
    assert_eq!(engine.specs().len(), 1, "a card with children is a Spec");
    engine.dispatch(Command::Sync).unwrap();

    assert_eq!(
        fakes.github.writes().last().unwrap(),
        &format!("add_sub_issue #{spec} <- id {}", fakes.github.database_id(child))
    );
    assert_eq!(fakes.github.parent_of(child), Some(spec));
    engine.dispatch(Command::Sync).unwrap();
    assert_eq!(engine.specs()[0].total, 1);
}

#[test]
fn a_card_with_an_open_blocker_is_blocked_until_the_blocker_closes() {
    let (fakes, mut engine) = connected();
    let blocker = idea(&fakes, &mut engine, "Schema");
    let blocked = idea(&fakes, &mut engine, "Screen");

    engine.dispatch(Command::AddBlockedBy { card: blocked, blocker }).unwrap();
    assert_eq!(card(&engine, blocked).status, Status::Blocked);
    engine.dispatch(Command::Sync).unwrap();
    assert_eq!(
        fakes.github.writes().last().unwrap(),
        &format!("add_blocked_by #{blocked} <- id {}", fakes.github.database_id(blocker))
    );
    assert_eq!(card(&engine, blocked).status, Status::Blocked);

    fakes.github.edit(blocker, |i| i.state = IssueState::Closed);
    engine.dispatch(Command::Sync).unwrap();
    assert_eq!(card(&engine, blocked).status, Status::Idle);
}

#[test]
fn a_dependency_made_on_github_blocks_the_card() {
    let (fakes, mut engine) = connected();
    let blocker = idea(&fakes, &mut engine, "Schema");
    let blocked = idea(&fakes, &mut engine, "Screen");
    fakes.github.block(blocked, blocker);

    engine.dispatch(Command::Sync).unwrap();

    assert_eq!(card(&engine, blocked).status, Status::Blocked);
}
