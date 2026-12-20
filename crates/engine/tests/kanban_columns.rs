//! The Kanban's columns come from the Blueprint: Inbox, its phases, then Done. A card waiting to
//! build shows inside the build column, in order.

use factory_board_engine::fakes::Fakes;
use factory_board_engine::blueprint::StepType;
use factory_board_engine::{
    Card, CardId, Command, Direction, Engine, Event, Mover, Phase, Plan, PlanState, Status,
};

fn card(id: CardId, phase: Phase, status: Status) -> Card {
    // `Ready` stands for a card waiting inside Building.
    let waiting = phase == "Ready";
    let phase = if waiting { Phase::new("Building") } else { phase };
    Card { id, title: format!("Card {id}"), phase, waiting, status, kind: Default::default(), created_at: 0, origin: Default::default() }
}

fn board(blueprint: Option<&str>, cards: Vec<Card>) -> Engine {
    let fakes = Fakes::new();
    if let Some(text) = blueprint {
        fakes.repo.put("blueprint.toml", text);
    }
    fakes.store.saved.lock().unwrap().cards = cards;
    Engine::new(fakes.ports(100)).unwrap()
}

fn names(e: &Engine) -> Vec<String> {
    e.kanban().columns.into_iter().map(|c| c.name).collect()
}

const RENAMED: &str = r#"
version = 1
default = "software"

[blueprints.software]
[[blueprints.software.phases]]
name = "Scoping"
step = "agent"
wait = true
[[blueprints.software.phases]]
name = "Making"
step = "agent"
[[blueprints.software.phases]]
name = "Checking"
step = "checks"
project_checks = true
on_fail = { back_to = "Making" }
[[blueprints.software.phases]]
name = "Sign-off"
step = "approval"
[[blueprints.software.phases]]
name = "Release"
step = "deliver"
pull_request = true
"#;

#[test]
fn the_columns_are_inbox_the_blueprints_phases_and_done_with_their_step_types() {
    let e = board(None, vec![]);
    let k = e.kanban();
    assert_eq!(names(&e), ["Inbox", "Planning", "Building", "Proving", "Review", "Merge", "Done"]);
    let steps: Vec<_> = k.columns.iter().map(|c| c.step).collect();
    assert_eq!(
        steps,
        [
            None,
            Some(StepType::Agent),
            Some(StepType::Agent),
            Some(StepType::Checks),
            Some(StepType::Approval),
            Some(StepType::Deliver),
            None
        ]
    );
}

#[test]
fn a_team_that_renames_its_phases_sees_its_own_column_names() {
    let e = board(Some(RENAMED), vec![card(1, Phase::new("Sign-off"), Status::Idle), card(2, Phase::new("Making"), Status::Idle)]);
    assert_eq!(names(&e), ["Inbox", "Scoping", "Making", "Checking", "Sign-off", "Release", "Done"]);
    let k = e.kanban();
    let by = |n: &str| k.columns.iter().find(|c| c.name == n).unwrap().cards.iter().map(|c| c.id).collect::<Vec<_>>();
    assert_eq!(by("Sign-off"), vec![1]);
    assert_eq!(by("Making"), vec![2]);
}

#[test]
fn a_card_approved_and_waiting_to_build_shows_as_waiting_inside_the_build_column() {
    let e = board(
        None,
        vec![card(1, Phase::new("Building"), Status::Running), card(2, Phase::new("Ready"), Status::Idle), card(3, Phase::new("Ready"), Status::Idle)],
    );
    let k = e.kanban();
    assert_eq!(k.columns.len(), 7, "there is no separate Ready column");
    let build = k.columns.iter().find(|c| c.name == "Building").unwrap();
    assert_eq!(build.cards.iter().map(|c| c.id).collect::<Vec<_>>(), vec![1, 2, 3]);
    assert_eq!(build.waiting, vec![2, 3]);
    assert!(k.columns.iter().filter(|c| c.name != "Building").all(|c| c.waiting.is_empty()));
}

#[test]
fn waiting_cards_are_reordered_and_the_column_follows() {
    let mut e = board(None, vec![card(1, Phase::new("Ready"), Status::Idle), card(2, Phase::new("Ready"), Status::Idle), card(3, Phase::new("Ready"), Status::Idle)]);
    e.dispatch(Command::MoveInReady { card: 3, direction: Direction::Up }).unwrap();
    let k = e.kanban();
    let build = k.columns.iter().find(|c| c.name == "Building").unwrap();
    assert_eq!(build.waiting, vec![1, 3, 2]);
    assert_eq!(build.cards.iter().map(|c| c.id).collect::<Vec<_>>(), vec![1, 3, 2]);
}

#[test]
fn dropping_a_card_on_the_build_column_follows_the_rules_it_followed_before() {
    let mut e = board(None, vec![card(1, Phase::new("Planning"), Status::NeedsYou), card(2, Phase::new("Review"), Status::Idle)]);
    let build = e.kanban().columns.iter().position(|c| c.name == "Building").unwrap();
    // From Planning the card waits to build, which needs the plan approved: refused in plain words.
    let events = e.dispatch(Command::MoveToColumn { card: 1, column: build, by: Mover::Founder }).unwrap();
    let Some(Event::MoveRefused { reason, .. }) = events.first() else { panic!("{events:?}") };
    assert!(reason.contains("Planning") && reason.contains("Building") && reason.contains("approve"), "{reason}");
    assert!(!reason.contains("Ready"), "{reason}");
    assert_eq!(e.state().cards[0].phase, Phase::new("Planning"));
    // From elsewhere it is an ordinary move to Building.
    e.dispatch(Command::MoveToColumn { card: 2, column: build, by: Mover::Founder }).unwrap();
    assert_eq!(e.state().cards[1].phase, Phase::new("Building"));
}

#[test]
fn an_approved_plan_lets_the_card_wait_in_the_build_column() {
    let fakes = Fakes::new();
    {
        let mut s = fakes.store.saved.lock().unwrap();
        s.cards = vec![card(1, Phase::new("Planning"), Status::NeedsYou)];
        s.plans.insert(
            1,
            Plan {
                summary: "x".into(),
                proof_kinds: vec![],
                criteria: vec![],
                split: vec![],
                pr_group: vec![1],
                state: PlanState::Approved,
                notes: vec![],
                approved_at: Some(1),
            },
        );
    }
    let mut e = Engine::new(fakes.ports(100)).unwrap();
    let build = e.kanban().columns.iter().position(|c| c.name == "Building").unwrap();
    e.dispatch(Command::MoveToColumn { card: 1, column: build, by: Mover::Founder }).unwrap();
    let queued = &e.state().cards[0];
    assert_eq!((queued.phase.as_str(), queued.waiting), ("Building", true));
    let k = e.kanban();
    assert_eq!(k.columns[build].waiting, vec![1]);
}

#[test]
fn an_agent_is_told_in_the_blueprints_own_words_which_move_it_may_not_make() {
    let mut e = board(Some(RENAMED), vec![card(1, Phase::new("Sign-off"), Status::Idle)]);
    let events = e.dispatch(Command::MoveCard { card: 1, to: Phase::done(), by: Mover::Agent }).unwrap();
    let Some(Event::MoveRefused { reason, .. }) = events.first() else { panic!("{events:?}") };
    assert!(reason.contains("Sign-off") && reason.contains("Done"), "{reason}");
}

#[test]
fn a_column_that_is_not_there_is_refused() {
    let mut e = board(None, vec![card(1, Phase::inbox(), Status::Idle)]);
    assert!(e.dispatch(Command::MoveToColumn { card: 1, column: 99, by: Mover::Founder }).is_err());
}
