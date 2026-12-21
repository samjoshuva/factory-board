//! Scenarios through the engine interface only: commands in, state and events out.

use factory_board_engine::fakes::Fakes;
use factory_board_engine::{
    BoardState, Card, Command, Engine, EngineError, Event, Phase, Status,
};

fn card(id: u64, title: &str, phase: Phase, status: Status) -> Card {
    // `Ready` stands for a card waiting inside Building.
    let waiting = phase == "Ready";
    let phase = if waiting { Phase::new("Build") } else { phase };
    Card { id, title: title.into(), phase, waiting, status, created_at: 0, origin: Default::default(), kind: Default::default() }
}

fn titles(cards: &[Card]) -> Vec<&str> {
    cards.iter().map(|c| c.title.as_str()).collect()
}

#[test]
fn a_captured_idea_shows_under_inbox_ideas_in_the_morning_review() {
    let fakes = Fakes::new();
    let mut engine = Engine::new(fakes.ports(1)).unwrap();
    engine.dispatch(Command::CaptureIdea { title: "Dark mode toggle".into() }).unwrap();

    let review = engine.morning_review();

    assert_eq!(titles(&review.inbox_ideas), vec!["Dark mode toggle"]);
    assert_eq!(engine.state().cards[0].status, Status::Idle);
    assert!(review.needs_you.is_empty() && review.failed.is_empty());
    assert!(review.ready.is_empty() && review.running.is_empty());
}

#[test]
fn the_morning_review_groups_cards_by_status_then_phase() {
    let fakes = Fakes::new();
    *fakes.store.saved.lock().unwrap() = BoardState {
        version: factory_board_engine::BOARD_VERSION,
        cards: vec![
            card(1, "idea", Phase::inbox(), Status::Idle),
            card(2, "plan to approve", Phase::new("Plan"), Status::NeedsYou),
            card(3, "broken build", Phase::new("Build"), Status::Failed),
            card(4, "approved", Phase::new("Ready"), Status::Idle),
            card(5, "building now", Phase::new("Build"), Status::Idle),
            card(6, "waiting on dependency", Phase::new("Ready"), Status::Blocked),
            card(7, "done", Phase::done(), Status::Idle),
            card(8, "idea needing a decision", Phase::inbox(), Status::NeedsYou),
        ],
        ..Default::default()
    };
    fakes.repo.put("factory.toml", "[repo]\nbase_branch = \"main\"\n");
    let mut engine = Engine::new(fakes.ports(0)).unwrap();
    // A card found Running at start-up would be recovered as lost, so start a real run.
    let _going = engine.start_build(5, "/repo", None, false).unwrap();

    let review = engine.morning_review();

    assert_eq!(titles(&review.needs_you), vec!["plan to approve", "idea needing a decision"]);
    assert_eq!(titles(&review.failed), vec!["broken build"]);
    assert_eq!(titles(&review.inbox_ideas), vec!["idea"]);
    assert_eq!(titles(&review.ready), vec!["approved"]);
    assert_eq!(titles(&review.running), vec!["building now"]);
}

#[test]
fn an_empty_board_has_five_empty_groups() {
    let engine = Engine::new(Fakes::new().ports(0)).unwrap();
    let review = engine.morning_review();
    assert!(review.needs_you.is_empty() && review.failed.is_empty());
    assert!(review.inbox_ideas.is_empty() && review.ready.is_empty() && review.running.is_empty());
}

#[test]
fn cards_survive_a_restart_through_the_store() {
    let fakes = Fakes::new();
    let mut first = Engine::new(fakes.ports(5)).unwrap();
    first.dispatch(Command::CaptureIdea { title: "one".into() }).unwrap();
    first.dispatch(Command::CaptureIdea { title: "two".into() }).unwrap();
    drop(first);

    let second = Engine::new(fakes.ports(9)).unwrap();

    assert_eq!(titles(&second.morning_review().inbox_ideas), vec!["one", "two"]);
}

#[test]
fn capturing_an_idea_puts_a_card_on_the_board_and_creates_its_issue() {
    let fakes = Fakes::new();
    let mut engine = Engine::new(fakes.ports(1_700_000_000)).unwrap();
    assert!(engine.state().cards.is_empty());

    let events = engine
        .dispatch(Command::CaptureIdea { title: "  Dark mode toggle ".into() })
        .unwrap();

    let card = &engine.state().cards[0];
    assert_eq!(card.title, "Dark mode toggle");
    assert_eq!(card.phase, Phase::inbox());
    assert_eq!(card.created_at, 1_700_000_000);
    assert_eq!(events, vec![Event::CardCaptured { card: card.clone() }]);

    // The card survives a restart: a new engine over the same store sees it.
    let restarted = Engine::new(fakes.ports(1_700_000_100)).unwrap();
    assert_eq!(restarted.state(), engine.state());
}

#[test]
fn an_idea_without_a_title_is_refused_and_changes_nothing() {
    let fakes = Fakes::new();
    let mut engine = Engine::new(fakes.ports(0)).unwrap();

    let err = engine.dispatch(Command::CaptureIdea { title: "   ".into() }).unwrap_err();

    assert_eq!(err, EngineError::Invalid("an idea needs a title".into()));
    assert!(engine.state().cards.is_empty());
}
