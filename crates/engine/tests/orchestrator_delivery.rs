//! The Orchestrator in place of Autopilot's fixed list: it drafts plans for Tickets that have none,
//! opens the draft pull request only where the project file lets it, builds ready-for-agent
//! issues as written when the project file says so, and never decides what is a person's.
//! Through the engine interface, with fakes.

use factory_board_engine::fakes::{Attempt, Fakes, ScriptedRun};
use factory_board_engine::{
    Actor, Card, CardKind, Command, Engine, Event, IssueState, Phase, Plan, PlanDraft, PlanState, ProofKind, Status,
    TimelineKind,
};
use serde_json::json;

const BODY: &str = "Export the board.\n\n## Acceptance criteria\n\n1. Export writes a file\n";
const NO_CRITERIA: &str = "Export the board.\n";
const OPEN_PR: &str = "\n[autopilot]\nopen_pull_request = true\n";
const BUILD_READY: &str = "\n[autopilot]\nbuild_ready_issues = true\n";

fn toml(concurrency: u32, extra: &str) -> String {
    format!(
        "[repo]\nbase_branch = \"main\"\n\n[[checks]]\nname = \"build\"\ncommand = \"cargo build\"\n\n[limits]\nretries = 2\nconcurrency = {concurrency}\n{extra}"
    )
}

fn card(id: u64, phase: Phase, kind: CardKind, body: &str, fakes: &Fakes) {
    let waiting = phase == "Ready";
    let phase = if waiting { Phase::new("Building") } else { phase };
    let mut state = fakes.store.saved.lock().unwrap();
    state.cards.push(Card { id, title: format!("card {id}"), phase, waiting, status: Status::Idle, kind, created_at: 0 });
    state.github.issues.entry(id).or_default().body = body.into();
}

fn ready_card(fakes: &Fakes, id: u64) {
    card(id, Phase::new("Ready"), CardKind::Ticket, BODY, fakes);
    let mut state = fakes.store.saved.lock().unwrap();
    state.plans.insert(
        id,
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
    state.waiting_order.push(id);
}

fn engine_on(fakes: &Fakes, file: &str) -> Engine {
    fakes.repo.put("factory.toml", file);
    let mut engine = Engine::new(fakes.ports(100)).unwrap();
    engine.dispatch(Command::SetOrchestrator { repo: "/repo".into(), enabled: true }).unwrap();
    engine
}

fn orch(fakes: &Fakes, calls: Vec<Attempt>) {
    fakes.agent.scripted.lock().unwrap().push(ScriptedRun::attempting("orch", calls));
}

fn worker(fakes: &Fakes, session: &str) {
    fakes.agent.scripted.lock().unwrap().push(ScriptedRun::clean(session, &["Working"], 0.1, 2));
}

fn plan_run(fakes: &Fakes, session: &str) {
    let draft = PlanDraft { summary: "Add export".into(), proof_kinds: vec![ProofKind::None], pr_group: vec![], ..Default::default() };
    fakes.agent.scripted.lock().unwrap().push(ScriptedRun::planning(session, draft));
}

fn start(card: u64) -> Attempt {
    Attempt::board("start_worker", json!({"card": card, "brief": "Add the export first."}))
}

fn call(tool: &str, card: u64) -> Attempt {
    Attempt::board(tool, json!({ "card": card }))
}

fn read_board() -> Attempt {
    Attempt::board("read_board", json!({}))
}

/// Wake it once, then for as long as what its work finished wants another turn (what the shell does).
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

fn at(engine: &Engine, id: u64) -> (Phase, Status) {
    let c = engine.state().cards.iter().find(|c| c.id == id).unwrap();
    (c.phase.clone(), c.status)
}

fn runs_of(fakes: &Fakes, card: u64) -> usize {
    fakes.agent.requests.lock().unwrap().iter().filter(|r| r.card == card).count()
}

fn refusals(engine: &Engine, card: u64, tool: &str) -> Vec<String> {
    engine
        .timeline(card)
        .iter()
        .filter(|e| matches!(&e.kind, TimelineKind::ToolRefused { by: Actor::Orchestrator, tool: t } if t == tool))
        .map(|e| e.text.clone())
        .collect()
}

#[test]
fn it_is_off_by_default_and_a_wake_then_does_nothing() {
    let fakes = Fakes::new();
    fakes.repo.put("factory.toml", &toml(1, ""));
    ready_card(&fakes, 1);
    let mut engine = Engine::new(fakes.ports(100)).unwrap();

    assert!(engine.dispatch(Command::WakeOrchestrator { repo: "/repo".into() }).is_err());

    assert_eq!(at(&engine, 1), (Phase::new("Building"), Status::Idle));
    assert!(fakes.agent.requests.lock().unwrap().is_empty());
    assert!(!engine.state().orchestrator.enabled);
}

#[test]
fn turning_it_off_stops_work_it_had_asked_for_at_once() {
    let fakes = Fakes::new();
    ready_card(&fakes, 1);
    let mut engine = engine_on(&fakes, &toml(1, ""));
    orch(&fakes, vec![start(1)]);
    let turn = engine.prepare_turn("/repo").unwrap();
    let report = turn.execute(&mut |_| {}, &mut |c| engine.dispatch(c).unwrap());
    engine.finish_turn(report).unwrap();

    engine.dispatch(Command::SetOrchestrator { repo: "/repo".into(), enabled: false }).unwrap();

    assert!(engine.take_workers().is_empty(), "the Worker it asked for never starts");
    assert_eq!(runs_of(&fakes, 1), 0);
    assert_eq!(at(&engine, 1), (Phase::new("Building"), Status::Idle));
}

#[test]
fn it_drafts_plans_for_tickets_without_one_and_leaves_the_approval_to_the_founder() {
    let fakes = Fakes::new();
    card(1, Phase::new("Planning"), CardKind::Ticket, BODY, &fakes);
    card(2, Phase::inbox(), CardKind::Ticket, BODY, &fakes);
    let mut engine = engine_on(&fakes, &toml(2, ""));
    orch(&fakes, vec![read_board(), call("draft_plan", 1), call("draft_plan", 2)]);
    plan_run(&fakes, "p1");
    plan_run(&fakes, "p2");

    wake(&mut engine);

    for id in [1, 2] {
        assert_eq!(at(&engine, id), (Phase::new("Planning"), Status::NeedsYou), "card {id} waits for the founder");
        assert_eq!(engine.state().plans[&id].state, PlanState::Proposed, "never approved by the Orchestrator");
        assert_eq!(runs_of(&fakes, id), 1);
    }
    assert!(engine.timeline(2).iter().any(|e| e.text.contains("Planning")), "the move out of Inbox is on its timeline");
    assert!(engine.morning_review().needs_you.iter().any(|c| c.id == 1));
}

#[test]
fn it_never_promotes_an_idea_nor_plans_what_is_planned_or_closed() {
    let fakes = Fakes::new();
    card(1, Phase::inbox(), CardKind::Idea, BODY, &fakes);
    card(2, Phase::new("Planning"), CardKind::Ticket, BODY, &fakes);
    card(3, Phase::new("Planning"), CardKind::Ticket, BODY, &fakes);
    fakes.store.saved.lock().unwrap().github.issue_states.insert(3, IssueState::Closed);
    let mut engine = engine_on(&fakes, &toml(2, ""));
    // Card 2 gets a plan; asking again, or for the Idea or the closed one, is refused.
    orch(&fakes, vec![call("draft_plan", 1), call("draft_plan", 2), call("draft_plan", 2), call("draft_plan", 3)]);
    plan_run(&fakes, "p2");

    wake(&mut engine);

    let idea = engine.state().cards.iter().find(|c| c.id == 1).unwrap();
    assert_eq!((idea.kind, idea.phase.clone()), (CardKind::Idea, Phase::inbox()), "still an Idea in Inbox");
    assert!(refusals(&engine, 1, "draft_plan")[0].contains("Idea"), "{:?}", refusals(&engine, 1, "draft_plan"));
    assert_eq!(refusals(&engine, 2, "draft_plan").len(), 1, "the second request");
    assert!(!refusals(&engine, 3, "draft_plan").is_empty());
    assert_eq!(runs_of(&fakes, 1) + runs_of(&fakes, 3), 0);
    assert_eq!(runs_of(&fakes, 2), 1);
}

/// Start the Worker, prove its build, and give the Orchestrator what it asks for once Proving ended.
fn delivered(fakes: &Fakes, engine: &mut Engine, last: Vec<Attempt>) {
    orch(fakes, vec![start(7)]);
    worker(fakes, "s1");
    orch(fakes, vec![read_board(), call("run_proving", 7)]);
    orch(fakes, last);
    wake(engine);
}

#[test]
fn without_the_projects_say_so_a_passed_proving_waits_ready_to_send_to_review() {
    let fakes = Fakes::new();
    ready_card(&fakes, 7);
    let mut engine = engine_on(&fakes, &toml(1, ""));

    delivered(&fakes, &mut engine, vec![read_board(), call("open_pull_request", 7)]);

    assert_eq!(at(&engine, 7), (Phase::new("Proving"), Status::NeedsYou));
    assert!(fakes.github.pull_requests().is_empty(), "no pull request without the project's setting");
    assert!(engine.timeline(7).iter().any(|e| e.text.contains("ready to send to review")));
    assert!(!refusals(&engine, 7, "open_pull_request").is_empty());
    assert!(engine.timeline(7).iter().all(|e| e.kind != TimelineKind::UnprovedApproved));
}

#[test]
fn where_the_project_allows_it_it_opens_the_draft_pull_request_and_leaves_the_merge() {
    let fakes = Fakes::new();
    ready_card(&fakes, 7);
    let mut engine = engine_on(&fakes, &toml(1, OPEN_PR));

    delivered(&fakes, &mut engine, vec![call("open_pull_request", 7)]);

    let prs = fakes.github.pull_requests();
    assert_eq!(prs.len(), 1);
    assert!(prs[0].draft, "the board always opens it as a draft");
    assert_eq!(at(&engine, 7), (Phase::new("Review"), Status::Idle));
    // Nothing was approved for the founder: the criterion stays unproved and is named.
    assert!(engine.timeline(7).iter().all(|e| e.kind != TimelineKind::UnprovedApproved));
    assert!(engine.timeline(7).iter().any(|e| e.text.contains("Criteria 1 are not proved")));
    let review = engine.state().cards.iter().find(|c| c.kind == CardKind::Review).unwrap();
    assert_eq!((review.phase.clone(), review.status), (Phase::new("Review"), Status::Idle), "merging stays the founder's");
}

#[test]
fn it_opens_one_pull_request_only() {
    let fakes = Fakes::new();
    ready_card(&fakes, 7);
    let mut engine = engine_on(&fakes, &toml(1, OPEN_PR));
    delivered(&fakes, &mut engine, vec![call("open_pull_request", 7)]);

    orch(&fakes, vec![call("open_pull_request", 7)]);
    engine.dispatch(Command::WakeOrchestrator { repo: "/repo".into() }).unwrap();

    assert_eq!(fakes.github.pull_requests().len(), 1);
    assert!(!refusals(&engine, 7, "open_pull_request").is_empty());
}

#[test]
fn a_card_the_founder_moves_back_is_reworked_by_the_same_worker_before_it_moves_on() {
    let fakes = Fakes::new();
    ready_card(&fakes, 7);
    let mut engine = engine_on(&fakes, &toml(1, ""));
    delivered(&fakes, &mut engine, vec![read_board()]);
    assert_eq!(at(&engine, 7), (Phase::new("Proving"), Status::NeedsYou));

    engine
        .dispatch(Command::MoveCard { card: 7, to: Phase::new("Building"), by: factory_board_engine::Mover::Founder })
        .unwrap();
    assert!(engine.orchestrator_wanted(), "the founder's move wakes it");
    orch(&fakes, vec![Attempt::board("resume_worker", json!({"card": 7, "feedback": "Handle the empty board too."}))]);
    worker(&fakes, "s1");
    orch(&fakes, vec![read_board()]);
    wake(&mut engine);

    let requests: Vec<_> = fakes.agent.requests.lock().unwrap().iter().filter(|r| r.card == 7).cloned().collect();
    assert_eq!(requests.len(), 2);
    assert_eq!(requests[1].resume_session.as_deref(), Some("s1"));
    assert!(requests[1].prompt.contains("Handle the empty board too."));
}

fn ready_issue(fakes: &Fakes, id: u64, body: &str) {
    ready_issue_of(fakes, id, body, CardKind::Ticket);
}

fn ready_issue_of(fakes: &Fakes, id: u64, body: &str, kind: CardKind) {
    card(id, Phase::inbox(), kind, body, fakes);
    fakes.store.saved.lock().unwrap().github.issue_labels.insert(id, vec!["ready-for-agent".into()]);
}

#[test]
fn a_ready_for_agent_issue_is_built_as_written_when_the_project_file_says_so() {
    let fakes = Fakes::new();
    ready_issue(&fakes, 3, BODY);
    let mut engine = engine_on(&fakes, &toml(1, &format!("{BUILD_READY}open_pull_request = true\n")));
    orch(&fakes, vec![Attempt::board("start_worker", json!({"card": 3, "brief": "Build it as the issue says."}))]);
    worker(&fakes, "s3");
    orch(&fakes, vec![call("run_proving", 3)]);
    orch(&fakes, vec![call("open_pull_request", 3)]);

    wake(&mut engine);

    assert_eq!(fakes.github.pull_requests().len(), 1);
    assert_eq!(at(&engine, 3), (Phase::new("Review"), Status::Idle));
    assert!(engine.timeline(3).iter().any(|e| e.text.contains("ready-for-agent")));
}

#[test]
fn an_idea_is_never_started_as_written_even_when_labelled_ready() {
    let fakes = Fakes::new();
    ready_issue_of(&fakes, 3, BODY, CardKind::Idea);
    let mut engine = engine_on(&fakes, &toml(1, BUILD_READY));
    orch(&fakes, vec![Attempt::board("start_worker", json!({"card": 3, "brief": "Build it."}))]);

    wake(&mut engine);

    assert_eq!((at(&engine, 3), runs_of(&fakes, 3)), ((Phase::inbox(), Status::Idle), 0));
    assert!(!refusals(&engine, 3, "start_worker").is_empty());
}

#[test]
fn a_ready_issue_is_left_alone_unless_the_project_file_says_so_or_it_has_criteria() {
    for (extra, body) in [("", BODY), (BUILD_READY, NO_CRITERIA)] {
        let fakes = Fakes::new();
        ready_issue(&fakes, 3, body);
        let mut engine = engine_on(&fakes, &toml(1, extra));
        orch(&fakes, vec![Attempt::board("start_worker", json!({"card": 3, "brief": "Build it."}))]);

        wake(&mut engine);

        assert_eq!(at(&engine, 3), (Phase::inbox(), Status::Idle));
        assert_eq!(runs_of(&fakes, 3), 0);
        assert!(!refusals(&engine, 3, "start_worker").is_empty());
    }
}

#[test]
fn a_run_with_nothing_to_check_waits_for_the_founder_without_a_retry() {
    let fakes = Fakes::new();
    ready_card(&fakes, 1);
    let no_checks = toml(1, "").replace("[[checks]]\nname = \"build\"\ncommand = \"cargo build\"\n", "");
    let mut engine = engine_on(&fakes, &no_checks);
    orch(&fakes, vec![start(1)]);
    fakes.agent.scripted.lock().unwrap().push(ScriptedRun::attempting("s1", vec![]));
    orch(&fakes, vec![call("run_proving", 1)]);
    orch(&fakes, vec![read_board()]);

    wake(&mut engine);

    assert_eq!(at(&engine, 1), (Phase::new("Proving"), Status::NeedsYou));
    assert!(engine.state().proving[&1].stopped.clone().unwrap().contains("add a [[checks]] entry"));
    assert_eq!(runs_of(&fakes, 1), 1, "no retry");
}

#[test]
fn checks_inherit_only_listed_variables_and_run_sandboxed_unless_named() {
    let fakes = Fakes::new();
    ready_card(&fakes, 1);
    let file = toml(1, "")
        + "[[checks]]\nname = \"image\"\ncommand = \"docker build .\"\n\n[sandbox]\ndomains = [\"index.crates.io\"]\nunsandboxed = [\"docker build .\"]\n\n[agent]\nagent = \"claude\"\nallowed_env = [\"DATABASE_URL\", \"GH_TOKEN\", \"ANTHROPIC_API_KEY\"]\n";
    let mut engine = engine_on(&fakes, &file);
    orch(&fakes, vec![start(1)]);
    fakes.agent.scripted.lock().unwrap().push(ScriptedRun::attempting("s1", vec![]));
    orch(&fakes, vec![call("run_proving", 1)]);
    orch(&fakes, vec![read_board()]);

    wake(&mut engine);

    let inherits = fakes.worktrees.command_inherits();
    let (_, names) = inherits.iter().find(|(command, _)| command == "cargo build").expect("the check ran");
    for name in ["PATH", "HOME", "DATABASE_URL"] {
        assert!(names.iter().any(|n| n == name), "{name} missing from {names:?}");
    }
    for name in ["GH_TOKEN", "GITHUB_TOKEN", "ANTHROPIC_API_KEY"] {
        assert!(!names.iter().any(|n| n == name), "{name} in {names:?}");
    }
    let ran = fakes.worktrees.command_sandboxes();
    let of = |command: &str| ran.iter().find(|(c, _)| c == command).expect(command).1.clone();
    assert_eq!(of("cargo build").expect("sandboxed").domains, ["index.crates.io"]);
    assert!(of("docker build .").is_none());
}
