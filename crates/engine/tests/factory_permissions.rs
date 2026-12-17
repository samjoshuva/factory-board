//! The Orchestrator's permissions (ready label, build as written, open the draft pull request)
//! come from the Factory file, `.factory/factory.toml`; a board with no Factory file keeps
//! reading them from its Codebase file. Through the engine interface, with the fakes.

use factory_board_engine::fakes::{Attempt, Fakes, ScriptedRun};
use factory_board_engine::{Card, CardKind, Command, Engine, Event, Phase, Plan, PlanState, ProofKind, Status};
use serde_json::json;

const BODY: &str = "Export the board.\n\n## Acceptance criteria\n\n1. Export writes a file\n";
const CODEBASE: &str = "[repo]\nbase_branch = \"main\"\n\n[[checks]]\nname = \"build\"\ncommand = \"cargo build\"\n\n[limits]\nretries = 2\nconcurrency = 1\n";
const CODEBASE_LETS_IT: &str = "\n[autopilot]\nbuild_ready_issues = true\nopen_pull_request = true\n";
const FACTORY_LETS_IT: &str = "name = \"F\"\n\n[orchestrator]\nbuild_ready_issues = true\nready_label = \"go\"\nopen_pull_request = true\n";
const FACTORY_SAYS_NO: &str = "name = \"F\"\n\n[orchestrator]\nbuild_ready_issues = false\nopen_pull_request = false\n";

fn card(id: u64, phase: Phase, fakes: &Fakes) {
    let mut state = fakes.store.saved.lock().unwrap();
    state.cards.push(Card { id, title: format!("card {id}"), phase, waiting: false, status: Status::Idle, kind: CardKind::Ticket, created_at: 0, origin: Default::default() });
    state.github.issues.entry(id).or_default().body = BODY.into();
}

fn labelled(fakes: &Fakes, label: &str) {
    card(3, Phase::inbox(), fakes);
    fakes.store.saved.lock().unwrap().github.issue_labels.insert(3, vec![label.into()]);
}

fn engine_on(fakes: &Fakes, codebase: &str) -> Engine {
    fakes.repo.put("factory.toml", codebase);
    fakes.agent.reviewer_finds_nothing();
    let mut engine = Engine::new(fakes.ports(100)).unwrap();
    engine.dispatch(Command::SetOrchestrator { repo: "/repo".into(), enabled: true }).unwrap();
    engine
}

fn wake(engine: &mut Engine) -> Vec<Event> {
    let mut events = engine.dispatch(Command::WakeOrchestrator { repo: "/repo".into() }).unwrap();
    for _ in 0..12 {
        if !engine.orchestrator_wanted() {
            break;
        }
        events.extend(engine.dispatch(Command::WakeOrchestrator { repo: "/repo".into() }).unwrap());
    }
    events
}

fn start_it(fakes: &Fakes) {
    fakes.agent.scripted.lock().unwrap().push(ScriptedRun::attempting(
        "orch",
        vec![Attempt::board("start_worker", json!({"card": 3, "brief": "Build it as the issue says."}))],
    ));
    fakes.agent.scripted.lock().unwrap().push(ScriptedRun::clean("s3", &["Working"], 0.1, 2));
}

fn workers_run(fakes: &Fakes) -> usize {
    fakes.agent.requests.lock().unwrap().iter().filter(|r| r.card == 3).count()
}

#[test]
fn the_factory_file_lets_the_orchestrator_build_as_written_with_its_own_label() {
    let fakes = Fakes::new();
    labelled(&fakes, "Go");
    fakes.repo.put(".factory/factory.toml", FACTORY_LETS_IT);
    let mut engine = engine_on(&fakes, CODEBASE);
    start_it(&fakes);

    wake(&mut engine);

    assert_eq!(workers_run(&fakes), 1, "the Codebase file says nothing; the Factory file lets it");
    assert!(engine.timeline(3).iter().any(|e| e.text.contains("labelled go")));
}

#[test]
fn the_factory_file_wins_over_the_codebase_file() {
    let fakes = Fakes::new();
    labelled(&fakes, "ready-for-agent");
    fakes.repo.put(".factory/factory.toml", FACTORY_SAYS_NO);
    let mut engine = engine_on(&fakes, &format!("{CODEBASE}{CODEBASE_LETS_IT}"));
    start_it(&fakes);

    wake(&mut engine);

    assert_eq!(workers_run(&fakes), 0);
}

#[test]
fn an_old_board_with_no_factory_file_reads_its_permissions_from_the_codebase_file() {
    let fakes = Fakes::new();
    labelled(&fakes, "ready-for-agent");
    let mut engine = engine_on(&fakes, &format!("{CODEBASE}{CODEBASE_LETS_IT}"));
    start_it(&fakes);

    wake(&mut engine);

    assert_eq!(workers_run(&fakes), 1);
}

#[test]
fn a_factory_file_without_an_orchestrator_section_leaves_the_codebase_file_in_charge() {
    let fakes = Fakes::new();
    labelled(&fakes, "ready-for-agent");
    fakes.repo.put(".factory/factory.toml", "name = \"F\"\n");
    let mut engine = engine_on(&fakes, &format!("{CODEBASE}{CODEBASE_LETS_IT}"));
    start_it(&fakes);

    wake(&mut engine);

    assert_eq!(workers_run(&fakes), 1);
}

#[test]
fn a_factory_file_that_cannot_be_read_lets_the_orchestrator_do_nothing_on_its_own() {
    let fakes = Fakes::new();
    labelled(&fakes, "ready-for-agent");
    fakes.repo.put(".factory/factory.toml", "name = \"F\"\n[orchestrator]\nbuild_ready_issues = yes\n");
    let mut engine = engine_on(&fakes, &format!("{CODEBASE}{CODEBASE_LETS_IT}"));
    start_it(&fakes);

    wake(&mut engine);

    assert_eq!(workers_run(&fakes), 0);
}

#[test]
fn the_factory_file_decides_whether_the_orchestrator_may_open_the_pull_request() {
    for (file, opened) in [(FACTORY_LETS_IT, 1), (FACTORY_SAYS_NO, 0)] {
        let fakes = Fakes::new();
        card(7, Phase::new("Building"), &fakes);
        {
            let mut state = fakes.store.saved.lock().unwrap();
            state.cards[0].waiting = true;
            state.plans.insert(
                7,
                Plan {
                    summary: "Write the export module".into(),
                    proof_kinds: vec![ProofKind::None],
                    criteria: Default::default(),
                    split: Default::default(),
                    pr_group: vec![],
                    state: PlanState::Approved,
                    notes: vec![],
                    approved_at: Some(1),
                },
            );
            state.waiting_order.push(7);
        }
        fakes.repo.put(".factory/factory.toml", file);
        let mut engine = engine_on(&fakes, &format!("{CODEBASE}{CODEBASE_LETS_IT}"));
        let orch = |calls: Vec<Attempt>| fakes.agent.scripted.lock().unwrap().push(ScriptedRun::attempting("orch", calls));
        let tool = |t: &str| Attempt::board(t, json!({"card": 7}));
        orch(vec![Attempt::board("start_worker", json!({"card": 7, "brief": "Add the export."}))]);
        fakes.agent.scripted.lock().unwrap().push(ScriptedRun::clean("s1", &["Working"], 0.1, 2));
        orch(vec![Attempt::board("read_board", json!({})), tool("run_proving")]);
        orch(vec![tool("open_pull_request")]);

        wake(&mut engine);

        assert_eq!(fakes.github.pull_requests().len(), opened, "{file}");
    }
}
