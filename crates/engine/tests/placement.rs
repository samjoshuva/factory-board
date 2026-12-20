//! Every card records its Blueprint and its phase in it, by name and step type.

use factory_board_engine::fakes::{Fakes, ScriptedRun};
use factory_board_engine::blueprint::{StepType, DEFAULT_BLUEPRINT};
use factory_board_engine::{
    BoardState, Command, CriterionPlan, Engine, Event, Mover, Phase, PlanDraft, ProofKind,
};

const FACTORY_TOML: &str = r#"
[repo]
base_branch = "main"

[[checks]]
name = "tests"
command = "cargo test"

[limits]
cost_usd_per_card = 5.0
"#;

const REPO: &str = "/repo";

fn connected() -> (Fakes, Engine) {
    let fakes = Fakes::new();
    fakes.repo.put("factory.toml", FACTORY_TOML);
    fakes.agent.reviewer_finds_nothing();
    let mut engine = Engine::new(fakes.ports(100)).unwrap();
    engine.dispatch(Command::ConnectRepo { repo: "me/app".into() }).unwrap();
    (fakes, engine)
}

/// Where card `id` stands: (blueprint, phase name, step type, waiting).
fn at(engine: &Engine, id: u64) -> (String, String, Option<StepType>, bool) {
    let p = engine.placement(id).unwrap_or_else(|| panic!("card #{id} has no placement"));
    (p.blueprint, p.phase, p.step, p.waiting)
}

fn now(engine: &Engine, id: u64) -> (String, Option<StepType>, bool) {
    let (_, phase, step, waiting) = at(engine, id);
    (phase, step, waiting)
}

fn imported(fakes: &Fakes, engine: &mut Engine, labels: &[&str]) -> u64 {
    let n = fakes.github.file_issue("Export", "Export the board.\n\n## Acceptance criteria\n\n1. Writes a file\n", labels);
    engine.dispatch(Command::Sync).unwrap();
    n
}

#[test]
fn a_new_card_follows_the_default_blueprint_when_the_project_has_no_file() {
    let (fakes, mut engine) = connected();
    let n = imported(&fakes, &mut engine, &["inbox"]);
    assert_eq!(at(&engine, n), ("software".into(), "Inbox".into(), None, false));
}

#[test]
fn a_card_follows_the_blueprint_its_labels_pick() {
    let (fakes, mut engine) = connected();
    let hotfix = DEFAULT_BLUEPRINT.split("[blueprints.software]").nth(1).unwrap().replace("blueprints.software", "blueprints.hotfix");
    fakes.repo.put("blueprint.toml", &format!("{DEFAULT_BLUEPRINT}\n[blueprints.hotfix]\nlabels = [\"hotfix\"]\n{hotfix}"));
    let plain = imported(&fakes, &mut engine, &["inbox"]);
    let urgent = imported(&fakes, &mut engine, &["inbox", "hotfix"]);
    assert_eq!(at(&engine, plain).0, "software");
    assert_eq!(at(&engine, urgent).0, "hotfix");
}

#[test]
fn a_card_captured_before_a_repo_is_connected_has_a_placement() {
    let fakes = Fakes::new();
    let mut engine = Engine::new(fakes.ports(100)).unwrap();
    engine.dispatch(Command::CaptureIdea { title: "Loose thought".into() }).unwrap();
    let id = engine.state().cards[0].id;
    assert_eq!(at(&engine, id), ("software".into(), "Inbox".into(), None, false));
}

#[test]
fn the_phase_follows_the_card_through_every_move() {
    let (fakes, mut engine) = connected();
    let n = imported(&fakes, &mut engine, &["inbox"]);
    engine.dispatch(Command::PromoteToTicket { card: n, criteria: vec![] }).unwrap();
    assert_eq!(now(&engine, n), ("Planning".into(), Some(StepType::Agent), false));

    fakes.agent.scripted.lock().unwrap().push(ScriptedRun::planning(
        "plan",
        PlanDraft {
            summary: "Write it".into(),
            criteria: vec![CriterionPlan { number: 1, proof: ProofKind::None, recipe: None, page: None }],
            ..Default::default()
        },
    ));
    engine.dispatch(Command::PlanCard { card: n, repo: REPO.into() }).unwrap();
    engine.dispatch(Command::ApprovePlan { card: n }).unwrap();
    // Ready is a card waiting to build.
    assert_eq!(now(&engine, n), ("Building".into(), Some(StepType::Agent), true));

    fakes.agent.scripted.lock().unwrap().push(ScriptedRun::clean("build", &["Built"], 0.1, 3));
    engine.dispatch(Command::StartRun { card: n, repo: REPO.into(), prompt: None }).unwrap();
    engine.dispatch(Command::MoveCard { card: n, to: Phase::new("Proving"), by: Mover::Agent }).unwrap();
    assert_eq!(now(&engine, n), ("Proving".into(), Some(StepType::Checks), false));

    // A failed proof sends it back to building.
    fakes.worktrees.script_check("cargo test", false, "FAILED");
    engine.dispatch(Command::RunProving { card: n, repo: REPO.into() }).unwrap();
    assert_eq!(engine.state().cards[0].phase, Phase::new("Building"));
    assert_eq!(now(&engine, n), ("Building".into(), Some(StepType::Agent), false));

    engine.dispatch(Command::MoveCard { card: n, to: Phase::new("Proving"), by: Mover::Agent }).unwrap();
    fakes.worktrees.script_check("cargo test", true, "ok");
    engine.dispatch(Command::RunProving { card: n, repo: REPO.into() }).unwrap();
    engine.dispatch(Command::SendToReview { card: n, approve_unproved: true }).unwrap();
    assert_eq!(now(&engine, n), ("Review".into(), Some(StepType::Approval), false));

    let events = engine.dispatch(Command::OpenPullRequest { card: n, repo: REPO.into() }).unwrap();
    let review = events
        .iter()
        .find_map(|e| match e {
            Event::PullRequestOpened { review, .. } => Some(*review),
            _ => None,
        })
        .unwrap();
    assert_eq!(now(&engine, review).0, "Review");
    engine.dispatch(Command::MergePullRequest { card: review, repo: REPO.into() }).unwrap();
    assert_eq!(now(&engine, n), ("Done".into(), None, false));
    assert_eq!(now(&engine, review).0, "Done");
}

/// A board file written before cards recorded a Blueprint: no version, no placements.
fn old_board(phases: &[(u64, &str)]) -> BoardState {
    let cards: Vec<String> = phases
        .iter()
        .map(|(id, p)| format!(r#"{{"id":{id},"title":"Card {id}","phase":"{p}","created_at":0}}"#))
        .collect();
    serde_json::from_str(&format!(r#"{{"cards":[{}]}}"#, cards.join(","))).unwrap()
}

#[test]
fn a_board_saved_before_this_change_loads_with_every_card_in_the_matching_phase() {
    let fakes = Fakes::new();
    *fakes.store.saved.lock().unwrap() = old_board(&[
        (1, "inbox"),
        (2, "planning"),
        (3, "ready"),
        (4, "building"),
        (5, "proving"),
        (6, "review"),
        (7, "shipped"),
    ]);
    let engine = Engine::new(fakes.ports(100)).unwrap();
    assert_eq!(engine.state().cards.len(), 7, "nothing is lost");
    assert_eq!(now(&engine, 1), ("Inbox".into(), None, false));
    assert_eq!(now(&engine, 2), ("Planning".into(), Some(StepType::Agent), false));
    assert_eq!(now(&engine, 3), ("Building".into(), Some(StepType::Agent), true));
    assert_eq!(now(&engine, 4), ("Building".into(), Some(StepType::Agent), false));
    assert_eq!(now(&engine, 5), ("Proving".into(), Some(StepType::Checks), false));
    assert_eq!(now(&engine, 6), ("Review".into(), Some(StepType::Approval), false));
    assert_eq!(now(&engine, 7), ("Done".into(), None, false));
    assert!((1..=7).all(|id| at(&engine, id).0 == "software"));
    // The kanban shows what it showed before.
    let counts: Vec<usize> = engine.kanban().columns.iter().map(|c| c.cards.len()).collect();
    assert_eq!(counts, vec![1, 1, 2, 1, 1, 0, 1], "Ready cards wait inside Building: {counts:?}");
}

#[test]
fn an_old_board_is_saved_in_the_new_format_on_the_next_change() {
    let fakes = Fakes::new();
    *fakes.store.saved.lock().unwrap() = old_board(&[(1, "ready")]);
    let mut engine = Engine::new(fakes.ports(100)).unwrap();
    engine.dispatch(Command::MoveCard { card: 1, to: Phase::new("Building"), by: Mover::Founder }).unwrap();
    let saved = fakes.store.saved.lock().unwrap().clone();
    assert!(saved.version >= 1);
    assert_eq!(saved.placements[&1].phase, "Building");
    assert!(!saved.placements[&1].waiting);
}

/// A board file as version 1 wrote it: the phase is one of seven fixed words, and the card's Blueprint
/// and phase name sit beside it in a placement.
const BOARD_V1: &str = r#"{
  "version": 1,
  "cards": [
    {"id": 1, "title": "Queued", "phase": "ready", "created_at": 0},
    {"id": 2, "title": "Building", "phase": "building", "created_at": 0},
    {"id": 3, "title": "Shipped", "phase": "shipped", "created_at": 0}
  ],
  "placements": {
    "1": {"blueprint": "software", "phase": "Make", "step": "agent", "waiting": true},
    "2": {"blueprint": "software", "phase": "Make", "step": "agent", "waiting": false},
    "3": {"blueprint": "software", "phase": "Done", "step": null, "waiting": false}
  },
  "timelines": {
    "1": [{"at": 5, "kind": {"type": "moved", "from": "planning", "to": "ready", "by": "founder"}, "text": "Moved from Planning to Ready", "delivered": false}]
  },
  "ready_order": [1]
}"#;

#[test]
fn a_board_saved_with_the_fixed_phases_and_placements_is_read_by_name() {
    let fakes = Fakes::new();
    *fakes.store.saved.lock().unwrap() = serde_json::from_str(BOARD_V1).unwrap();
    let engine = Engine::new(fakes.ports(100)).unwrap();

    let by = |id: u64| {
        let c = engine.state().cards.iter().find(|c| c.id == id).unwrap();
        (c.phase.to_string(), c.waiting)
    };
    assert_eq!(by(1), ("Make".into(), true));
    assert_eq!(by(2), ("Make".into(), false));
    assert_eq!(by(3), ("Done".into(), false));
    assert_eq!(engine.state().waiting_order, vec![1], "the hand order of Ready is kept");
    // History is renamed too, so activity and retros read old moves by name (the built-in
    // Blueprint's, as this board has no file of its own).
    let moved = engine.timeline(1).iter().find_map(|e| match &e.kind {
        factory_board_engine::TimelineKind::Moved { from, to, .. } => Some((from.to_string(), to.to_string())),
        _ => None,
    });
    assert_eq!(moved, Some(("Planning".into(), "Building".into())));
    assert_eq!(engine.state().version, 2);
}

#[test]
fn an_old_board_keeps_working_after_it_is_loaded() {
    let fakes = Fakes::new();
    fakes.repo.put("factory.toml", FACTORY_TOML);
    *fakes.store.saved.lock().unwrap() = old_board(&[(1, "ready")]);
    let mut engine = Engine::new(fakes.ports(100)).unwrap();
    fakes.agent.scripted.lock().unwrap().push(ScriptedRun::clean("build", &["Built"], 0.1, 3));
    engine.dispatch(Command::StartRun { card: 1, repo: REPO.into(), prompt: None }).unwrap();
    assert_eq!(now(&engine, 1), ("Building".into(), Some(StepType::Agent), false));
}
