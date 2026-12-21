//! Approval and delivery are the board's own places. No Blueprint can make an approval or a
//! delivery happen without a person; each way of trying is refused.

use factory_board_engine::fakes::Fakes;
use factory_board_engine::blueprint::{self, StepType, DEFAULT_BLUEPRINT};
use factory_board_engine::{BoardState, Card, Command, Engine, Event, Mover, Phase, Status};

const REPO: &str = "/repo";

/// A board with one card in `phase`; "Ready" is a card waiting inside Building.
fn board(phase: Phase) -> Engine {
    let waiting = phase == "Ready";
    let phase = if waiting { Phase::new("Build") } else { phase };
    let fakes = Fakes::new();
    *fakes.store.saved.lock().unwrap() = BoardState {
        cards: vec![Card { id: 1, title: "A ticket".into(), phase, waiting, status: Status::Idle, created_at: 0, origin: Default::default(), kind: Default::default() }],
        version: factory_board_engine::BOARD_VERSION,
        ..Default::default()
    };
    Engine::new(fakes.ports(100)).unwrap()
}

fn agent_move(from: Phase, to: Phase) -> (Phase, Vec<Event>) {
    let mut engine = board(from);
    let events = engine.dispatch(Command::MoveCard { card: 1, to, by: Mover::Agent }).unwrap();
    let card = &engine.state().cards[0];
    (if card.waiting { Phase::new("Ready") } else { card.phase.clone() }, events)
}

/// The default Blueprint with one change, saved through the app's own command.
fn save_changed(from: &str, to: &str) -> Result<Vec<Event>, String> {
    assert!(DEFAULT_BLUEPRINT.contains(from), "{from}");
    let mut engine = board(Phase::inbox());
    engine
        .dispatch(Command::SaveBlueprint { repo: REPO.into(), text: DEFAULT_BLUEPRINT.replacen(from, to, 1), previous: None })
        .map_err(|e| e.to_string())
}

#[test]
fn an_agent_cannot_approve_the_plan_send_to_review_or_deliver() {
    for (from, to) in [(Phase::new("Plan"), Phase::new("Build")), (Phase::new("Checks"), Phase::new("Review")), (Phase::new("Review"), Phase::done())] {
        let (now, events) = agent_move(from.clone(), to.clone());
        assert_eq!(now, from, "{from} -> {to}");
        assert!(matches!(events[0], Event::MoveRefused { .. }), "{events:?}");
    }
}

#[test]
fn an_agent_cannot_deliver_from_anywhere() {
    for from in [Phase::new("Build"), Phase::new("Checks"), Phase::new("Plan"), Phase::new("Ready")] {
        let (now, events) = agent_move(from.clone(), Phase::done());
        assert_eq!(now, from);
        assert!(matches!(events[0], Event::MoveRefused { .. }), "{from}: {events:?}");
    }
}


#[test]
fn no_setting_skips_the_person_or_the_guard() {
    let line = "deliver = \"pull request\"";
    for key in ["review = false", "wait = false", "guard = false", "checks = false", "merge = \"auto\""] {
        let err = save_changed(line, &format!("{line}\n{key}")).unwrap_err();
        assert!(err.contains("unknown field"), "{key}: {err}");
        let err = save_changed("name = \"Build\"", &format!("name = \"Build\"\n{key}")).unwrap_err();
        assert!(err.contains("unknown field"), "{key}: {err}");
    }
}

#[test]
fn no_step_may_take_the_name_of_a_place_the_board_keeps() {
    for name in ["Inbox", "Checks", "review", "Done"] {
        let err = save_changed("name = \"Build\"", &format!("name = \"{name}\"")).unwrap_err();
        assert!(err.contains("Fix:"), "{name}: {err}");
    }
}

#[test]
fn every_blueprint_stops_in_review_before_it_delivers() {
    let line = "deliver = \"pull request\"\n";
    for deliver in [line, "deliver = \"folder\"\n", "deliver = { commands = [\"./publish.sh\"] }\n", ""] {
        let file = blueprint::parse(&DEFAULT_BLUEPRINT.replace(line, deliver)).unwrap();
        let places = file.blueprints["software"].places();
        let last = places.last().unwrap();
        assert_eq!((last.name, last.kind), ("Review", StepType::Approval), "{deliver}");
        assert_eq!(places.iter().any(|p| p.kind == StepType::Checks), deliver == line, "{deliver}");
    }
}

#[test]
fn a_team_may_leave_its_plan_unapproved() {
    save_changed("approve = true", "approve = false").unwrap();
}
