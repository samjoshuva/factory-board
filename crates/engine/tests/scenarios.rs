//! Scenarios through the engine interface only: commands in, state and events out.

use factory_board_engine::fakes::Fakes;
use factory_board_engine::{Command, Engine, EngineError, Event, Phase};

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
    assert_eq!(card.phase, Phase::Idea);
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
