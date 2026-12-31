//! What the board no longer reads: Blueprints written before they had steps. A file is answered
//! with what to do, and a board saved with them opens with nothing lost.

use factory_board_engine::fakes::Fakes;
use factory_board_engine::blueprint::{parse, OLD_FORMAT};
use factory_board_engine::{BoardState, Command, Engine, Mover, Phase, Status, TimelineKind};

const REPO: &str = "/repo";
const OLD: &str = "version = 1\ndefault = \"w\"\n\n[[blueprints.w.phases]]\nname = \"Draft\"\nstep = \"agent\"\n";

#[test]
fn an_old_file_is_answered_with_one_sentence_that_says_what_to_do() {
    for old in [OLD.to_string(), OLD.replace("blueprints.", "workflows."), OLD.replace("version = 1\n", "")] {
        assert_eq!(parse(&old).unwrap_err(), [OLD_FORMAT], "{old}");
    }
}

#[test]
fn a_project_with_an_old_file_is_told_so_and_nothing_runs() {
    for path in ["blueprint.toml", "workflow.toml", ".factory/workflow.toml", ".factory/blueprint.toml"] {
        let fakes = Fakes::new();
        fakes.repo.put(path, OLD);
        let mut engine = Engine::new(fakes.ports(100)).unwrap();
        let outline = engine.blueprint_outline(REPO);
        assert!(outline.problems.iter().any(|p| p.contains(OLD_FORMAT)), "{path}: {:?}", outline.problems);
        engine.dispatch(Command::CaptureIdea { title: "Export".into() }).unwrap();
        let card = engine.state().cards[0].id;
        let refused = engine.dispatch(Command::StartRun { card, repo: REPO.into(), prompt: None });
        assert!(refused.is_err(), "{path}");
        assert!(fakes.agent.requests.lock().unwrap().is_empty());
        assert_eq!(fakes.repo.get(path).as_deref(), Some(OLD), "the file is left as it is");
    }
}

/// A board as the version before steps wrote it: cards in the old phases, their Blueprint kept
/// with them, a phase's own question open, and work waiting for the retry of a failed check.
fn old_board() -> BoardState {
    let flow = serde_json::json!({
        "labels": [], "review_children": true, "task_status": null, "inbox": [],
        "phases": [
            { "name": "Building", "step": "agent", "wait": false, "goal": "Ship it", "paths": [] },
            { "name": "Proving", "step": "checks", "project_checks": true, "on_fail": { "back_to": "Building", "retries": 2 } },
            { "name": "Files", "step": "wait", "file": "a.txt" },
            { "name": "Sign-off", "step": "approval" },
            { "name": "Merge", "step": "deliver", "pull_request": true }
        ]
    });
    let card = |id: u64, phase: &str, status: &str| {
        serde_json::json!({ "id": id, "title": format!("Card {id}"), "phase": phase, "status": status, "kind": "ticket", "created_at": 1 })
    };
    let at = |phase: &str, step: &str| serde_json::json!({ "blueprint": "software", "phase": phase, "step": step, "pinned": flow });
    let run = serde_json::json!({ "state": "completed", "worktree": "/fake/worktrees/card-2", "branch": "factory/card-2", "session_id": "s", "database": null, "reason": null, "cost_usd": 0.1, "turns": 3, "progress": [] });
    let entry = serde_json::json!({ "at": 5, "text": "Moved from inbox to Building", "kind": { "type": "moved", "from": "inbox", "to": "Building", "by": "founder" } });
    serde_json::from_value(serde_json::json!({
        "version": 2,
        "blueprints": { "software": flow },
        "cards": [card(1, "Inbox", "idle"), card(2, "Building", "running"), card(3, "Proving", "needs_you"), card(4, "Files", "idle"), card(5, "Sign-off", "needs_you"), card(6, "Done", "idle")],
        "placements": { "2": at("Building", "agent"), "3": at("Proving", "checks"), "4": at("Files", "wait"), "5": at("Sign-off", "approval") },
        "runs": { "2": run },
        "unchecked": [2, 3],
        "phase_questions": { "2": { "phase": "Building", "state": "asked" } },
        "reviews": { "5": { "Proving": true } },
        "timelines": { "2": [entry] },
        "orchestrator": { "questions": [{ "id": 1, "card": 2, "from": "phase", "to": "founder", "text": "Which tone?", "asked_at": 5, "phase": "Building" }] }
    }))
    .unwrap()
}

#[test]
fn a_board_saved_before_steps_opens_with_work_under_way_back_in_the_inbox() {
    let fakes = Fakes::new();
    *fakes.store.saved.lock().unwrap() = old_board();

    let mut engine = Engine::new(fakes.ports(100)).unwrap();

    let at = |e: &Engine, id: u64| {
        let c = e.state().cards.iter().find(|c| c.id == id).unwrap();
        (c.phase.to_string(), c.status)
    };
    assert_eq!(at(&engine, 1).0, "Inbox");
    for id in [2, 3, 4] {
        assert_eq!(at(&engine, id), ("Inbox".to_string(), Status::Idle), "card {id}");
    }
    assert_eq!(at(&engine, 5).0, "Review", "what waited for a person still does");
    assert_eq!(at(&engine, 6).0, "Done");
    // Nothing of the work is lost, and the card says why it moved.
    let run = &engine.state().runs[&2];
    assert_eq!((run.branch.as_deref(), run.worktree.as_deref()), (Some("factory/card-2"), Some("/fake/worktrees/card-2")));
    let timeline = engine.timeline(2);
    assert!(timeline.iter().any(|e| e.text.contains("Moved from inbox to Building")));
    assert!(timeline.iter().any(|e| matches!(&e.kind, TimelineKind::Moved { by: Mover::Board, .. }) && e.text.contains("came back to the Inbox")));
    assert!(engine.founder_questions().is_empty(), "a question of a step that is gone waits for nobody");

    // The card can be taken up again on the current Blueprint.
    engine.dispatch(Command::MoveCard { card: 2, to: Phase::new("Plan"), by: Mover::Founder }).unwrap();
    assert_eq!(at(&engine, 2).0, "Plan");

    // Saved once, it opens the same way again.
    let again = Engine::new(fakes.ports(200)).unwrap();
    assert_eq!(at(&again, 2).0, "Plan");
}

#[test]
fn a_blueprint_with_delivery_commands_opens_runs_none_and_says_so_when_a_card_is_done() {
    let fakes = Fakes::new();
    fakes.folders.set_folder("/notes", false);
    fakes.repo.put(
        "blueprint.toml",
        "version = 2\n\n[blueprints.post]\ndeliver = { commands = [\"./publish.sh\"], secrets = [\"SITE_TOKEN\"] }\n\n[[blueprints.post.steps]]\nname = \"Write\"\n",
    );
    let mut saved = serde_json::to_value(BoardState::default()).unwrap();
    saved["command_approvals"] = serde_json::json!([{ "blueprint": "post", "phase": "Delivery", "command": "./publish.sh", "at": 1 }]);
    *fakes.store.saved.lock().unwrap() = serde_json::from_value(saved).unwrap();
    fakes.agent.scripted.lock().unwrap().push(factory_board_engine::fakes::ScriptedRun::clean("s", &["Wrote"], 0.1, 1));
    let mut engine = Engine::new(fakes.ports(1)).unwrap();
    engine.dispatch(Command::ConnectFolder { folder: "/notes".into() }).unwrap();
    engine.dispatch(Command::CaptureIdea { title: "Launch post".into() }).unwrap();
    let card = engine.state().cards[0].id;
    engine.dispatch(Command::TakeOn { card }).unwrap();
    engine.dispatch(Command::StartRun { card, repo: "/notes".into(), prompt: None }).unwrap();
    assert_eq!(engine.state().cards[0].phase.as_str(), "Review");

    engine.dispatch(Command::MoveCard { card, to: Phase::done(), by: Mover::Founder }).unwrap();

    assert!(engine.state().cards[0].phase.is_done());
    assert!(!fakes.worktrees.commands().iter().any(|c| c.contains("publish.sh")));
    assert!(engine.timeline(card).iter().any(|e| e.text.contains("Run them yourself: ./publish.sh")), "{:?}", engine.timeline(card));
}
