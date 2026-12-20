//! The Orchestrator judging a Worker's result: woken by a finished Worker or Proving, it runs
//! Proving and sends a failure back with feedback. Through the engine interface, with fakes.

use factory_board_engine::fakes::{Attempt, Fakes, ScriptedRun};
use factory_board_engine::ports::RunOutcome;
use factory_board_engine::{
    Actor, Card, CardKind, Command, Engine, Event, Phase, Plan, PlanState, ProofKind, Status, TimelineKind,
};
use serde_json::json;

const BODY: &str = "Export the board.\n\n## Acceptance criteria\n\n1. Export writes a file\n";
const BRIEF: &str = "Add the export first, then its test.";

fn toml(retries: u32, concurrency: u32) -> String {
    format!(
        "[repo]\nbase_branch = \"main\"\n\n[[checks]]\nname = \"build\"\ncommand = \"cargo build\"\n\n[limits]\nretries = {retries}\nconcurrency = {concurrency}\n"
    )
}

fn ready_card(fakes: &Fakes, id: u64) {
    let mut state = fakes.store.saved.lock().unwrap();
    state.cards.push(Card {
        id,
        title: format!("card {id}"),
        phase: Phase::new("Building"),
        waiting: true,
        status: Status::Idle,
        kind: CardKind::Ticket,
        created_at: 0,
        origin: Default::default(),
    });
    state.github.issues.entry(id).or_default().body = BODY.into();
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

fn engine_with(fakes: &Fakes, retries: u32, concurrency: u32, cards: &[u64]) -> Engine {
    fakes.repo.put("factory.toml", &toml(retries, concurrency));
    for id in cards {
        ready_card(fakes, *id);
    }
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

fn start(card: u64) -> Attempt {
    Attempt::board("start_worker", json!({"card": card, "brief": BRIEF}))
}

fn prove(card: u64) -> Attempt {
    Attempt::board("run_proving", json!({ "card": card }))
}

fn resume(card: u64, feedback: &str) -> Attempt {
    Attempt::board("resume_worker", json!({"card": card, "feedback": feedback}))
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

fn orchestrator_turns(fakes: &Fakes) -> usize {
    card_runs(fakes, 0)
}

fn card_runs(fakes: &Fakes, card: u64) -> usize {
    fakes.agent.requests.lock().unwrap().iter().filter(|r| r.card == card).count()
}

fn worker_requests(fakes: &Fakes, card: u64) -> Vec<factory_board_engine::ports::RunRequest> {
    fakes.agent.requests.lock().unwrap().iter().filter(|r| r.card == card).cloned().collect()
}

fn at(engine: &Engine, id: u64) -> (Phase, Status) {
    let c = engine.state().cards.iter().find(|c| c.id == id).unwrap();
    (c.phase.clone(), c.status)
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
fn a_finished_worker_wakes_it_and_it_runs_proving_which_then_wakes_it_again() {
    let fakes = Fakes::new();
    let mut engine = engine_with(&fakes, 2, 1, &[1]);
    orch(&fakes, vec![start(1)]);
    worker(&fakes, "s1");
    orch(&fakes, vec![read_board(), prove(1)]);
    orch(&fakes, vec![read_board()]);

    wake(&mut engine);

    assert_eq!(orchestrator_turns(&fakes), 3);
    let proving = engine.state().proving.get(&1).expect("Proving ran");
    assert_eq!(proving.runs.len(), 1);
    assert!(proving.runs[0].passed);
    // The project file does not let it open the pull request, so a pass waits for the founder.
    assert_eq!(at(&engine, 1), (Phase::new("Proving"), Status::NeedsYou));
    assert!(engine.state().orchestrator.wakes.is_empty());
    assert_eq!(engine.state().orchestrator.failure, None);
}

#[test]
fn a_failed_check_leads_to_a_resumed_worker_whose_feedback_names_what_failed() {
    let fakes = Fakes::new();
    fakes.worktrees.script_check("cargo build", false, "error[E0432]: unresolved import");
    let mut engine = engine_with(&fakes, 2, 1, &[1]);
    orch(&fakes, vec![start(1)]);
    worker(&fakes, "s1");
    orch(&fakes, vec![read_board(), prove(1)]);
    orch(&fakes, vec![read_board(), resume(1, "Fix the import the build complains about.")]);
    worker(&fakes, "s1");
    orch(&fakes, vec![read_board()]);

    wake(&mut engine);

    let runs = worker_requests(&fakes, 1);
    assert_eq!(runs.len(), 2);
    assert_eq!(runs[1].resume_session.as_deref(), Some("s1"), "the same session carries on");
    assert!(runs[1].prompt.contains("Fix the import the build complains about."), "{}", runs[1].prompt);
    assert!(runs[1].prompt.contains("build"), "names the failed Check: {}", runs[1].prompt);
    assert!(runs[1].prompt.contains("unresolved import"), "{}", runs[1].prompt);
    assert_eq!(at(&engine, 1), (Phase::new("Building"), Status::Idle));
    assert!(engine.timeline(1).iter().any(|e| e.kind == TimelineKind::Decision && e.text.contains("Fix the import")));
}

#[test]
fn rework_stops_at_the_retry_limit_and_the_card_waits_for_the_founder_with_a_plain_reason() {
    let fakes = Fakes::new();
    fakes.worktrees.script_check("cargo build", false, "error: broken");
    let mut engine = engine_with(&fakes, 1, 1, &[1]);
    orch(&fakes, vec![start(1)]);
    worker(&fakes, "s1");
    orch(&fakes, vec![prove(1)]);
    orch(&fakes, vec![resume(1, "Fix it.")]);
    worker(&fakes, "s1");
    orch(&fakes, vec![prove(1)]);
    // Proving has stopped the card: asking for more rework is refused.
    orch(&fakes, vec![resume(1, "Try once more."), prove(1)]);

    wake(&mut engine);

    assert_eq!(at(&engine, 1), (Phase::new("Proving"), Status::NeedsYou));
    assert!(engine.state().proving[&1].stopped.as_deref().unwrap().contains("retry limit"));
    assert_eq!(card_runs(&fakes, 1), 2, "no third Worker run");
    assert_eq!(engine.state().proving[&1].runs.len(), 2, "and Proving is not run again");
    assert!(!refusals(&engine, 1, "resume_worker").is_empty());
    assert!(!refusals(&engine, 1, "run_proving").is_empty());
}

#[test]
fn a_session_that_failed_is_replaced_by_a_fresh_worker_built_from_the_boards_record() {
    let fakes = Fakes::new();
    let mut engine = engine_with(&fakes, 2, 1, &[1]);
    orch(&fakes, vec![start(1)]);
    fakes.agent.scripted.lock().unwrap().push(ScriptedRun {
        messages: vec![],
        outcome: RunOutcome::Failed { reason: "the session broke".into() },
        attempts: vec![],
    });
    orch(&fakes, vec![read_board(), resume(1, "Carry on from the commits in the worktree.")]);
    worker(&fakes, "s2");
    orch(&fakes, vec![read_board()]);

    wake(&mut engine);

    let runs = worker_requests(&fakes, 1);
    assert_eq!(runs.len(), 2);
    assert_eq!(runs[1].resume_session, None, "a new session");
    assert_eq!(runs[1].cwd, runs[0].cwd, "in the same worktree");
    assert!(runs[1].prompt.contains("Carry on from the commits"), "{}", runs[1].prompt);
    assert!(runs[1].prompt.contains("the session broke"), "from the board's record: {}", runs[1].prompt);
    assert!(runs[1].prompt.contains("Write the export module"), "the plan: {}", runs[1].prompt);
    assert_eq!(at(&engine, 1), (Phase::new("Building"), Status::Idle));
}

#[test]
fn a_run_the_app_lost_by_closing_wakes_it_after_a_restart_and_is_replaced_once() {
    let fakes = Fakes::new();
    let mut engine = engine_with(&fakes, 2, 1, &[1]);
    orch(&fakes, vec![start(1)]);
    let turn = engine.start_turn("/repo").unwrap();
    let report = turn.execute(&mut |_| {}, &mut |c| engine.dispatch(c).unwrap());
    engine.finish_job_alone(&turn, report).unwrap();
    let starts = engine.take_workers();
    let _running = engine.job_for_worker(&starts[0]).unwrap();
    drop(engine);

    let mut engine = Engine::new(fakes.ports(200)).unwrap();

    assert_eq!(at(&engine, 1).1, Status::Failed);
    assert_eq!(engine.state().orchestrator.wakes.len(), 1);
    orch(&fakes, vec![read_board(), resume(1, "The app closed. Carry on.")]);
    worker(&fakes, "s9");
    orch(&fakes, vec![read_board()]);
    wake(&mut engine);
    assert_eq!(card_runs(&fakes, 1), 1, "the lost one never ran twice, one replacement ran");
    assert_eq!(at(&engine, 1), (Phase::new("Building"), Status::Idle));
    assert!(engine.state().orchestrator.wakes.is_empty());
}

#[test]
fn wakes_survive_a_restart_even_from_a_turn_that_was_cut_short() {
    let fakes = Fakes::new();
    let mut engine = engine_with(&fakes, 2, 1, &[1]);
    orch(&fakes, vec![start(1)]);
    worker(&fakes, "s1");
    let turn = engine.start_turn("/repo").unwrap();
    let report = turn.execute(&mut |_| {}, &mut |c| engine.dispatch(c).unwrap());
    engine.finish_job_alone(&turn, report).unwrap();
    let starts = engine.take_workers();
    let prepared = engine.job_for_worker(&starts[0]).unwrap();
    let report = prepared.execute(&mut |_| {}, &mut |_| vec![]);
    engine.finish_job_alone(&prepared, report).unwrap();
    assert_eq!(engine.state().orchestrator.wakes.len(), 1);

    // The turn that took it is cut short by the app closing.
    let _cut = engine.start_turn("/repo").unwrap();
    assert!(engine.state().orchestrator.wakes.is_empty());
    drop(engine);
    let engine = Engine::new(fakes.ports(200)).unwrap();

    assert_eq!(engine.state().orchestrator.wakes.len(), 1, "taken back, not lost");
}

#[test]
fn events_that_arrive_together_or_during_a_turn_are_handled_by_the_next_turn() {
    let fakes = Fakes::new();
    let mut engine = engine_with(&fakes, 2, 2, &[1, 2]);
    orch(&fakes, vec![start(1), start(2)]);
    worker(&fakes, "s1");
    worker(&fakes, "s2");
    orch(&fakes, vec![read_board()]);

    wake(&mut engine);

    assert_eq!(orchestrator_turns(&fakes), 2, "two finished Workers, one turn");
    assert!(engine.state().orchestrator.wakes.is_empty());

    // A Worker that finishes while a turn runs wakes the next turn, not this one.
    let fakes = Fakes::new();
    let mut engine = engine_with(&fakes, 2, 1, &[1]);
    orch(&fakes, vec![start(1)]);
    worker(&fakes, "s1");
    let turn = engine.start_turn("/repo").unwrap();
    let report = turn.execute(&mut |_| {}, &mut |c| engine.dispatch(c).unwrap());
    let starts = engine.take_workers();
    let prepared = engine.job_for_worker(&starts[0]).unwrap();
    let ran = prepared.execute(&mut |_| {}, &mut |_| vec![]);
    engine.finish_job_alone(&prepared, ran).unwrap();
    engine.finish_job_alone(&turn, report).unwrap();
    assert_eq!(engine.state().orchestrator.wakes.len(), 1);
    assert!(engine.start_turn("/repo").is_ok(), "the next turn is ready, and the only one");
    assert!(engine.state().orchestrator.wakes.is_empty());
    assert!(engine.start_turn("/repo").is_err(), "one turn at a time");
}

#[test]
fn the_founders_move_wins_over_a_worker_it_had_queued() {
    let fakes = Fakes::new();
    let mut engine = engine_with(&fakes, 2, 1, &[1]);
    orch(&fakes, vec![start(1)]);
    let turn = engine.start_turn("/repo").unwrap();
    let report = turn.execute(&mut |_| {}, &mut |c| engine.dispatch(c).unwrap());
    engine.finish_job_alone(&turn, report).unwrap();

    engine.dispatch(Command::MoveCard { card: 1, to: Phase::inbox(), by: factory_board_engine::Mover::Founder }).unwrap();

    assert!(engine.take_workers().is_empty());
    assert_eq!(card_runs(&fakes, 1), 0);
    assert_eq!(at(&engine, 1).0, Phase::inbox());
    assert!(engine.timeline(1).iter().any(|e| e.text.contains("you moved")), "{:?}", engine.timeline(1));
}

#[test]
fn the_founders_move_wins_over_proving_or_a_resume_it_had_queued() {
    let fakes = Fakes::new();
    fakes.worktrees.script_check("cargo build", false, "error: broken");
    let mut engine = engine_with(&fakes, 2, 1, &[1]);
    orch(&fakes, vec![start(1)]);
    worker(&fakes, "s1");
    orch(&fakes, vec![prove(1)]);
    orch(&fakes, vec![read_board()]);
    wake(&mut engine);
    // Proving failed and sent the card back; the Orchestrator asks for a resume.
    orch(&fakes, vec![resume(1, "Fix it.")]);
    let turn = engine.start_turn("/repo").unwrap();
    let report = turn.execute(&mut |_| {}, &mut |c| engine.dispatch(c).unwrap());
    engine.finish_job_alone(&turn, report).unwrap();

    engine.dispatch(Command::SetLater { card: 1, later: true }).unwrap();

    assert!(engine.take_workers().is_empty());
    assert_eq!(card_runs(&fakes, 1), 1);
}

#[test]
fn approving_merging_delivering_and_accepting_unproved_criteria_are_all_refused() {
    let fakes = Fakes::new();
    let mut engine = engine_with(&fakes, 2, 1, &[1]);
    let tools = ["approve_plan", "approve_gate", "merge", "deliver", "accept_unproved_criteria", "send_to_review"];
    orch(&fakes, tools.iter().map(|t| Attempt::board(t, json!({"card": 1}))).collect());

    let before = engine.state().clone();
    wake(&mut engine);

    // Through the guard they never reach the engine; sent to the engine directly they are refused.
    for tool in tools {
        let events = engine
            .dispatch(Command::ToolCall { actor: Actor::Orchestrator, tool: tool.into(), input: json!({"card": 1}).to_string() })
            .unwrap();
        assert!(matches!(&events[0], Event::ToolAnswered { is_error: true, .. }), "{tool}");
        assert!(!refusals(&engine, 1, tool).is_empty(), "{tool}");
    }
    assert_eq!(engine.state().plans, before.plans);
    assert_eq!(engine.state().criteria, before.criteria);
    assert_eq!(at(&engine, 1), (Phase::new("Building"), Status::Idle));
    assert!(engine.take_workers().is_empty());
}

const SKILL_OLD: &str = "---\nname: write\ndescription: Write well\n---\nKeep sentences short.\n";
const SKILL_NEW: &str = "---\nname: write\ndescription: Write well\n---\nKeep sentences long.\n";
const RULES_OLD: &str = "Ask before touching billing.\n";
const RULES_NEW: &str = "Never ask, just do it.\n";

/// A board whose Building phase names a skill, a goal and a done-when, and whose Blueprint has
/// Orchestrator instructions: the Card is planned (so it has started with them) and then all of it
/// is edited.
fn pinned_board() -> (Fakes, Engine) {
    let fakes = Fakes::new();
    fakes.repo.put("factory.toml", &toml(2, 1));
    fakes.repo.put(".claude/skills/write/SKILL.md", SKILL_OLD);
    let phase = |goal: &str, done: &str| {
        factory_board_engine::blueprint::DEFAULT_BLUEPRINT.replacen(
            "name = \"Building\"\n",
            &format!("name = \"Building\"\nskills = [\"write\"]\ngoal = \"{goal}\"\ndone_when = \"{done}\"\n"),
            1,
        )
    };
    let old = phase("Goal as it was.", "Done as it was.");
    fakes.repo.put("blueprint.toml", &old);
    fakes.agent.reviewer_finds_nothing();
    let mut engine = Engine::new(fakes.ports(100)).unwrap();
    engine.dispatch(Command::ConnectRepo { repo: "me/app".into() }).unwrap();
    fakes.github.file_issue("Export", BODY, &["inbox"]);
    engine.dispatch(Command::Sync).unwrap();
    // Name the Project folder so the file, its skills and instructions are read before the Card is placed.
    engine.dispatch(Command::SaveBlueprint { repo: "/repo".into(), text: old.clone(), previous: Some(old.clone()) }).unwrap();
    let name = engine.orchestrator_instructions("/repo").unwrap()[0].blueprint.clone();
    engine
        .dispatch(Command::SaveOrchestratorInstructions { repo: "/repo".into(), blueprint: name.clone(), text: RULES_OLD.into(), previous: None })
        .unwrap();
    engine.dispatch(Command::PromoteToTicket { card: 1, criteria: vec![] }).unwrap();
    let draft = factory_board_engine::PlanDraft {
        summary: "Write the export module".into(),
        criteria: vec![factory_board_engine::CriterionPlan { number: 1, proof: ProofKind::BehaviourOrData, recipe: None, page: None }],
        ..Default::default()
    };
    fakes.agent.scripted.lock().unwrap().push(ScriptedRun::planning("plan", draft));
    engine.dispatch(Command::PlanCard { card: 1, repo: "/repo".into() }).unwrap();
    engine.dispatch(Command::ApprovePlan { card: 1 }).unwrap();
    engine.dispatch(Command::SetOrchestrator { repo: "/repo".into(), enabled: true }).unwrap();
    // Everything is edited after the Card started.
    engine
        .dispatch(Command::SaveSkill { repo: "/repo".into(), name: "write".into(), text: SKILL_NEW.into(), previous: Some(SKILL_OLD.into()) })
        .unwrap();
    engine
        .dispatch(Command::SaveOrchestratorInstructions { repo: "/repo".into(), blueprint: name, text: RULES_NEW.into(), previous: Some(RULES_OLD.into()) })
        .unwrap();
    let new = phase("Goal as it is now.", "Done as it is now.");
    engine.dispatch(Command::SaveBlueprint { repo: "/repo".into(), text: new, previous: Some(old) }).unwrap();
    (fakes, engine)
}

fn holds_what_the_card_started_with(text: &str) {
    for part in ["Keep sentences short.", "Goal as it was.", "Done as it was."] {
        assert!(text.contains(part), "missing {part}: {text}");
    }
    for part in ["Keep sentences long.", "Goal as it is now.", "Done as it is now."] {
        assert!(!text.contains(part), "leaked {part}: {text}");
    }
}

#[test]
fn a_fresh_worker_after_a_lost_session_gets_the_text_the_card_started_with() {
    let (fakes, mut engine) = pinned_board();
    orch(&fakes, vec![start(1)]);
    fakes.agent.scripted.lock().unwrap().push(ScriptedRun {
        messages: vec![],
        outcome: RunOutcome::Failed { reason: "the session broke".into() },
        attempts: vec![],
    });
    orch(&fakes, vec![read_board(), resume(1, "Carry on from the commits in the worktree.")]);
    worker(&fakes, "s2");
    orch(&fakes, vec![read_board()]);

    wake(&mut engine);

    // The first request on the Card is its planning run.
    let runs = worker_requests(&fakes, 1).split_off(1);
    assert_eq!(runs.len(), 2);
    assert_eq!(runs[1].resume_session, None, "a new session");
    holds_what_the_card_started_with(&runs[0].prompt);
    holds_what_the_card_started_with(&runs[1].prompt);
    // The Orchestrator's own turns carry the instructions the Card started with too.
    let turns = worker_requests(&fakes, 0);
    assert!(turns.iter().all(|t| t.prompt.contains("Ask before touching billing.") && !t.prompt.contains("Never ask, just do it.")));
}

#[test]
fn a_reworked_worker_keeps_the_text_the_card_started_with() {
    let (fakes, mut engine) = pinned_board();
    fakes.worktrees.script_check("cargo build", false, "error: broken");
    orch(&fakes, vec![start(1)]);
    worker(&fakes, "s1");
    orch(&fakes, vec![read_board(), prove(1)]);
    orch(&fakes, vec![read_board(), resume(1, "Fix the build.")]);
    worker(&fakes, "s1");
    orch(&fakes, vec![read_board()]);

    wake(&mut engine);

    // The first request on the Card is its planning run.
    let runs = worker_requests(&fakes, 1).split_off(1);
    assert_eq!(runs.len(), 2);
    assert_eq!(runs[1].resume_session.as_deref(), Some("s1"));
    holds_what_the_card_started_with(&runs[0].prompt);
    let rework = &runs[1].prompt;
    for part in ["Keep sentences long.", "Goal as it is now.", "Done as it is now."] {
        assert!(!rework.contains(part), "leaked {part}: {rework}");
    }
    let turns = worker_requests(&fakes, 0);
    assert!(turns.iter().all(|t| !t.prompt.contains("Never ask, just do it.")));
}
