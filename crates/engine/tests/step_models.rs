//! A step names its own agent and model, and so may a Blueprint's checks.

use factory_board_engine::blueprint::AgentPick;
use factory_board_engine::fakes::Fakes;
use factory_board_engine::{blueprint, BoardState, Card, Command, Engine, Phase, Status};

const REPO: &str = "/repo";
const FILE: &str = r#"version = 2

[blueprints.software]
deliver = "pull request"

[[blueprints.software.steps]]
name = "Plan"
provider = "claude"
model = "opus"
approve = true

[[blueprints.software.steps]]
name = "Build"
model = "sonnet"
"#;

fn board(file: &str) -> (Fakes, Engine) {
    let fakes = Fakes::new();
    fakes.repo.put("blueprint.toml", file);
    fakes.repo.put("factory.toml", "[repo]\nbase_branch = \"main\"\n\n[agent]\nmodel = \"haiku\"\n");
    let card = Card { id: 1, title: "Add export".into(), phase: Phase::new("Plan"), waiting: false, status: Status::Idle, created_at: 0, origin: Default::default(), kind: Default::default() };
    *fakes.store.saved.lock().unwrap() = BoardState { cards: vec![card], version: factory_board_engine::BOARD_VERSION, ..Default::default() };
    let engine = Engine::new(fakes.ports(100)).unwrap();
    (fakes, engine)
}

#[test]
fn each_step_runs_on_its_own_model() {
    let (fakes, mut engine) = board(FILE);
    engine.dispatch(Command::PlanCard { card: 1, repo: REPO.into() }).unwrap();
    assert_eq!(fakes.agent.requests.lock().unwrap().last().unwrap().model.as_deref(), Some("opus"));
    // The card's page says which Blueprint it is placed in.
    assert_eq!(engine.card_page(1).unwrap().blueprint.as_deref(), Some("software"));
}

#[test]
fn a_provider_the_board_cannot_run_is_refused() {
    let (_, engine) = board(&FILE.replace("\"claude\"", "\"other\""));
    let why = engine.project_blueprints(REPO).unwrap_err().to_string();
    assert!(why.contains("cannot run an agent called \"other\""), "{why}");
}

#[test]
fn the_checks_pick_is_written_read_and_removed() {
    let (_, engine) = board(FILE);
    let pick = AgentPick { provider: Some("claude".into()), model: Some("haiku".into()) };
    let with = engine.checks_change(REPO, "software", &pick).unwrap().after;
    assert_eq!(blueprint::parse(&with).unwrap().blueprints["software"].checker, Some(pick));
    let (_, engine) = board(&with);
    let without = engine.checks_change(REPO, "software", &AgentPick::default()).unwrap().after;
    assert_eq!(blueprint::parse(&without).unwrap().blueprints["software"].checker, None);
}
