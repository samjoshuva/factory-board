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
    state.cards.push(Card { id, title: format!("card {id}"), phase, waiting, status: Status::Idle, kind, created_at: 0, origin: Default::default() });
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
    fakes.agent.reviewer_finds_nothing();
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

fn take(to: &str) -> Attempt {
    Attempt::board("take_path", json!({"card": 7, "to": to, "reason": "The work is done."}))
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
    let turn = engine.start_turn("/repo").unwrap();
    let report = turn.execute(&mut |_| {}, &mut |c| engine.dispatch(c).unwrap());
    engine.finish_job_alone(&turn, report).unwrap();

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

    let requests: Vec<_> = fakes.agent.requests.lock().unwrap().iter().filter(|r| r.card == 7 && !r.prompt.starts_with("Review the change")).cloned().collect();
    assert_eq!(requests.len(), 2);
    assert_eq!(requests[1].resume_session.as_deref(), Some("s1"));
    assert!(requests[1].prompt.contains("Handle the empty board too."));
}

#[test]
fn the_push_and_the_gh_call_happen_between_prepare_and_finish_without_the_engine() {
    let fakes = Fakes::new();
    ready_card(&fakes, 7);
    let mut engine = engine_on(&fakes, &toml(1, OPEN_PR));
    delivered(&fakes, &mut engine, vec![read_board()]);
    assert_eq!(at(&engine, 7), (Phase::new("Proving"), Status::Idle));

    orch(&fakes, vec![call("open_pull_request", 7)]);
    let turn = engine.start_turn("/repo").unwrap();
    let report = turn.execute(&mut |_| {}, &mut |command| engine.dispatch(command).unwrap_or_default());
    engine.finish_job_alone(&turn, report).unwrap();
    let starts = engine.take_workers();
    assert_eq!(starts.len(), 1);

    // Preparing checks and writes the body; nothing is pushed and the board is untouched.
    let prepared = engine.job_for_worker(&starts[0]).unwrap();
    assert!(fakes.github.pushes().is_empty() && fakes.github.pull_requests().is_empty());
    assert_eq!(at(&engine, 7), (Phase::new("Proving"), Status::Idle));

    // Executing needs no engine: the push and the pull request are made, the board still is not.
    let report = prepared.execute(&mut |_| {}, &mut |_| vec![]);
    assert_eq!(fakes.github.pushes().len(), 1);
    assert_eq!(fakes.github.pull_requests().len(), 1);
    assert_eq!(at(&engine, 7), (Phase::new("Proving"), Status::Idle));
    assert!(engine.state().pull_requests.is_empty());

    engine.finish_job_alone(&prepared, report).unwrap();
    assert_eq!(at(&engine, 7), (Phase::new("Review"), Status::Idle));
    assert_eq!(engine.state().pull_requests.len(), 1);
}

#[test]
fn a_push_that_fails_leaves_the_card_in_proving_waiting_for_the_founder() {
    let fakes = Fakes::new();
    ready_card(&fakes, 7);
    let mut engine = engine_on(&fakes, &toml(1, OPEN_PR));
    delivered(&fakes, &mut engine, vec![read_board()]);
    fakes.github.fail_push(true);

    orch(&fakes, vec![call("open_pull_request", 7)]);
    wake(&mut engine);

    assert_eq!(at(&engine, 7), (Phase::new("Proving"), Status::NeedsYou));
    assert!(engine.timeline(7).iter().any(|e| e.text.contains("could not send the pull request")));
}

/// Open the pull request, then the founder asks for changes and the Worker reworks the Card; the
/// Orchestrator proves it again. Leaves the Card in Proving with Proving passed on the new build.
fn reworked(fakes: &Fakes, engine: &mut Engine) -> u64 {
    delivered(fakes, engine, vec![call("open_pull_request", 7)]);
    let review = engine.state().cards.iter().find(|c| c.kind == CardKind::Review).unwrap().id;
    engine.dispatch(Command::RequestChanges { card: review, note: "Add a header row.".into() }).unwrap();
    orch(fakes, vec![Attempt::board("resume_worker", json!({"card": 7, "feedback": "Add a header row."}))]);
    worker(fakes, "s1");
    orch(fakes, vec![read_board(), call("run_proving", 7)]);
    review
}

#[test]
fn after_a_rework_it_updates_the_open_pull_request_where_the_project_allows_it() {
    let fakes = Fakes::new();
    ready_card(&fakes, 7);
    let mut engine = engine_on(&fakes, &toml(1, OPEN_PR));
    let review = reworked(&fakes, &mut engine);
    orch(&fakes, vec![call("update_pull_request", 7)]);
    wake(&mut engine);

    assert_eq!(fakes.github.pull_requests().len(), 1);
    assert_eq!(fakes.github.pull_request(review).edits, 1);
    assert_eq!(fakes.github.pushes().len(), 2, "the rework is pushed again");
    assert_eq!(at(&engine, 7), (Phase::new("Review"), Status::Idle));
    assert!(engine.timeline(7).iter().any(|e| e.kind == TimelineKind::PullRequestUpdated));
    assert!(refusals(&engine, 7, "update_pull_request").is_empty());
    // It is not merged or approved for the founder.
    assert!(!fakes.github.pull_request(review).merged);
}

#[test]
fn it_does_not_update_a_pull_request_the_project_file_keeps_for_the_founder() {
    let fakes = Fakes::new();
    ready_card(&fakes, 7);
    let mut engine = engine_on(&fakes, &toml(1, OPEN_PR));
    let review = reworked(&fakes, &mut engine);
    // The founder takes the permission back before the Orchestrator acts.
    fakes.repo.put("factory.toml", &toml(1, ""));
    orch(&fakes, vec![call("update_pull_request", 7)]);
    wake(&mut engine);

    assert_eq!(fakes.github.pull_request(review).edits, 0);
    assert_eq!(at(&engine, 7).0, Phase::new("Proving"));
    assert!(!refusals(&engine, 7, "update_pull_request").is_empty());
}

#[test]
fn it_does_not_update_before_proving_passed_on_the_new_build() {
    let fakes = Fakes::new();
    ready_card(&fakes, 7);
    let mut engine = engine_on(&fakes, &toml(1, OPEN_PR));
    delivered(&fakes, &mut engine, vec![call("open_pull_request", 7)]);
    let review = engine.state().cards.iter().find(|c| c.kind == CardKind::Review).unwrap().id;
    engine.dispatch(Command::RequestChanges { card: review, note: "Add a header row.".into() }).unwrap();
    orch(&fakes, vec![call("update_pull_request", 7)]);
    engine.dispatch(Command::WakeOrchestrator { repo: "/repo".into() }).unwrap();

    assert_eq!(fakes.github.pull_request(review).edits, 0);
    assert!(!refusals(&engine, 7, "update_pull_request").is_empty());
}

const POLISH_FLOW: &str = r#"
version = 1
default = "software"

[blueprints.software]
agent = "claude"

[[blueprints.software.phases]]
name = "Building"
step = "agent"

[[blueprints.software.phases]]
name = "Proving"
step = "checks"
project_checks = true
on_fail = { back_to = "Building" }

[[blueprints.software.phases]]
name = "Polish"
step = "agent"

[[blueprints.software.phases]]
name = "Review"
step = "approval"

[[blueprints.software.phases]]
name = "Merge"
step = "deliver"
pull_request = true
"#;

#[test]
fn after_proving_it_moves_a_card_along_an_agent_edge_when_the_next_phase_is_not_a_gate() {
    let fakes = Fakes::new();
    ready_card(&fakes, 7);
    fakes.repo.put("blueprint.toml", POLISH_FLOW);
    let mut engine = engine_on(&fakes, &toml(1, ""));

    delivered(&fakes, &mut engine, vec![take("Polish")]);

    assert_eq!(at(&engine, 7).0, Phase::new("Polish"));
    assert!(refusals(&engine, 7, "take_path").is_empty());
    assert!(engine.timeline(7).iter().any(|e| matches!(&e.kind, TimelineKind::Moved { by: factory_board_engine::Mover::Agent, .. })));
    assert!(fakes.github.pull_requests().is_empty());
}

#[test]
fn it_never_moves_a_card_across_a_gate() {
    let fakes = Fakes::new();
    ready_card(&fakes, 7);
    let mut engine = engine_on(&fakes, &toml(1, OPEN_PR));

    delivered(&fakes, &mut engine, vec![take("Review")]);

    assert_eq!(at(&engine, 7).0, Phase::new("Proving"));
    assert!(!refusals(&engine, 7, "take_path").is_empty());
}

#[test]
fn it_does_not_move_a_card_whose_proving_has_not_passed() {
    let fakes = Fakes::new();
    ready_card(&fakes, 7);
    fakes.repo.put("blueprint.toml", POLISH_FLOW);
    let mut engine = engine_on(&fakes, &toml(1, ""));
    orch(&fakes, vec![start(7)]);
    worker(&fakes, "s1");
    orch(&fakes, vec![take("Polish")]);
    wake(&mut engine);

    assert_ne!(at(&engine, 7).0, Phase::new("Polish"));
    assert!(!refusals(&engine, 7, "take_path").is_empty());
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
fn an_idea_labelled_ready_is_built_with_nothing_to_promote() {
    let fakes = Fakes::new();
    ready_issue_of(&fakes, 3, BODY, CardKind::Idea);
    let mut engine = engine_on(&fakes, &toml(1, BUILD_READY));
    orch(&fakes, vec![read_board(), start(3)]);
    worker(&fakes, "s3");

    let events = wake(&mut engine);

    let board = events.iter().find_map(|e| match e {
        Event::ToolAnswered { tool, text, .. } if tool == "read_board" => Some(text.clone()),
        _ => None,
    });
    assert!(board.unwrap().contains("\"can_start_as_written\":true"));
    assert_eq!(runs_of(&fakes, 3), 1);
    assert_eq!(engine.state().cards[0].kind, CardKind::Ticket);
}

#[test]
fn an_idea_without_the_label_the_switch_or_criteria_or_put_in_later_is_not_started() {
    for case in ["label", "switch", "criteria", "later", "closed"] {
        let fakes = Fakes::new();
        ready_issue_of(&fakes, 3, if case == "criteria" { NO_CRITERIA } else { BODY }, CardKind::Idea);
        {
            let mut state = fakes.store.saved.lock().unwrap();
            match case {
                "label" => drop(state.github.issue_labels.clear()),
                "later" => state.cards[0].status = Status::Later,
                "closed" => state.github.issues.get_mut(&3).unwrap().state = IssueState::Closed,
                _ => {}
            }
        }
        let mut engine = engine_on(&fakes, &toml(1, if case == "switch" { "" } else { BUILD_READY }));
        orch(&fakes, vec![start(3)]);

        wake(&mut engine);

        assert_eq!(runs_of(&fakes, 3), 0, "{case}");
        assert_eq!(engine.state().cards[0].kind, CardKind::Idea, "{case}");
        assert!(!refusals(&engine, 3, "start_worker").is_empty(), "{case}");
    }
}

#[test]
fn a_ready_issue_wakes_it_once_whether_it_arrives_labelled_or_is_labelled_later() {
    let fakes = Fakes::new();
    let mut engine = engine_on(&fakes, &toml(1, BUILD_READY));
    engine.dispatch(Command::ConnectRepo { repo: "me/app".into() }).unwrap();
    let told = |engine: &Engine| {
        engine.state().orchestrator.wakes.iter().filter(|w| w.text.contains("start them as written")).count()
    };
    let first = fakes.github.file_issue("Add export", BODY, &["inbox", "ready-for-agent"]);
    let second = fakes.github.file_issue("Add import", BODY, &["inbox"]);
    engine.dispatch(Command::Sync).unwrap();
    engine.dispatch(Command::Sync).unwrap();
    assert_eq!(told(&engine), 1);
    assert_eq!(engine.state().orchestrator.ready_told, [first].into());

    fakes.github.edit(second, |i| i.labels = vec!["ready-for-agent".into()]);
    engine.dispatch(Command::Sync).unwrap();
    engine.dispatch(Command::Sync).unwrap();
    assert_eq!(told(&engine), 2);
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
fn an_environment_problem_is_not_retried_and_neither_tool_sends_the_card_round_again() {
    let fakes = Fakes::new();
    ready_card(&fakes, 1);
    let mut engine = engine_on(&fakes, &toml(1, ""));
    orch(&fakes, vec![start(1)]);
    fakes.agent.scripted.lock().unwrap().push(ScriptedRun::attempting("s1", vec![]));
    fakes.worktrees.script_unstartable("cargo build");
    orch(&fakes, vec![call("run_proving", 1)]);
    orch(&fakes, vec![call("run_proving", 1), Attempt::board("resume_worker", json!({"card": 1, "feedback": "Try again."}))]);
    wake(&mut engine);

    assert_eq!(at(&engine, 1), (Phase::new("Proving"), Status::NeedsYou));
    assert_eq!(engine.state().proving[&1].runs.len(), 1, "no second run");
    assert_eq!(engine.state().proving[&1].retries_used, 0);
    assert_eq!(runs_of(&fakes, 1), 1, "no retry");
    assert!(!refusals(&engine, 1, "run_proving").is_empty());
    assert!(!refusals(&engine, 1, "resume_worker").is_empty());
    let stuck = engine.stuck_cards();
    assert!(stuck.iter().any(|s| s.card == 1 && s.reason.contains("no retry spent")), "{stuck:?}");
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

/// The Orchestrator's `open_pull_request` for card #7, asked for and not yet started.
fn asked_to_send(fakes: &Fakes, engine: &mut Engine) -> Vec<factory_board_engine::WorkerStart> {
    orch(fakes, vec![call("open_pull_request", 7)]);
    let turn = engine.start_turn("/repo").unwrap();
    let report = turn.execute(&mut |_| {}, &mut |command| engine.dispatch(command).unwrap_or_default());
    engine.finish_job_alone(&turn, report).unwrap();
    engine.take_workers()
}

#[test]
fn a_run_resumed_after_the_pull_request_was_asked_for_stops_it_being_sent() {
    let fakes = Fakes::new();
    ready_card(&fakes, 7);
    let mut engine = engine_on(&fakes, &toml(1, OPEN_PR));
    delivered(&fakes, &mut engine, vec![read_board()]);
    let starts = asked_to_send(&fakes, &mut engine);
    engine.start_build(7, "/repo", None, true).unwrap();

    let prepared = engine.job_for_worker(&starts[0]).unwrap();
    let report = prepared.execute(&mut |_| {}, &mut |_| vec![]);
    engine.finish_job_alone(&prepared, report).unwrap();

    assert!(fakes.github.pull_requests().is_empty());
    assert_eq!(at(&engine, 7).0, Phase::new("Proving"));
}

#[test]
fn no_run_starts_while_the_pull_request_is_being_sent() {
    let fakes = Fakes::new();
    ready_card(&fakes, 7);
    let mut engine = engine_on(&fakes, &toml(1, OPEN_PR));
    delivered(&fakes, &mut engine, vec![read_board()]);
    let starts = asked_to_send(&fakes, &mut engine);
    let prepared = engine.job_for_worker(&starts[0]).unwrap();
    let report = prepared.execute(&mut |_| {}, &mut |_| vec![]);

    let refused = engine.start_build(7, "/repo", None, true).map(|_| ()).expect_err("a run started").to_string();

    assert!(refused.contains("pull request"), "{refused}");
    engine.finish_job_alone(&prepared, report).unwrap();
    assert_eq!(at(&engine, 7).0, Phase::new("Review"));
    engine.start_build(7, "/repo", None, true).unwrap();
}

#[test]
fn a_ready_issue_built_as_written_is_proved_by_the_projects_test_recipe() {
    let fakes = Fakes::new();
    ready_issue(&fakes, 3, BODY);
    let recipe = "\n[proof.behaviour]\ntest = \"cargo test\"\ntest_paths = [\"tests/**\"]\n";
    let mut engine = engine_on(&fakes, &toml(1, &format!("{BUILD_READY}{recipe}")));
    orch(&fakes, vec![Attempt::board("start_worker", json!({"card": 3, "brief": "Build it as the issue says."}))]);
    worker(&fakes, "s3");

    wake(&mut engine);

    assert_eq!(engine.state().plans[&3].proof_kinds, vec![ProofKind::BehaviourOrData]);
}

fn board_of(events: &[Event]) -> serde_json::Value {
    let text = events.iter().find_map(|e| match e {
        Event::ToolAnswered { tool, text, .. } if tool == "read_board" => Some(text.clone()),
        _ => None,
    });
    serde_json::from_str(&text.expect("the board was read")).unwrap()
}

fn resume(card: u64, feedback: &str) -> Attempt {
    Attempt::board("resume_worker", json!({"card": card, "feedback": feedback}))
}

fn said(fakes: &Fakes, words: &str, calls: Vec<Attempt>) {
    let mut run = ScriptedRun::clean("orch", &[words], 0.1, 1);
    run.attempts = calls;
    fakes.agent.scripted.lock().unwrap().push(run);
}

#[test]
fn the_board_says_in_one_answer_what_can_start_and_how_much_room_there_is() {
    let fakes = Fakes::new();
    ready_issue_of(&fakes, 3, BODY, CardKind::Idea);
    ready_issue_of(&fakes, 4, NO_CRITERIA, CardKind::Idea);
    ready_card(&fakes, 7);
    let mut engine = engine_on(&fakes, &toml(2, BUILD_READY));
    orch(&fakes, vec![read_board()]);

    let board = board_of(&engine.dispatch(Command::WakeOrchestrator { repo: "/repo".into() }).unwrap());

    assert_eq!(board["can_start_now"], json!([7, 3]));
    assert_eq!(board["free_slots"], 2);
    let three = board["cards"].as_array().unwrap().iter().find(|c| c["number"] == 3).unwrap().clone();
    assert_eq!((&three["waiting_to_start"], &three["can_start_as_written"]), (&json!(true), &json!(true)));
}

#[test]
fn a_card_left_standing_beside_a_free_slot_wakes_it_once_and_its_reason_reaches_the_founder() {
    let fakes = Fakes::new();
    ready_card(&fakes, 7);
    let mut engine = engine_on(&fakes, &toml(1, ""));
    orch(&fakes, vec![read_board()]);
    wake(&mut engine);
    assert_eq!(runs_of(&fakes, 7), 0);

    engine.dispatch(Command::CheckWaits).unwrap();
    assert!(engine.orchestrator_wanted());
    assert!(engine.state().orchestrator.wakes[0].text.contains("#7"));
    said(&fakes, "I left #7: it overlaps the pull request in review.", vec![read_board()]);
    wake(&mut engine);
    assert!(engine.state().orchestrator.messages.iter().any(|m| m.text.contains("I left #7")));

    engine.dispatch(Command::CheckWaits).unwrap();
    assert!(!engine.orchestrator_wanted(), "the same Cards are not brought up again");
    ready_card_now(&fakes, &mut engine, 8);
    engine.dispatch(Command::CheckWaits).unwrap();
    assert!(engine.orchestrator_wanted(), "a new one is");
}

/// Another planned Card while the engine runs: saved, then loaded again.
fn ready_card_now(fakes: &Fakes, engine: &mut Engine, id: u64) {
    ready_card(fakes, id);
    *engine = Engine::new(fakes.ports(100)).unwrap();
}

#[test]
fn nothing_is_said_about_free_slots_when_the_limit_is_full_or_it_is_off() {
    let fakes = Fakes::new();
    ready_card(&fakes, 7);
    ready_card(&fakes, 8);
    let mut engine = engine_on(&fakes, &toml(1, ""));
    orch(&fakes, vec![start(7)]);
    let turn = engine.start_turn("/repo").unwrap();
    let report = turn.execute(&mut |_| {}, &mut |c| engine.dispatch(c).unwrap());
    engine.finish_job_alone(&turn, report).unwrap();
    let asked = engine.take_workers();
    let _running = engine.job_for_worker(&asked[0]).unwrap();
    engine.dispatch(Command::CheckWaits).unwrap();
    assert!(!engine.orchestrator_wanted());
    engine.dispatch(Command::SetOrchestrator { repo: "/repo".into(), enabled: false }).unwrap();
    engine.dispatch(Command::CheckWaits).unwrap();
    assert!(!engine.orchestrator_wanted());
}

#[test]
fn it_sends_back_work_that_passed_proving_but_falls_short_and_it_is_proved_again() {
    let fakes = Fakes::new();
    ready_card(&fakes, 7);
    let mut engine = engine_on(&fakes, &toml(1, OPEN_PR));
    orch(&fakes, vec![start(7)]);
    worker(&fakes, "s7");
    orch(&fakes, vec![call("run_proving", 7)]);
    orch(&fakes, vec![resume(7, "Criterion 1 is marked proved but nothing writes a file.")]);
    worker(&fakes, "s7");
    orch(&fakes, vec![call("run_proving", 7)]);
    orch(&fakes, vec![call("open_pull_request", 7)]);

    wake(&mut engine);

    assert!(refusals(&engine, 7, "resume_worker").is_empty());
    let builds: Vec<String> =
        fakes.agent.requests.lock().unwrap().iter().filter(|r| r.card == 7 && !r.gate.read_only).map(|r| r.prompt.clone()).collect();
    assert_eq!(builds.len(), 2);
    assert!(builds[1].contains("nothing writes a file"));
    let runs = engine.state().proving[&7].runs.clone();
    assert!(runs[0].superseded && runs[1].passed && !runs[1].superseded);
    assert_eq!(at(&engine, 7), (Phase::new("Review"), Status::Idle));
    assert_eq!(fakes.github.pull_requests().len(), 1);
}

#[test]
fn sending_back_with_no_check_failing_stops_at_the_retry_limit() {
    let fakes = Fakes::new();
    ready_card(&fakes, 7);
    let mut engine = engine_on(&fakes, &toml(1, ""));
    orch(&fakes, vec![start(7)]);
    worker(&fakes, "s7");
    for _ in 0..2 {
        orch(&fakes, vec![resume(7, "The export is empty.")]);
        worker(&fakes, "s7");
    }
    orch(&fakes, vec![resume(7, "The export is empty.")]);

    wake(&mut engine);

    assert_eq!(runs_of(&fakes, 7), 3);
    assert!(refusals(&engine, 7, "resume_worker")[0].contains("the retry limit is 2"));
}

#[test]
fn work_that_cannot_start_says_so_on_the_card() {
    let fakes = Fakes::new();
    ready_card(&fakes, 7);
    let mut engine = engine_on(&fakes, &toml(1, ""));
    orch(&fakes, vec![start(7)]);
    let turn = engine.start_turn("/repo").unwrap();
    let report = turn.execute(&mut |_| {}, &mut |c| engine.dispatch(c).unwrap());
    engine.finish_job_alone(&turn, report).unwrap();
    let asked = engine.take_workers();
    fakes.repo.put("factory.toml", "broken");

    assert!(engine.job_for_worker(&asked[0]).is_err());

    assert_eq!(at(&engine, 7).1, Status::NeedsYou);
    assert!(engine.timeline(7).last().unwrap().text.contains("could not start"));
}

#[test]
fn after_a_failed_turn_it_tries_again_by_itself_a_few_times() {
    let fakes = Fakes::new();
    ready_card(&fakes, 7);
    let mut engine = engine_on(&fakes, &toml(1, ""));
    // A turn that never reads the board is a failed one.
    orch(&fakes, vec![]);
    engine.dispatch(Command::CheckWaits).unwrap();
    engine.dispatch(Command::WakeOrchestrator { repo: "/repo".into() }).unwrap();
    assert!(!engine.orchestrator_wanted(), "not straight away");
    assert!(engine.orchestrator_status().reason.unwrap().contains("tries again by itself, in about 5 minute(s)"));

    let mut now = 100;
    for wait in [300, 1200, 3600] {
        now += wait;
        let mut later = Engine::new(fakes.ports(now)).unwrap();
        assert!(later.orchestrator_wanted(), "after {wait}s");
        orch(&fakes, vec![]);
        later.dispatch(Command::WakeOrchestrator { repo: "/repo".into() }).unwrap();
    }
    assert!(!Engine::new(fakes.ports(now + 86_400)).unwrap().orchestrator_wanted(), "then it waits for the founder");
}

#[test]
fn after_a_restart_a_card_it_starts_follows_the_blueprint_file_as_it_is_now() {
    let fakes = Fakes::new();
    let flow = |extra: &str| {
        format!(
            "version = 1\ndefault = \"software\"\n[blueprints.software]\nagent = \"claude\"\n\
[[blueprints.software.phases]]\nname = \"Planning\"\nstep = \"agent\"\nwait = true\n\
[[blueprints.software.phases]]\nname = \"Building\"\nstep = \"agent\"\n\
[[blueprints.software.phases]]\nname = \"Proving\"\nstep = \"checks\"\nproject_checks = true\n{extra}on_fail = {{ back_to = \"Building\" }}\n\
[[blueprints.software.phases]]\nname = \"Review\"\nstep = \"approval\"\n\
[[blueprints.software.phases]]\nname = \"Merge\"\nstep = \"deliver\"\npull_request = true\n"
        )
    };
    fakes.repo.put("blueprint.toml", &flow(""));
    ready_issue(&fakes, 3, BODY);
    engine_on(&fakes, &toml(1, BUILD_READY));

    fakes.repo.put("blueprint.toml", &flow("review = true\n"));
    let mut engine = Engine::new(fakes.ports(100)).unwrap();
    orch(&fakes, vec![start(3)]);
    let turn = engine.start_turn("/repo").unwrap();
    let report = turn.execute(&mut |_| {}, &mut |c| engine.dispatch(c).unwrap());
    engine.finish_job_alone(&turn, report).unwrap();

    let pinned = engine.placement(3).unwrap().pinned.unwrap();
    assert!(pinned.phases.iter().any(|p| p.name == "Proving" && p.review));
}

#[test]
fn the_ready_label_is_the_one_the_project_file_names() {
    let file = toml(1, &format!("{BUILD_READY}ready_label = \"go\"\n"));
    for (label, started) in [("Go", 1), ("ready-for-agent", 0)] {
        let fakes = Fakes::new();
        ready_issue_of(&fakes, 3, BODY, CardKind::Idea);
        fakes.store.saved.lock().unwrap().github.issue_labels.insert(3, vec![label.into()]);
        let mut engine = engine_on(&fakes, &file);
        orch(&fakes, vec![start(3)]);
        worker(&fakes, "s3");

        wake(&mut engine);

        assert_eq!(runs_of(&fakes, 3), started, "{label}");
        if started == 1 {
            assert!(engine.timeline(3).iter().any(|e| e.text.contains("labelled go")), "the timeline names the label");
        }
    }
}

#[test]
fn a_dpaperwork_task_with_the_ready_label_is_built_as_written() {
    let fakes = Fakes::new();
    let mut engine = engine_on(&fakes, &toml(1, &format!("{BUILD_READY}ready_label = \"agent\"\n")));
    engine
        .dispatch(Command::ConnectTasks {
            address: "https://work.example/api/workspaces/w1/mcp".into(),
            token: factory_board_engine::Secret("a-token".into()),
            project_id: "p1".into(),
            project_name: "Acme".into(),
            more: vec![],
        })
        .unwrap();
    fakes.tasks.file("Export", BODY, &["factory", "agent"]);
    engine.dispatch(Command::Sync).unwrap();
    let id = engine.state().cards[0].id;
    assert!(engine.state().orchestrator.ready_told.contains(&id), "the Orchestrator is told it is ready");
    orch(&fakes, vec![start(id)]);
    worker(&fakes, "s1");

    wake(&mut engine);

    assert_eq!(runs_of(&fakes, id), 1);
    assert_eq!(engine.state().cards[0].kind, CardKind::Ticket);
}
