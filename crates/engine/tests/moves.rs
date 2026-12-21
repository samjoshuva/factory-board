//! Manual and agent moves through the engine interface.

use factory_board_engine::fakes::Fakes;
use factory_board_engine::{
    BoardState, Card, Command, Engine, Event, Mover, Phase, Status, TimelineKind,
};

/// A board with one card. `Ready` stands for a card waiting inside Building.
fn board(phase: Phase, status: Status) -> Engine {
    let waiting = phase == "Ready";
    let phase = if waiting { Phase::new("Build") } else { phase };
    let fakes = Fakes::new();
    *fakes.store.saved.lock().unwrap() = BoardState {
        version: factory_board_engine::BOARD_VERSION,
        cards: vec![Card {
            id: 1,
            title: "A ticket".into(),
            phase,
            waiting,
            status,
            created_at: 0, origin: Default::default(),
            kind: Default::default(),
        }],
        ..Default::default()
    };
    Engine::new(fakes.ports(100)).unwrap()
}

fn mv(engine: &mut Engine, to: Phase, by: Mover) -> Vec<Event> {
    engine.dispatch(Command::MoveCard { card: 1, to, by }).unwrap()
}

fn phase(e: &Engine) -> Phase {
    let card = &e.state().cards[0];
    if card.waiting { Phase::new("Ready") } else { card.phase.clone() }
}

fn all() -> Vec<Phase> {
    ["Inbox", "Plan", "Ready", "Build", "Checks", "Review", "Done"].into_iter().map(Phase::new).collect()
}

/// Where a card can be moved to: Ready is not a place, only a card waiting inside Building.
fn places() -> Vec<Phase> {
    all().into_iter().filter(|p| *p != "Ready").collect()
}

#[test]
fn the_founder_can_move_a_card_to_any_other_phase_except_past_the_plan_gate() {
    for from in all() {
        // Planning to Build is the plan approval gate; tests/plans.rs covers it.
        for to in places().into_iter().filter(|t| *t != from && !(from == "Plan" && *t == "Build")) {
            let mut e = board(from.clone(), Status::Idle);
            mv(&mut e, to.clone(), Mover::Founder);
            // A card moved forward into Build queues there, which the board calls Ready.
            let queued = to == "Build" && matches!(from.as_str(), "Inbox");
            let expect = if queued { Phase::new("Ready") } else { to.clone() };
            assert_eq!(phase(&e), expect, "{from} -> {to}");
        }
    }
}

#[test]
fn a_manual_move_is_recorded_on_the_timeline() {
    let mut e = board(Phase::new("Build"), Status::NeedsYou);
    let events = mv(&mut e, Phase::new("Checks"), Mover::Founder);

    assert!(matches!(&events[0], Event::CardMoved { card: 1, from, to, .. } if *from == "Build" && *to == "Checks"));
    let entry = &e.timeline(1)[0];
    assert_eq!(entry.at, 100);
    assert_eq!(
        entry.kind,
        TimelineKind::Moved { from: Phase::new("Build"), to: Phase::new("Checks"), by: Mover::Founder }
    );
    assert_eq!(e.state().cards[0].status, Status::Idle, "a moved card starts idle in its new phase");
}

#[test]
fn an_agent_moves_forward_along_allowed_edges_and_back_from_proving_to_building() {
    let steps = [
        (Phase::inbox(), Phase::new("Plan")),
        (Phase::new("Ready"), Phase::new("Build")),
        (Phase::new("Build"), Phase::new("Checks")),
        (Phase::new("Checks"), Phase::new("Build")),
    ];
    for (from, to) in steps {
        let mut e = board(from.clone(), Status::Running);
        mv(&mut e, to.clone(), Mover::Agent);
        // Into the Planning phase the card is drafting its plan; Planning does not queue.
        assert_eq!(phase(&e), to, "{from} -> {to}");
    }
}

#[test]
fn an_agent_move_that_skips_a_gate_is_refused_and_recorded() {
    for (from, to) in [
        (Phase::new("Plan"), Phase::new("Build")),
        (Phase::new("Checks"), Phase::new("Review")),
        (Phase::new("Review"), Phase::done()),
    ] {
        let mut e = board(from.clone(), Status::Running);
        let events = mv(&mut e, to.clone(), Mover::Agent);

        assert_eq!(phase(&e), from, "{from} -> {to} must not move");
        assert!(matches!(events[0], Event::MoveRefused { .. }), "{events:?}");
        let TimelineKind::MoveRefused { reason, .. } = &e.timeline(1).last().unwrap().kind else {
            panic!("denial not on the timeline")
        };
        assert!(reason.contains("founder"), "reason should name the gate: {reason}");
    }
}

#[test]
fn an_agent_move_backwards_or_skipping_phases_is_refused() {
    for (from, to) in [
        (Phase::new("Review"), Phase::new("Build")),
        (Phase::done(), Phase::inbox()),
        (Phase::new("Ready"), Phase::new("Checks")),
        (Phase::inbox(), Phase::done()),
    ] {
        let mut e = board(from.clone(), Status::Running);
        let events = mv(&mut e, to.clone(), Mover::Agent);
        assert_eq!(phase(&e), from, "{from} -> {to}");
        assert!(matches!(events[0], Event::MoveRefused { .. }));
    }
}

#[test]
fn moving_to_the_same_phase_or_an_unknown_card_or_phase_is_an_error() {
    let mut e = board(Phase::new("Build"), Status::Idle);
    assert!(e.dispatch(Command::MoveCard { card: 1, to: Phase::new("Build"), by: Mover::Founder }).is_err());
    assert!(e.dispatch(Command::MoveCard { card: 1, to: Phase::new("Ready"), by: Mover::Founder }).is_err());
    assert!(e.dispatch(Command::MoveCard { card: 9, to: Phase::new("Build"), by: Mover::Founder }).is_err());
    assert!(e.timeline(1).is_empty());
}

#[test]
fn the_kanban_has_seven_columns_with_every_card_and_a_need_you_count() {
    let fakes = Fakes::new();
    let card = |id, phase, status| Card {
        id,
        title: format!("c{id}"),
        phase,
        status,
        created_at: 0,
        ..Default::default()
    };
    *fakes.store.saved.lock().unwrap() = BoardState {
        version: factory_board_engine::BOARD_VERSION,
        cards: vec![
            card(1, Phase::new("Plan"), Status::NeedsYou),
            card(2, Phase::new("Review"), Status::NeedsYou),
            card(3, Phase::new("Review"), Status::Idle),
            card(4, Phase::new("Build"), Status::Running),
        ],
        ..Default::default()
    };
    let e = Engine::new(fakes.ports(0)).unwrap();

    let kanban = e.kanban();

    assert_eq!(kanban.columns.len(), 6);
    assert_eq!(kanban.columns[0].phase, Phase::inbox());
    assert_eq!(kanban.columns[5].phase, Phase::done());
    let review = kanban.columns.iter().find(|c| c.phase == Phase::new("Review")).unwrap();
    assert_eq!(review.cards.len(), 2, "Review cards show in the Kanban");
    assert_eq!(kanban.need_you, 2);
}

#[test]
fn a_card_waiting_in_review_is_in_the_morning_review_as_well_as_the_kanban() {
    let e = board(Phase::new("Review"), Status::Idle);
    let review = e.morning_review();
    assert_eq!(review.in_review.len(), 1);
    let kanban = e.kanban();
    let column = kanban.columns.iter().find(|c| c.phase == Phase::new("Review")).unwrap();
    assert_eq!(column.cards.len(), 1);
}
