//! Every card records its Workflow and its phase in it, by name and step type.

use factory_board_engine::fakes::{Fakes, ScriptedRun};
use factory_board_engine::workflow::{StepType, DEFAULT_WORKFLOW};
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
    let mut engine = Engine::new(fakes.ports(100)).unwrap();
    engine.dispatch(Command::ConnectRepo { repo: "me/app".into() }).unwrap();
    (fakes, engine)
}

/// Where card `id` stands: (workflow, phase name, step type, waiting).
fn at(engine: &Engine, id: u64) -> (String, String, Option<StepType>, bool) {
    let p = engine.placement(id).unwrap_or_else(|| panic!("card #{id} has no placement"));
    (p.workflow, p.phase, p.step, p.waiting)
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
fn a_new_card_follows_the_default_workflow_when_the_project_has_no_file() {
    let (fakes, mut engine) = connected();
    let n = imported(&fakes, &mut engine, &["inbox"]);
    assert_eq!(at(&engine, n), ("software".into(), "Inbox".into(), None, false));
}

#[test]
fn a_card_follows_the_workflow_its_labels_pick() {
    let (fakes, mut engine) = connected();
    let hotfix = DEFAULT_WORKFLOW.split("[workflows.software]").nth(1).unwrap().replace("workflows.software", "workflows.hotfix");
    fakes.repo.put("workflow.toml", &format!("{DEFAULT_WORKFLOW}\n[workflows.hotfix]\nlabels = [\"hotfix\"]\n{hotfix}"));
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
            criteria: vec![CriterionPlan { number: 1, proof: ProofKind::None, recipe: None }],
            ..Default::default()
        },
    ));
    engine.dispatch(Command::PlanCard { card: n, repo: REPO.into() }).unwrap();
    engine.dispatch(Command::ApprovePlan { card: n }).unwrap();
    // Ready is a card waiting to build.
    assert_eq!(now(&engine, n), ("Building".into(), Some(StepType::Agent), true));

    fakes.agent.scripted.lock().unwrap().push(ScriptedRun::clean("build", &["Built"], 0.1, 3));
    engine.dispatch(Command::StartRun { card: n, repo: REPO.into(), prompt: None }).unwrap();
    engine.dispatch(Command::MoveCard { card: n, to: Phase::Proving, by: Mover::Agent }).unwrap();
    assert_eq!(now(&engine, n), ("Proving".into(), Some(StepType::Checks), false));

    // A failed proof sends it back to building.
    fakes.worktrees.script_check("cargo test", false, "FAILED");
    engine.dispatch(Command::RunProving { card: n, repo: REPO.into() }).unwrap();
    assert_eq!(engine.state().cards[0].phase, Phase::Building);
    assert_eq!(now(&engine, n), ("Building".into(), Some(StepType::Agent), false));

    engine.dispatch(Command::MoveCard { card: n, to: Phase::Proving, by: Mover::Agent }).unwrap();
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

/// A board file written before cards recorded a Workflow: no version, no placements.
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
    engine.dispatch(Command::MoveCard { card: 1, to: Phase::Building, by: Mover::Founder }).unwrap();
    let saved = fakes.store.saved.lock().unwrap().clone();
    assert!(saved.version >= 1);
    assert_eq!(saved.placements[&1].phase, "Building");
    assert!(!saved.placements[&1].waiting);
}
