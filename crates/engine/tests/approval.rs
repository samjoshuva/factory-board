//! Approval and delivery follow the phase's Step type and wait setting. No Workflow can make an
//! approval or a delivery happen without a person; each way of trying is refused.

use factory_board_engine::fakes::Fakes;
use factory_board_engine::workflow::DEFAULT_WORKFLOW;
use factory_board_engine::{BoardState, Card, Command, Engine, Event, Mover, Phase, Status};

const REPO: &str = "/repo";

fn board(phase: Phase) -> Engine {
    let fakes = Fakes::new();
    *fakes.store.saved.lock().unwrap() = BoardState {
        cards: vec![Card { id: 1, title: "A ticket".into(), phase, status: Status::Idle, created_at: 0, kind: Default::default() }],
        ..Default::default()
    };
    Engine::new(fakes.ports(100)).unwrap()
}

fn agent_move(from: Phase, to: Phase) -> (Phase, Vec<Event>) {
    let mut engine = board(from);
    let events = engine.dispatch(Command::MoveCard { card: 1, to, by: Mover::Agent }).unwrap();
    (engine.state().cards[0].phase, events)
}

/// The default Workflow with one change, saved through the app's own command.
fn save_changed(from: &str, to: &str) -> Result<Vec<Event>, String> {
    assert!(DEFAULT_WORKFLOW.contains(from), "{from}");
    let mut engine = board(Phase::Inbox);
    engine
        .dispatch(Command::SaveWorkflow { repo: REPO.into(), text: DEFAULT_WORKFLOW.replacen(from, to, 1), previous: None })
        .map_err(|e| e.to_string())
}

#[test]
fn an_agent_cannot_approve_the_plan_send_to_review_or_deliver() {
    for (from, to) in [(Phase::Planning, Phase::Ready), (Phase::Proving, Phase::Review), (Phase::Review, Phase::Shipped)] {
        let (now, events) = agent_move(from, to);
        assert_eq!(now, from, "{from:?} -> {to:?}");
        assert!(matches!(events[0], Event::MoveRefused { .. }), "{events:?}");
    }
}

#[test]
fn an_agent_cannot_deliver_from_anywhere() {
    for from in [Phase::Building, Phase::Proving, Phase::Planning, Phase::Ready] {
        let (now, events) = agent_move(from, Phase::Shipped);
        assert_eq!(now, from);
        assert!(matches!(events[0], Event::MoveRefused { .. }), "{from:?}: {events:?}");
    }
}

#[test]
fn a_workflow_cannot_make_a_delivery_happen_without_a_person() {
    let err = save_changed("step = \"deliver\"", "step = \"deliver\"\nwait = false").unwrap_err();
    assert!(err.contains("always waits"), "{err}");
}

#[test]
fn a_workflow_cannot_make_an_approval_happen_without_a_person() {
    let err = save_changed("step = \"approval\"", "step = \"approval\"\nwait = false").unwrap_err();
    assert!(err.contains("always waits"), "{err}");
}

#[test]
fn a_workflow_cannot_skip_the_plan_approval() {
    let err = save_changed("step = \"agent\"\nwait = true", "step = \"agent\"\nwait = false").unwrap_err();
    assert!(err.contains("skip plan approval"), "{err}");
}

#[test]
fn a_workflow_cannot_swap_an_approval_for_a_step_that_runs_by_itself() {
    // Review as a checks step, or Merge as an agent step, would let work through with no person.
    let err = save_changed("name = \"Review\"\nstep = \"approval\"", "name = \"Review\"\nstep = \"checks\"\nproject_checks = true")
        .unwrap_err();
    assert!(err.contains("can only run"), "{err}");
    let err = save_changed("step = \"deliver\"\npull_request = true", "step = \"agent\"").unwrap_err();
    assert!(err.contains("can only run"), "{err}");
}

#[test]
fn a_workflow_cannot_have_an_agent_deliver_with_a_command_of_its_own() {
    let err = save_changed("step = \"deliver\"\npull_request = true", "step = \"deliver\"\ncommands = [\"gh pr merge\"]")
        .unwrap_err();
    assert!(err.contains("cannot"), "{err}");
}

#[test]
fn a_workflow_cannot_switch_the_guard_off() {
    let err = save_changed("default = \"software\"", "default = \"software\"\nguard = false").unwrap_err();
    assert!(err.contains("unknown field"), "{err}");
}
