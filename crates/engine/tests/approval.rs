//! Approval and delivery follow the phase's Step type and wait setting. No Blueprint can make an
//! approval or a delivery happen without a person; each way of trying is refused.

use factory_board_engine::fakes::Fakes;
use factory_board_engine::blueprint::DEFAULT_BLUEPRINT;
use factory_board_engine::{BoardState, Card, Command, Engine, Event, Mover, Phase, Status};

const REPO: &str = "/repo";

/// A board with one card in `phase`; "Ready" is a card waiting inside Building.
fn board(phase: Phase) -> Engine {
    let waiting = phase == "Ready";
    let phase = if waiting { Phase::new("Building") } else { phase };
    let fakes = Fakes::new();
    *fakes.store.saved.lock().unwrap() = BoardState {
        cards: vec![Card { id: 1, title: "A ticket".into(), phase, waiting, status: Status::Idle, created_at: 0, origin: Default::default(), kind: Default::default() }],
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
    for (from, to) in [(Phase::new("Planning"), Phase::new("Building")), (Phase::new("Proving"), Phase::new("Review")), (Phase::new("Review"), Phase::done())] {
        let (now, events) = agent_move(from.clone(), to.clone());
        assert_eq!(now, from, "{from} -> {to}");
        assert!(matches!(events[0], Event::MoveRefused { .. }), "{events:?}");
    }
}

#[test]
fn an_agent_cannot_deliver_from_anywhere() {
    for from in [Phase::new("Building"), Phase::new("Proving"), Phase::new("Planning"), Phase::new("Ready")] {
        let (now, events) = agent_move(from.clone(), Phase::done());
        assert_eq!(now, from);
        assert!(matches!(events[0], Event::MoveRefused { .. }), "{from}: {events:?}");
    }
}

#[test]
fn a_blueprint_cannot_make_a_delivery_happen_without_a_person() {
    let err = save_changed("step = \"deliver\"", "step = \"deliver\"\nwait = false").unwrap_err();
    assert!(err.contains("always waits"), "{err}");
}

#[test]
fn a_blueprint_cannot_make_an_approval_happen_without_a_person() {
    let err = save_changed("step = \"approval\"", "step = \"approval\"\nwait = false").unwrap_err();
    assert!(err.contains("always waits"), "{err}");
}

#[test]
fn a_blueprint_may_drop_the_wait_on_an_agent_phase_but_not_on_an_approval() {
    // A team that does not want a plan approved says so; the phase is then an ordinary agent phase.
    save_changed("step = \"agent\"\nwait = true", "step = \"agent\"\nwait = false").unwrap();
}

#[test]
fn a_blueprint_cannot_swap_an_approval_for_a_step_that_runs_by_itself() {
    // Review as a checks step, or Merge as an agent step, would let work through with no person.
    let err = save_changed("name = \"Review\"\nstep = \"approval\"", "name = \"Review\"\nstep = \"checks\"\nproject_checks = true")
        .unwrap_err();
    assert!(err.contains("skip a person"), "{err}");
}

#[test]
fn a_delivery_may_name_commands_because_the_board_runs_them_after_approval() {
    // The file saves; running the commands needs a person's approval (tests/phase_commands.rs).
    save_changed("step = \"deliver\"\npull_request = true", "step = \"deliver\"\ncommands = [\"./publish.sh\"]").unwrap();
}

#[test]
fn a_blueprint_cannot_switch_the_guard_off() {
    let err = save_changed("default = \"software\"", "default = \"software\"\nguard = false").unwrap_err();
    assert!(err.contains("unknown field"), "{err}");
}
