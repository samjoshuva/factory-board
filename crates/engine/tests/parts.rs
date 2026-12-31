//! A parent and its parts: each part is an ordinary card, and the parent finishes with the last.

use factory_board_engine::fakes::Fakes;
use factory_board_engine::{BoardState, CardKind, Command, Engine, IssueState, Secret, Status};

const DIR: &str = "/repo";
const BODY: &str = "Do it.\n\n## Acceptance criteria\n\n1. It works\n";
const BLUEPRINT: &str = r#"version = 2
default = "software"

[blueprints.software]
deliver = "pull request"

[[blueprints.software.steps]]
name = "Build"
"#;

fn fakes() -> Fakes {
    let fakes = Fakes::new();
    fakes.repo.put("blueprint.toml", BLUEPRINT);
    fakes.repo.put("factory.toml", "[repo]\nbase_branch = \"main\"\n[[checks]]\nname = \"tests\"\ncommand = \"cargo test\"\n");
    fakes.agent.reviewer_finds_nothing();
    fakes
}

/// An issue with two parts, the second blocked by the first.
fn issues() -> (Fakes, Engine, u64, [u64; 2]) {
    let fakes = fakes();
    let mut engine = Engine::new(fakes.ports(100)).unwrap();
    engine.dispatch(Command::ConnectRepo { repo: "me/app".into() }).unwrap();
    let parent = fakes.github.file_issue("Export", BODY, &["inbox"]);
    let parts = [0, 1].map(|i| {
        let n = fakes.github.file_issue(&format!("Part {i}"), BODY, &["inbox"]);
        fakes.github.link_sub_issue(parent, n);
        n
    });
    fakes.github.block(parts[1], parts[0]);
    engine.dispatch(Command::Sync).unwrap();
    (fakes, engine, parent, parts)
}

fn card(e: &Engine, id: u64) -> &factory_board_engine::Card {
    e.state().cards.iter().find(|c| c.id == id).expect("card")
}

fn deliver(e: &mut Engine, id: u64) {
    if card(e, id).kind == CardKind::Idea {
        e.dispatch(Command::PromoteToTicket { card: id, criteria: vec![] }).unwrap();
    }
    e.dispatch(Command::RunChain { card: id, repo: DIR.into(), prompt: None, resume: false }).unwrap();
    let _ = e.dispatch(Command::SendToReview { card: id, approve_unproved: true });
    if !e.state().pull_requests.values().any(|p| p.tickets.contains(&id)) {
        e.dispatch(Command::OpenPullRequest { card: id, repo: DIR.into() }).unwrap();
    }
    let pr = *e.state().pull_requests.iter().find(|(_, p)| p.tickets.contains(&id)).expect("a pull request").0;
    e.dispatch(Command::MergePullRequest { card: pr, repo: DIR.into() }).unwrap();
}

#[test]
fn each_part_ships_by_itself_in_blocker_order_and_the_last_one_finishes_the_parent() {
    let (fakes, mut e, parent, [first, second]) = issues();
    assert_eq!((card(&e, parent).kind, card(&e, second).status), (CardKind::Spec, Status::Blocked));

    deliver(&mut e, first);
    e.dispatch(Command::Sync).unwrap();
    assert!(!card(&e, parent).phase.is_done(), "a part is still open");
    assert_eq!(card(&e, second).status, Status::Idle, "delivering the first frees the second");

    deliver(&mut e, second);
    assert!(fakes.worktrees.bases().iter().all(|(_, base)| base == "main"), "each starts from the base");
    assert!(card(&e, parent).phase.is_done());
    e.dispatch(Command::Sync).unwrap();
    assert_eq!(fakes.github.issue(parent).state, IssueState::Closed, "and it is closed where it came from");
}

#[test]
fn a_parent_nothing_was_built_for_is_never_closed_by_the_board() {
    let (fakes, mut e, parent, parts) = issues();
    for p in parts {
        fakes.github.edit(p, |i| i.state = IssueState::Closed);
    }
    e.dispatch(Command::Sync).unwrap();
    e.dispatch(Command::Sync).unwrap();

    assert!(!card(&e, parent).phase.is_done());
    assert_eq!(fakes.github.issue(parent).state, IssueState::Open);
}

#[test]
fn a_part_assigned_to_someone_else_is_left_to_them() {
    let fakes = fakes();
    let mut e = Engine::new(fakes.ports(100)).unwrap();
    e.dispatch(Command::ConnectTasks {
        address: "https://work.example/mcp".into(),
        token: Secret("t".into()),
        project_id: "p1".into(),
        project_name: "Acme".into(),
        more: vec![],
    })
    .unwrap();
    let parent = fakes.tasks.file("Export", BODY, &["factory"]);
    let theirs = fakes.tasks.file("Theirs", BODY, &[]);
    fakes.tasks.edit(&theirs, |i| {
        i.parent = Some(parent.clone());
        i.others = true;
    });
    e.dispatch(Command::Sync).unwrap();
    let id = e.state().cards.iter().find(|c| c.origin.key == theirs).expect("it is on the board to follow").id;

    let refused = e.dispatch(Command::RunChain { card: id, repo: DIR.into(), prompt: None, resume: false }).unwrap_err();
    assert!(refused.to_string().contains("assigned to someone else"), "{refused}");
    assert!(e.take_ready_jobs().jobs.is_empty(), "nothing starts on it by itself");

    fakes.tasks.edit(&theirs, |i| i.others = false);
    e.dispatch(Command::Sync).unwrap();
    e.dispatch(Command::RunChain { card: id, repo: DIR.into(), prompt: None, resume: false }).unwrap();
}

#[test]
fn a_board_saved_in_the_middle_of_a_spec_run_opens_with_its_parts_as_cards() {
    let (fakes, e, parent, [first, _]) = issues();
    let mut saved = serde_json::to_value(e.state()).unwrap();
    drop(e);
    saved["spec_runs"] = serde_json::json!({ parent.to_string(): { "repo": DIR, "members": [first], "landed": [first] } });
    saved["timelines"][first.to_string()] = serde_json::json!([{ "at": 1, "kind": { "type": "landed" }, "text": "Landed" }]);
    *fakes.store.saved.lock().unwrap() = serde_json::from_value::<BoardState>(saved).unwrap();

    let mut e = Engine::new(fakes.ports(200)).unwrap();
    assert!(e.timeline(first).iter().any(|t| t.text == "Landed"));
    deliver(&mut e, first);
    assert!(card(&e, first).phase.is_done());
}

#[test]
fn a_factory_file_with_the_old_setting_still_opens() {
    let old = "name = \"Shop\"\nreview_children = true\n";
    assert_eq!(factory_board_engine::parse_factory_file(old).unwrap().name, "Shop");
}
