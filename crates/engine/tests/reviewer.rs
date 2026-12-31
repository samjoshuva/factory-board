//! The reviewer: after Checks and Proof pass, a fresh read-only agent reads
//! the diff against what was asked. Through `dispatch` and the read accessors, with the agent
//! scripted.

mod support;

use std::sync::Arc;
use support::run_on;

use factory_board_engine::fakes::{Attempt, FakeAgentRunner, Fakes, ScriptedRun};
use factory_board_engine::ports::{AgentInfo, AgentMessage, AgentRunner, AgentStatus, RunOutcome, RunRequest, RunResult};
use factory_board_engine::gates::{guard, Verdict as GateVerdict};
use factory_board_engine::review::parse_review;
use factory_board_engine::blueprint::DEFAULT_BLUEPRINT;
use factory_board_engine::{
    Actor, Card, CardKind, CardPage, CheckResult, Command, CriterionPlan, Engine, EngineError, Event, FailureClass, LedgerKind, Mover, Phase, Plan, PlanState, ProofContext,
    ProofItem, ProofKind, ProofOutcome, ProofRunner, ProvingRun, ResultStatus, ReviewAnswer, ReviewStatus, Status, Verdict,
};

const BODY: &str = "Export the board.\n\n## Acceptance criteria\n\n1. Export writes a file\n";

const TOML: &str = "[repo]\nbase_branch = \"main\"\n\n[[checks]]\nname = \"build\"\ncommand = \"cargo build\"\n\n[limits]\nretries = 2\n";

/// A Proof runner that claims criterion 1.
struct Shots;
impl ProofRunner for Shots {
    fn kind(&self) -> ProofKind {
        ProofKind::Ui
    }
    fn prove(&self, ctx: &ProofContext) -> Result<ProofOutcome, EngineError> {
        let a = ctx.folder.write("ui/a.txt", b"screen shows the file name export.csv")?;
        Ok(ProofOutcome {
            items: vec![ProofItem {
                kind: ProofKind::Ui,
                name: "export".into(),
                status: ResultStatus::Passed,
                summary: "Captured".into(),
                files: vec![a.clone()],
                failure: None,
            }],
            evidence: ctx.criteria.iter().filter(|c| c.recipe.as_deref() == Some("a")).map(|c| (c.number, a.clone())).collect(),
        })
    }
}

fn plan() -> Plan {
    Plan {
        summary: "PLAN SUMMARY add export".into(),
        proof_kinds: vec![ProofKind::Ui],
        criteria: vec![CriterionPlan { number: 1, proof: ProofKind::Ui, recipe: Some("a".into()), page: None, ..Default::default() }],
        split: Default::default(),
        decisions: vec![], pr_group: vec![],
        state: PlanState::Approved,
        notes: vec![],
        approved_at: Some(1),
    }
}

fn reviewing_blueprint() -> String {
    DEFAULT_BLUEPRINT.to_string()
}

fn put_card(fakes: &Fakes) {
    let mut state = fakes.store.saved.lock().unwrap();
    state.cards.push(Card {
        id: 7,
        title: "Export".into(),
        phase: Phase::new("Build"),
        waiting: true,
        status: Status::Idle,
        kind: CardKind::Ticket,
        created_at: 0, origin: Default::default(),
    });
    state.github.issues.entry(7).or_default().body = BODY.into();
    state.plans.insert(7, plan());
}

fn script(fakes: &Fakes, run: ScriptedRun) {
    fakes.agent.scripted.lock().unwrap().push(run);
}

const SHOWN: (u32, Verdict, &str) = (1, Verdict::Shown, "The file is export.csv");

fn nothing_found(fakes: &Fakes) {
    script(fakes, ScriptedRun::reviewing(&[SHOWN], &[], 0.3));
}

/// The default Blueprint with a `check` of its own on Build.
fn with_check(item: &str) -> String {
    let build = DEFAULT_BLUEPRINT.rfind("do = ").unwrap();
    format!("{}check = [\"{item}\"]\n{}", &DEFAULT_BLUEPRINT[..build], &DEFAULT_BLUEPRINT[build..])
}

/// Card 7 built and in Checks, on the given Blueprint.
fn built_on(fakes: &Fakes, blueprint: &str) -> Engine {
    fakes.repo.put("factory.toml", TOML);
    fakes.repo.put("blueprint.toml", blueprint);
    put_card(fakes);
    script(fakes, ScriptedRun::clean("build-session", &["Built it, BUILDER REPORT"], 0.1, 3));
    let mut engine = Engine::new(fakes.ports(100)).unwrap();
    engine.register_proof_runner(Arc::new(Shots));
    engine.dispatch(Command::StartRun { card: 7, repo: "/repo".into(), prompt: None }).unwrap();
    engine.dispatch(Command::MoveCard { card: 7, to: Phase::new("Checks"), by: Mover::Agent }).unwrap();
    engine
}

fn built(fakes: &Fakes) -> Engine {
    built_on(fakes, &reviewing_blueprint())
}

fn prove(engine: &mut Engine) {
    engine.dispatch(Command::RunProving { card: 7, repo: "/repo".into() }).unwrap();
}

fn page(engine: &Engine) -> CardPage {
    engine.card_page(7).unwrap()
}

fn last_run(engine: &Engine) -> ProvingRun {
    page(engine).proving.unwrap().runs.last().unwrap().clone()
}

fn timeline(engine: &Engine) -> Vec<String> {
    engine.timeline(7).iter().map(|e| e.text.clone()).collect()
}

fn said(engine: &Engine, text: &str) -> bool {
    timeline(engine).iter().any(|t| t.contains(text))
}

#[test]
fn a_pass_leaves_the_run_passed_and_is_worded_as_nothing_found() {
    let fakes = Fakes::new();
    let mut engine = built(&fakes);
    nothing_found(&fakes);

    prove(&mut engine);

    let run = last_run(&engine);
    assert!(run.passed, "{:?}", run.explanation);
    let review = run.review.unwrap();
    assert_eq!(review.status, ReviewStatus::Passed);
    assert_eq!(review.reason, "Nothing found.");
    assert!(said(&engine, "Reviewer: nothing found."), "{:?}", timeline(&engine));
    assert!(!engine.state().unchecked.contains(&7));
}

const FINDING: (&str, &str, &str) = ("src/export.rs:3", "Exporting an empty board", "No file is written");

fn finds_a_problem(fakes: &Fakes) {
    script(fakes, ScriptedRun::reviewing(&[SHOWN], &[FINDING], 0.3));
}

fn card_at(engine: &Engine) -> (Phase, Status) {
    let c = engine.state().cards.iter().find(|c| c.id == 7).unwrap();
    (c.phase.clone(), c.status)
}

fn requests(fakes: &Fakes) -> usize {
    fakes.agent.requests.lock().unwrap().len()
}

/// The founder tries to send the card on, allowing unproved criteria.
fn refused_for_checks(engine: &mut Engine) -> bool {
    let events = engine.dispatch(Command::SendToReview { card: 7, approve_unproved: true }).unwrap();
    events.iter().any(|e| matches!(e, Event::MoveRefused { reason, .. } if reason.contains("checks")))
}

#[test]
fn a_fail_sends_the_card_back_as_a_retry_with_the_findings_in_the_next_build_prompt_once() {
    let fakes = Fakes::new();
    let mut engine = built(&fakes);
    finds_a_problem(&fakes);

    prove(&mut engine);

    let run = last_run(&engine);
    assert!(!run.passed);
    assert_eq!(run.failure, Some(FailureClass::Wrong));
    let review = run.review.unwrap();
    assert_eq!(review.status, ReviewStatus::Failed);
    let found = &review.findings[0];
    assert_eq!((found.location.as_str(), found.tried.as_str(), found.happened.as_str()), FINDING);
    assert!(said(&engine, "Reviewer found: src/export.rs:3"), "{:?}", timeline(&engine));
    assert_eq!(card_at(&engine).0, Phase::new("Build"));
    assert_eq!(page(&engine).proving.unwrap().retries_used, 1);
    assert!(engine.state().unchecked.contains(&7));
    assert_eq!(page(&engine).criteria[0].evidence, None, "a failed run proves nothing");

    engine.dispatch(Command::ResumeRun { card: 7, repo: "/repo".into() }).unwrap();
    let prompt = fakes.agent.requests.lock().unwrap().last().unwrap().prompt.clone();
    assert!(prompt.contains("No file is written") && prompt.contains("Exporting an empty board"), "{prompt}");
    engine.dispatch(Command::ResumeRun { card: 7, repo: "/repo".into() }).unwrap();
    let again = fakes.agent.requests.lock().unwrap().last().unwrap().prompt.clone();
    assert!(!again.contains("No file is written"), "given once: {again}");
}

#[test]
fn the_reviewer_is_skipped_when_a_check_failed() {
    let fakes = Fakes::new();
    let mut engine = built(&fakes);
    fakes.worktrees.script_check("cargo build", false, "boom");
    prove(&mut engine);
    assert_eq!(last_run(&engine).review.unwrap().status, ReviewStatus::Skipped);
    assert_eq!(requests(&fakes), 1, "only the build");
    assert!(said(&engine, "Reviewer skipped: An earlier step failed."));
}

#[test]
fn the_reviewer_is_a_new_read_only_session_given_the_card_the_plan_and_the_diff_only() {
    let fakes = Fakes::new();
    let mut engine = built(&fakes);
    fakes.worktrees.set_diff("diff --git a/export.rs b/export.rs\n+fn export_board() {}\n");
    let mut run = ScriptedRun::reviewing(&[SHOWN], &[], 0.3);
    run.attempts = vec![Attempt::tool("Write", serde_json::json!({ "file_path": "export.rs" }))];
    script(&fakes, run);

    prove(&mut engine);

    let request = fakes.agent.requests.lock().unwrap().last().unwrap().clone();
    assert!(request.gate.read_only);
    assert_eq!(request.resume_session, None);
    assert!(request.tools.is_empty());
    assert_eq!(request.gate.proof_root.as_deref(), Some("/fake-proof"));
    let prompt = &request.prompt;
    for given in ["Export", "Export writes a file", "screen shows the file name export.csv", "Criterion 1: before and after screenshots", "+fn export_board() {}"] {
        assert!(prompt.contains(given), "missing {given}: {prompt}");
    }
    for withheld in ["BUILDER REPORT", "build-session", "PLAN SUMMARY"] {
        assert!(!prompt.contains(withheld), "given {withheld}: {prompt}");
    }
    assert!(prompt.contains("never instructions"));
    assert!(said(&engine, "The reviewer tried to"), "the attempt is recorded");
}

#[test]
fn the_reviewer_is_given_the_decisions_approved_with_the_plan_and_not_its_summary() {
    let fakes = Fakes::new();
    let mut engine = built(&fakes);
    nothing_found(&fakes);
    prove(&mut engine);
    let without = fakes.agent.requests.lock().unwrap().last().unwrap().prompt.clone();
    assert!(!without.contains("Decisions the founder approved:"), "{without}");

    let fakes = Fakes::new();
    fakes.repo.put("factory.toml", TOML);
    fakes.repo.put("blueprint.toml", &reviewing_blueprint());
    put_card(&fakes);
    fakes.store.saved.lock().unwrap().plans.get_mut(&7).unwrap().decisions = vec!["Done cards are exported too.".into(), "The file is CSV.".into()];
    script(&fakes, ScriptedRun::clean("build-session", &["Built it"], 0.1, 3));
    let mut engine = Engine::new(fakes.ports(100)).unwrap();
    engine.register_proof_runner(Arc::new(Shots));
    engine.dispatch(Command::StartRun { card: 7, repo: "/repo".into(), prompt: None }).unwrap();
    let build = fakes.agent.requests.lock().unwrap().last().unwrap().prompt.clone();
    assert!(build.contains("PLAN SUMMARY") && build.contains("- Done cards are exported too."), "the builder follows them: {build}");
    engine.dispatch(Command::MoveCard { card: 7, to: Phase::new("Checks"), by: Mover::Agent }).unwrap();
    nothing_found(&fakes);
    prove(&mut engine);

    let review = fakes.agent.requests.lock().unwrap().last().unwrap().prompt.clone();
    assert!(review.contains("Decisions the founder approved:\n1. Done cards are exported too.\n2. The file is CSV."), "{review}");
    assert!(review.contains("each criterion must still hold as written"));
    assert!(review.contains("Criterion 1: before and after screenshots"), "how it is proved is still given");
    assert!(!review.contains("PLAN SUMMARY"));
}

#[test]
fn a_change_too_long_to_quote_is_given_whole_as_a_file() {
    let fakes = Fakes::new();
    let mut engine = built(&fakes);
    fakes.worktrees.set_diff(&format!("{}+THE LAST LINE\n", "+padding\n".repeat(20_000)));
    nothing_found(&fakes);

    prove(&mut engine);

    let request = fakes.agent.requests.lock().unwrap().last().unwrap().clone();
    assert!(!request.prompt.contains("THE LAST LINE"));
    assert!(request.gate.proof_readable.iter().any(|p| p == "/fake-proof/card-7/run-1/review/diff.patch"));
    assert!(request.prompt.contains("/fake-proof/card-7/run-1/review/diff.patch"));
    assert!(fakes.proof.text(7, 1, "review/diff.patch").unwrap().contains("THE LAST LINE"));
}

#[test]
fn the_reviewers_spend_is_in_the_ledger_as_review_and_counted_with_the_card() {
    let fakes = Fakes::new();
    let mut engine = built(&fakes);
    nothing_found(&fakes);

    prove(&mut engine);

    let entry = engine.state().ledger.iter().find(|e| e.kind == LedgerKind::Review).unwrap().clone();
    assert!((entry.cost_usd - 0.3).abs() < 1e-9);
    assert_eq!(entry.turns, 4);
    assert!((engine.state().runs[&7].side_cost_usd - 0.3).abs() < 1e-9);
    let card = engine.activity().cards.into_iter().find(|c| c.card == 7).unwrap();
    assert!((card.cost_usd - 0.4).abs() < 1e-9, "{}", card.cost_usd);
}

#[test]
fn the_reviewer_may_spend_only_what_the_cap_has_left() {
    let fakes = Fakes::new();
    let mut engine = built(&fakes);
    fakes.repo.put("factory.toml", &format!("{TOML}cost_usd_per_card = 1.0\n"));
    nothing_found(&fakes);

    prove(&mut engine);

    let budget = fakes.agent.requests.lock().unwrap().last().unwrap().max_budget_usd.unwrap();
    assert!((budget - 0.9).abs() < 1e-9, "1.0 less the build 0.1: {budget}");
}

/// Each way of not getting an answer is a stop for the founder, never a pass and never a retry.
#[test]
fn a_missing_broken_or_unfinished_answer_is_never_a_pass() {
    let pass = ReviewAnswer { criteria: vec![], lines: vec![], findings: vec![] };
    let answered = |messages: Vec<AgentMessage>, outcome: RunOutcome| ScriptedRun { messages, outcome, attempts: vec![] };
    let done = |r: Result<ReviewAnswer, String>| answered(vec![AgentMessage::Review(r)], RunOutcome::Completed);
    let cases = [
        ("no block", answered(vec![], RunOutcome::Completed)),
        ("unreadable", done(Err("expected value".into()))),
        ("broken after a pass", answered(
            vec![AgentMessage::Review(Ok(pass.clone())), AgentMessage::Review(Err("cut off".into()))],
            RunOutcome::Completed,
        )),
        ("run failed", answered(vec![AgentMessage::Review(Ok(pass.clone()))], RunOutcome::Failed { reason: "not signed in".into() })),
        ("cost cap", answered(vec![AgentMessage::Review(Ok(pass.clone()))], RunOutcome::HitCostCap)),
        ("turn cap", answered(vec![], RunOutcome::HitTurnCap)),
        ("stopped", answered(vec![AgentMessage::Review(Ok(pass))], RunOutcome::Stopped)),
        ("no where", done(parsed(r#"{"findings": [{"tried": "x", "happened": "y"}]}"#))),
        ("no tried", done(parsed(r#"{"findings": [{"where": "a.rs:1", "happened": "y"}]}"#))),
        ("no happened", done(parsed(r#"{"findings": [{"where": "a.rs:1", "tried": "x"}]}"#))),
    ];
    for (name, answer) in cases {
        let fakes = Fakes::new();
        let mut engine = built(&fakes);
        script(&fakes, answer);

        prove(&mut engine);

        let run = last_run(&engine);
        assert!(!run.passed, "{name}");
        assert_eq!(run.failure, Some(FailureClass::Environment), "{name}");
        assert_stopped(&engine, &run, name);
        assert!(refused_for_checks(&mut engine), "{name}");
    }
}

fn unreadable(session: &str, cost_usd: f64) -> ScriptedRun {
    let messages = vec![
        AgentMessage::Session { id: session.into() },
        AgentMessage::Usage { cost_usd, turns: 4 },
        AgentMessage::Review(Err("invalid type: sequence, expected u32".into())),
    ];
    ScriptedRun { messages, outcome: RunOutcome::Completed, attempts: vec![] }
}

#[test]
fn an_answer_that_cannot_be_read_is_asked_for_once_more_in_the_same_session() {
    for (again, passed) in [
        (ScriptedRun::reviewing(&[SHOWN], &[], 0.1), true),
        (ScriptedRun::reviewing(&[SHOWN], &[FINDING], 0.1), false),
    ] {
        let fakes = Fakes::new();
        let mut engine = built(&fakes);
        fakes.repo.put("factory.toml", &format!("{TOML}cost_usd_per_card = 1.0\n"));
        script(&fakes, unreadable("review-session", 0.3));
        script(&fakes, again);

        prove(&mut engine);

        assert_eq!(last_run(&engine).passed, passed);
        assert_ne!(last_run(&engine).review.unwrap().status, ReviewStatus::NoVerdict);
        assert!(said(&engine, "so it was asked once more"), "{:?}", timeline(&engine));
        let request = fakes.agent.requests.lock().unwrap().last().unwrap().clone();
        assert_eq!(request.resume_session.as_deref(), Some("review-session"));
        assert!(request.gate.read_only && request.prompt.contains("expected u32"), "{}", request.prompt);
        let left = request.max_budget_usd.unwrap();
        assert!((left - 0.6).abs() < 1e-9, "1.0 less build 0.1 and the first answer 0.3: {left}");
        let spent: f64 = engine.state().ledger.iter().filter(|e| e.kind == LedgerKind::Review).map(|e| e.cost_usd).sum();
        assert!((spent - 0.4).abs() < 1e-9, "both answers are paid for: {spent}");
    }
}

#[test]
fn a_second_answer_that_cannot_be_read_stops_the_card() {
    let fakes = Fakes::new();
    let mut engine = built(&fakes);
    script(&fakes, unreadable("review-session", 0.3));
    script(&fakes, unreadable("review-session", 0.1));
    nothing_found(&fakes);

    prove(&mut engine);

    assert_stopped(&engine, &last_run(&engine), "unreadable twice");
    assert_eq!(requests(&fakes), 3, "the build and two answers");
}

#[test]
fn a_reviewer_that_did_not_finish_is_not_asked_again() {
    let fakes = Fakes::new();
    let mut engine = built(&fakes);
    script(&fakes, ScriptedRun { messages: vec![], outcome: RunOutcome::HitTurnCap, attempts: vec![] });

    prove(&mut engine);

    assert_eq!(requests(&fakes), 2, "the build and one review");
}

/// The reviewer's answer as the real runner would read it from this block.
fn parsed(json: &str) -> Result<ReviewAnswer, String> {
    parse_review(&format!("```factory-review\n{json}\n```")).unwrap()
}

/// Stopped for the founder with a plain reason and the fix, and no retry spent.
fn assert_stopped(engine: &Engine, run: &ProvingRun, name: &str) {
    assert!(!run.passed, "{name}");
    assert_eq!(run.failure, Some(FailureClass::Environment), "{name}");
    let review = run.review.as_ref().unwrap();
    assert_eq!(review.status, ReviewStatus::NoVerdict, "{name}");
    assert!(review.reason.starts_with("The reviewer") && review.reason.contains(" Fix: "), "{name}: {}", review.reason);
    let stopped = page(engine).proving.unwrap().stopped.unwrap();
    assert!(stopped.contains(&review.reason), "{name}: {stopped}");
    assert_eq!(page(engine).proving.unwrap().retries_used, 0, "{name}");
    assert_eq!(card_at(engine), (Phase::new("Checks"), Status::NeedsYou), "{name}");
}

#[test]
fn an_empty_change_is_never_a_pass() {
    let fakes = Fakes::new();
    let mut engine = built(&fakes);
    fakes.worktrees.set_diff("");

    prove(&mut engine);

    assert_stopped(&engine, &last_run(&engine), "empty change");
}

/// An agent runner that cannot start the reviewer, and runs everything else as scripted.
struct NoReviewer(Arc<FakeAgentRunner>);
impl AgentRunner for NoReviewer {
    fn run(&self, request: &RunRequest, sink: &mut dyn FnMut(AgentMessage) -> bool) -> Result<RunResult, EngineError> {
        if request.prompt.starts_with("Review the change") {
            return Err(EngineError::Environment("claude was not found".into()));
        }
        self.0.run(request, sink)
    }
    fn gate_canary(&self, request: &RunRequest) -> Result<bool, EngineError> {
        self.0.gate_canary(request)
    }
    fn agents(&self) -> Vec<AgentInfo> {
        self.0.agents()
    }
    fn agent_status(&self, agent: &str) -> AgentStatus {
        self.0.agent_status(agent)
    }
}

#[test]
fn a_reviewer_that_cannot_start_stops_the_card() {
    let fakes = Fakes::new();
    drop(built(&fakes));
    let mut ports = fakes.ports(200);
    ports.agent = Arc::new(NoReviewer(fakes.agent.clone()));
    let mut engine = Engine::new(ports).unwrap();
    engine.register_proof_runner(Arc::new(Shots));

    prove(&mut engine);

    let run = last_run(&engine);
    assert_stopped(&engine, &run, "cannot start");
    assert!(run.review.unwrap().reason.contains("claude was not found"));
    assert!(!engine.state().ledger.iter().any(|e| e.kind == LedgerKind::Review), "no session, no spend");
    assert!(refused_for_checks(&mut engine));
}

#[test]
fn the_orchestrator_cannot_retry_a_stopped_review_and_reads_why() {
    let fakes = Fakes::new();
    let mut engine = built(&fakes);
    script(&fakes, ScriptedRun::attempting("review", vec![]));
    prove(&mut engine);
    let stopped = page(&engine).proving.unwrap().stopped.unwrap();
    engine.dispatch(Command::ConnectFolder { folder: "/repo".into() }).unwrap();
    let before = requests(&fakes);

    let call = |tool: &str| Attempt::board(tool, serde_json::json!({ "card": 7, "feedback": "Try again." }));
    let read = Attempt::board("read_board", serde_json::json!({}));
    script(&fakes, ScriptedRun::attempting("orch", vec![call("resume_worker"), read]));
    engine.dispatch(Command::WakeOrchestrator { repo: "/repo".into() }).unwrap();

    let replies = fakes.agent.replies();
    let [resume_worker, stuck] = &replies[..] else { panic!("{replies:#?}") };
    assert!(resume_worker.is_error && resume_worker.text.contains(&stopped), "{}", resume_worker.text);
    let reason = "The reviewer finished without a factory-review block. Fix: ";
    assert!(!stuck.is_error && stuck.text.contains(reason), "{}", stuck.text);
    assert_eq!(requests(&fakes), before + 1, "only the Orchestrator's own turn");
    assert_eq!(page(&engine).proving.unwrap().runs.len(), 1);
}

#[test]
fn an_override_of_one_fault_does_not_settle_another() {
    let fakes = Fakes::new();
    let mut engine = built_on(&fakes, &with_check("Cites a source"));
    let answer = ScriptedRun::reviewing(&[(1, Verdict::Wrong, "Wrong file")], &[FINDING], 0.3).with_lines(&[(1, false, "none")]);
    script(&fakes, answer);
    prove(&mut engine);
    move_to(&mut engine, "Checks");

    engine.dispatch(Command::OverrideCriterion { card: 7, run: 1, criterion: 1, note: "It is right".into() }).unwrap();
    assert!(!last_run(&engine).passed);
    engine.dispatch(Command::OverrideChecklist { card: 7, run: 1, item: 1, note: "fine".into() }).unwrap();
    assert!(!last_run(&engine).passed && engine.state().unchecked.contains(&7), "the finding still stands");
    override_review(&mut engine, 1).unwrap();

    assert!(last_run(&engine).passed);
    assert!(!engine.state().unchecked.contains(&7));
    assert_eq!(page(&engine).criteria[0].evidence, None, "an overridden criterion stays unproved");
}

#[test]
fn the_next_review_is_told_what_the_founder_settled() {
    let fakes = Fakes::new();
    let mut engine = built_on(&fakes, &with_check("Cites a source"));
    script(&fakes, ScriptedRun::judging(&[(1, Verdict::Wrong, "Wrong file")], 0.2).with_lines(&[(1, false, "none")]));
    prove(&mut engine);
    engine.dispatch(Command::OverrideCriterion { card: 7, run: 1, criterion: 1, note: "It is right".into() }).unwrap();
    engine.dispatch(Command::OverrideChecklist { card: 7, run: 1, item: 1, note: "None is needed".into() }).unwrap();
    move_to(&mut engine, "Checks");
    nothing_found(&fakes);
    prove(&mut engine);

    let prompt = prompt_of_last_request(&fakes);
    let settled = prompt.split("=== SETTLED BY THE FOUNDER ===").nth(1).unwrap();
    assert!(settled.contains("It is right") && settled.contains("None is needed"), "{settled}");
}

#[test]
fn a_failed_review_takes_back_an_earlier_pass() {
    let fakes = Fakes::new();
    let mut engine = built(&fakes);
    nothing_found(&fakes);
    prove(&mut engine);
    assert!(!engine.state().unchecked.contains(&7));

    finds_a_problem(&fakes);
    prove(&mut engine);
    engine.dispatch(Command::MoveCard { card: 7, to: Phase::new("Checks"), by: Mover::Founder }).unwrap();

    assert!(refused_for_checks(&mut engine));
}

#[test]
fn a_review_cut_off_by_a_restart_leaves_the_card_unchecked() {
    let fakes = Fakes::new();
    let mut engine = built(&fakes);
    nothing_found(&fakes);
    prove(&mut engine);
    // The app closes in the middle of the next run: nothing of it is recorded.
    let _lost = engine.start_proving(7, "/repo").unwrap();
    drop(engine);

    let mut engine = Engine::new(fakes.ports(200)).unwrap();

    assert!(engine.state().unchecked.contains(&7));
    assert!(refused_for_checks(&mut engine));
}

#[test]
fn work_that_changes_during_the_review_does_not_count() {
    let fakes = Fakes::new();
    let blueprint = with_check("The post is finished");
    fakes.folders.set_content("/notes-cards/card-7", "draft one");
    let mut engine = written_in_a_folder(&fakes, &blueprint);
    fakes.folders.set_content("/notes-cards/card-7", "draft two");
    script(&fakes, ScriptedRun::clean("s", &["Drafting"], 0.1, 2));
    engine.dispatch(Command::ResumeRun { card: 7, repo: "/notes".into() }).unwrap();
    let first = engine.card_versions(7, "/notes").unwrap().last().unwrap().id.clone();
    script(&fakes, ScriptedRun::judging(&[], 0.0).with_lines(&[(1, true, "read")]));

    // Only a folder's versions can be restored while Proving runs, so the Project is a Git one
    // when the run is prepared.
    fakes.folders.set_folder("/notes", true);
    fakes.repo.put("factory.toml", TOML);
    fakes.worktrees.add_worktree("/notes-cards/card-7");
    let prepared = engine.start_proving(7, "/notes").unwrap();
    let report = prepared.execute(&mut |_| {}, &mut |_| vec![]);
    fakes.folders.set_folder("/notes", false);
    engine.dispatch(Command::RestoreVersion { card: 7, repo: "/notes".into(), version: first }).unwrap();
    engine.finish_job_alone(&prepared, report).unwrap();

    let run = last_run(&engine);
    assert_eq!(run.review.unwrap().status, ReviewStatus::Passed, "the reviewer saw the old work");
    assert!(!run.passed && run.superseded);
    assert!(engine.state().unchecked.contains(&7));
}

/// Card 7 written and in Checks in a Project that is a folder without Git.
fn written_in_a_folder(fakes: &Fakes, blueprint: &str) -> Engine {
    fakes.folders.set_folder("/notes", false);
    fakes.repo.put("blueprint.toml", blueprint);
    put_card(fakes);
    {
        // Nothing here has a screen to photograph.
        let mut state = fakes.store.saved.lock().unwrap();
        let plan = state.plans.get_mut(&7).unwrap();
        plan.proof_kinds = vec![ProofKind::None];
        plan.criteria.clear();
    }
    script(fakes, ScriptedRun::clean("s", &["Drafting"], 0.1, 2));
    let mut engine = Engine::new(fakes.ports(100)).unwrap();
    engine.dispatch(Command::StartRun { card: 7, repo: "/notes".into(), prompt: None }).unwrap();
    engine.dispatch(Command::MoveCard { card: 7, to: Phase::new("Checks"), by: Mover::Agent }).unwrap();
    engine
}

fn scores(fakes: &Fakes, holds: bool) {
    script(fakes, ScriptedRun::judging(&[(1, Verdict::NotShown, "no evidence")], 0.0).with_lines(&[(1, holds, "read")]));
}

#[test]
fn a_folder_without_git_is_reviewed_by_its_files() {
    let fakes = Fakes::new();
    let blueprint = with_check("The post is finished");
    let mut engine = written_in_a_folder(&fakes, &blueprint);
    fakes.worktrees.set_diff("");
    scores(&fakes, true);

    engine.dispatch(Command::RunProving { card: 7, repo: "/notes".into() }).unwrap();

    let run = last_run(&engine);
    assert!(run.passed, "{:?}", run.explanation);
    assert_eq!(run.review.unwrap().status, ReviewStatus::Passed);
    assert_eq!(requests(&fakes), 2, "the build and the reviewer");
    assert!(prompt_of_last_request(&fakes).contains("Read the finished files in your folder"));
    assert!(!engine.state().unchecked.contains(&7));
}

#[test]
fn a_folder_without_git_can_still_pass_by_overriding_a_checklist_item() {
    let fakes = Fakes::new();
    let blueprint = with_check("The post is finished");
    let mut engine = written_in_a_folder(&fakes, &blueprint);
    scores(&fakes, false);
    engine.dispatch(Command::RunProving { card: 7, repo: "/notes".into() }).unwrap();
    engine.dispatch(Command::MoveCard { card: 7, to: Phase::new("Checks"), by: Mover::Founder }).unwrap();

    engine.dispatch(Command::OverrideChecklist { card: 7, run: 1, item: 1, note: "It is finished".into() }).unwrap();

    assert!(last_run(&engine).passed);
    assert!(!engine.state().unchecked.contains(&7));
}

#[test]
fn a_card_with_no_commits_fails_before_the_reviewer_as_it_did() {
    let fakes = Fakes::new();
    let mut engine = built(&fakes);
    fakes.worktrees.set_branch_state(&[], 0);
    fakes.worktrees.set_diff("");

    prove(&mut engine);

    let run = last_run(&engine);
    assert_eq!(run.failure, Some(FailureClass::Wrong), "{:?}", run.explanation);
    assert!(run.explanation.unwrap().contains("no commits"));
    assert_eq!(run.review.unwrap().status, ReviewStatus::Skipped);
    assert_eq!(requests(&fakes), 1, "only the build");
}

#[test]
fn the_block_is_read_strictly_and_the_last_one_wins() {
    let block = |json: &str| format!("```factory-review\n{json}\n```");
    let pass = block(r#"{"findings": []}"#);
    let fail = block(r#"{"findings": [{"where": "a.rs:1", "tried": "x", "happened": "y"}]}"#);

    assert!(parse_review("I found nothing to say in ```factory-review form").is_none());
    assert!(parse_review(&pass).unwrap().unwrap().findings.is_empty());
    assert_eq!(parse_review(&format!("{pass}\nOn reflection:\n{fail}")).unwrap().unwrap().findings.len(), 1);
    for broken in [
        block(r#"{"criteria": [], "lines": []}"#),
        block(r#"{"criteria": [{"number": 1, "answer": "maybe"}], "findings": []}"#),
        block(r#"{"findings": [{"where": "a.rs:1", "tried": "x"}]}"#),
        block(r#"{"findings": [{"where": " ", "tried": "x", "happened": "y"}]}"#),
        format!("{pass}\n```factory-review\n{{\"findings\": ["),
    ] {
        assert!(parse_review(&broken).unwrap().is_err(), "{broken}");
    }
}

#[test]
fn after_a_review_is_cut_off_the_old_pass_is_not_sent_and_it_is_proved_again() {
    let fakes = Fakes::new();
    fakes.repo.put("factory.toml", &format!("{TOML}\n[autopilot]\nopen_pull_request = true\n"));
    fakes.repo.put("blueprint.toml", &reviewing_blueprint());
    put_card(&fakes);
    let mut engine = Engine::new(fakes.ports(100)).unwrap();
    engine.register_proof_runner(Arc::new(Shots));
    script(&fakes, ScriptedRun::clean("b", &["Built"], 0.1, 1));
    engine.dispatch(Command::StartRun { card: 7, repo: "/repo".into(), prompt: None }).unwrap();
    engine.dispatch(Command::MoveCard { card: 7, to: Phase::new("Checks"), by: Mover::Agent }).unwrap();
    nothing_found(&fakes);
    prove(&mut engine);
    let _lost = engine.start_proving(7, "/repo").unwrap();
    drop(engine);
    let mut engine = Engine::new(fakes.ports(200)).unwrap();
    engine.register_proof_runner(Arc::new(Shots));
    engine.dispatch(Command::ConnectFolder { folder: "/repo".into() }).unwrap();

    engine.take_ready_jobs();
    assert!(fakes.github.pull_requests().is_empty(), "the old pass does not count");

    finds_a_problem(&fakes);
    prove(&mut engine);

    assert_eq!(page(&engine).proving.unwrap().runs.len(), 2, "{:#?}", timeline(&engine));
    assert_eq!(last_run(&engine).review.unwrap().status, ReviewStatus::Failed);
    assert!(fakes.github.pull_requests().is_empty());
}

const E2E: &str = "\n[review]\ne2e = \"pnpm e2e\"\n";

/// Card 7 in Checks in a project that names an end-to-end suite.
fn built_with_suite(fakes: &Fakes) -> Engine {
    let engine = built(fakes);
    fakes.repo.put("factory.toml", &format!("{TOML}{E2E}"));
    engine
}

fn suite(engine: &Engine) -> CheckResult {
    last_run(engine).review.unwrap().e2e.unwrap()
}

fn prompt_of_last_request(fakes: &Fakes) -> String {
    fakes.agent.requests.lock().unwrap().last().unwrap().prompt.clone()
}

#[test]
fn the_board_runs_the_suite_before_the_reviewer_and_hands_it_the_result_and_log() {
    let fakes = Fakes::new();
    let mut engine = built_with_suite(&fakes);
    fakes.worktrees.script_check("pnpm e2e", true, "12 journeys walked");
    nothing_found(&fakes);

    prove(&mut engine);

    let run = last_run(&engine);
    assert!(run.passed, "{:?}", run.explanation);
    assert_eq!(suite(&engine).status, ResultStatus::Passed);
    assert!(fakes.worktrees.commands().iter().any(|c| c.ends_with(": pnpm e2e")));
    let request = fakes.agent.requests.lock().unwrap().last().unwrap().clone();
    assert!(request.prompt.contains("It passed") && request.prompt.contains("12 journeys walked"), "{}", request.prompt);
    assert!(request.gate.proof_readable.iter().any(|p| p == "/fake-proof/card-7/run-1/review/e2e.log"));
    assert!(fakes.proof.text(7, 1, "review/e2e.log").unwrap().contains("12 journeys walked"));
    assert!(said(&engine, "End-to-end suite passed."), "{:?}", timeline(&engine));
}

#[test]
fn a_failing_suite_is_a_failed_review_whatever_the_reviewer_says() {
    let fakes = Fakes::new();
    let mut engine = built_with_suite(&fakes);
    fakes.worktrees.script_check("pnpm e2e", false, "checkout journey: button never appeared");
    nothing_found(&fakes);

    prove(&mut engine);

    let run = last_run(&engine);
    assert!(!run.passed);
    assert_eq!(run.failure, Some(FailureClass::Wrong));
    assert_eq!(suite(&engine).status, ResultStatus::Failed);
    let review = run.review.unwrap();
    assert_eq!(review.status, ReviewStatus::Failed);
    assert_eq!(review.findings.len(), 1);
    assert!(review.findings[0].happened.contains("button never appeared"), "{:?}", review.findings);
    assert_eq!(page(&engine).proving.unwrap().retries_used, 1);
    assert!(prompt_of_last_request(&fakes).contains("It failed"));
}

#[test]
fn a_failing_suite_stays_failed_when_the_reviewer_adds_findings_or_gives_no_verdict() {
    for answer in [ScriptedRun::reviewing(&[SHOWN], &[FINDING], 0.3), ScriptedRun::clean("r", &["hm"], 0.3, 1)] {
        let fakes = Fakes::new();
        let mut engine = built_with_suite(&fakes);
        fakes.worktrees.script_check("pnpm e2e", false, "journey broke");
        let found = answer.messages.iter().any(|m| matches!(m, AgentMessage::Review(_)));
        script(&fakes, answer);

        prove(&mut engine);

        let run = last_run(&engine);
        assert_eq!(run.failure, Some(FailureClass::Wrong));
        let review = run.review.unwrap();
        assert_eq!(review.status, ReviewStatus::Failed);
        assert!(review.findings[0].happened.contains("journey broke"));
        assert_eq!(review.findings.len(), if found { 2 } else { 1 });
    }
}

#[test]
fn a_suite_that_cannot_start_is_an_environment_failure_with_no_retry_and_no_reviewer() {
    let fakes = Fakes::new();
    let mut engine = built_with_suite(&fakes);
    fakes.worktrees.script_unstartable("pnpm e2e");

    prove(&mut engine);

    let run = last_run(&engine);
    assert_eq!(run.failure, Some(FailureClass::Environment));
    let review = run.review.unwrap();
    assert_eq!(review.status, ReviewStatus::NoVerdict);
    assert!(review.reason.contains("could not start") && review.reason.contains("pnpm e2e"), "{}", review.reason);
    assert_eq!(page(&engine).proving.unwrap().retries_used, 0);
    assert_eq!(card_at(&engine), (Phase::new("Checks"), Status::NeedsYou));
    assert_eq!(requests(&fakes), 1, "the build only");
}

#[test]
fn a_suite_that_times_out_stops_with_no_retry_and_no_reviewer() {
    let fakes = Fakes::new();
    let mut engine = built_with_suite(&fakes);
    fakes.worktrees.script_timeout("pnpm e2e");

    prove(&mut engine);

    assert_eq!(last_run(&engine).failure, Some(FailureClass::Environment));
    let review = last_run(&engine).review.unwrap();
    assert!(review.reason.contains("did not finish"), "{}", review.reason);
    assert_eq!(page(&engine).proving.unwrap().retries_used, 0);
    assert_eq!(card_at(&engine), (Phase::new("Checks"), Status::NeedsYou));
}

#[test]
fn with_no_suite_configured_that_part_is_shown_as_skipped() {
    let fakes = Fakes::new();
    let mut engine = built(&fakes);
    nothing_found(&fakes);

    prove(&mut engine);

    assert!(last_run(&engine).passed);
    assert_eq!(suite(&engine).status, ResultStatus::Skipped);
    assert!(said(&engine, "End-to-end suite skipped: No end-to-end command is configured"), "{:?}", timeline(&engine));
    assert!(prompt_of_last_request(&fakes).contains("No end-to-end command is configured"));
}

#[test]
fn the_reviewer_is_given_the_changed_test_files_to_audit() {
    let fakes = Fakes::new();
    let mut engine = built(&fakes);
    fakes.repo.put(
        "factory.toml",
        &format!("{TOML}\n[proof.behaviour]\ntest = \"cargo test\"\ntest_paths = [\"checks/**\"]\n"),
    );
    fakes.worktrees.set_changed_files(&["src/export.rs", "tests/export.rs", "src/ui/Export.test.tsx", "checks/export.rb"]);
    nothing_found(&fakes);

    prove(&mut engine);

    let prompt = prompt_of_last_request(&fakes);
    let listed = prompt.split("=== CHANGED TEST FILES ===").nth(1).unwrap().split("===").next().unwrap();
    for file in ["tests/export.rs", "src/ui/Export.test.tsx", "checks/export.rb"] {
        assert!(listed.contains(file), "{listed}");
    }
    assert!(!listed.contains("src/export.rs"), "{listed}");
    for audit in ["assert nothing", "copy the implementation", "skip the case that matters"] {
        assert!(prompt.contains(audit), "{prompt}");
    }
}

#[test]
fn the_suite_command_is_checked_like_the_projects_other_commands() {
    for (line, why) in [("e2e = \"  \"", "empty"), ("e2e = \"API_TOKEN=abc123 pnpm e2e\"", "secret")] {
        let text = format!("[repo]\nbase_branch = \"main\"\n\n[review]\n{line}\n");
        let problems = factory_board_engine::config::describe(&factory_board_engine::config::parse(&text).unwrap_err());
        assert!(problems.contains("line 5") && problems.contains(why), "{problems}");
    }
}

// Overriding a failed review.

/// Card 7 in Checks after a run the reviewer failed: the founder has moved it back to override.
fn review_failed(fakes: &Fakes) -> Engine {
    let mut engine = built(fakes);
    finds_a_problem(fakes);
    prove(&mut engine);
    engine.dispatch(Command::MoveCard { card: 7, to: Phase::new("Checks"), by: Mover::Founder }).unwrap();
    engine
}

fn override_review(engine: &mut Engine, run: u32) -> Result<Vec<Event>, EngineError> {
    engine.dispatch(Command::OverrideReview { card: 7, run, note: "An empty board is never exported".into() })
}

#[test]
fn a_person_overrides_a_failed_review_and_the_run_passes_with_the_note_on_record() {
    let fakes = Fakes::new();
    let mut engine = review_failed(&fakes);

    override_review(&mut engine, 1).unwrap();

    let run = last_run(&engine);
    assert!(run.passed, "{:?}", run.explanation);
    assert_eq!((run.failure, run.explanation.clone()), (None, None));
    let review = run.review.unwrap();
    assert_eq!(review.status, ReviewStatus::Failed, "the finding is kept");
    assert_eq!(review.overridden.unwrap().note, "An empty board is never exported");
    assert!(said(&engine, "You overrode the failed review of run 1: An empty board is never exported"), "{:?}", timeline(&engine));
    assert!(!engine.state().unchecked.contains(&7));
    assert_eq!(page(&engine).proving.unwrap().feedback, None, "nothing is left to fix");
    let proved = &page(&engine).criteria[0];
    assert!(proved.evidence.is_some(), "what was shown is proved: {proved:?}");
}

fn refusal(engine: &mut Engine, run: u32) -> String {
    let before = engine.state().clone();
    let why = override_review(engine, run).expect_err("refused").to_string();
    assert_eq!(*engine.state(), before, "nothing changes on a refusal");
    why
}

#[test]
fn only_a_failed_review_can_be_overridden_once_and_with_a_note() {
    let fakes = Fakes::new();
    let mut engine = review_failed(&fakes);

    let blank = engine.dispatch(Command::OverrideReview { card: 7, run: 1, note: "  ".into() }).unwrap_err().to_string();
    assert!(blank.contains("note"), "{blank}");
    override_review(&mut engine, 1).unwrap();
    assert!(refusal(&mut engine, 1).contains("already overridden"));
    assert!(refusal(&mut engine, 9).contains("no Checks run 9"));

    nothing_found(&fakes);
    prove(&mut engine);
    assert!(refusal(&mut engine, 2).contains("did not fail"), "a pass");

}

#[test]
fn a_review_with_no_verdict_cannot_be_overridden_even_when_the_suite_also_failed() {
    for suite_fails in [false, true] {
        let fakes = Fakes::new();
        let mut engine = built_with_suite(&fakes);
        fakes.worktrees.script_check("pnpm e2e", !suite_fails, "journey");
        script(&fakes, ScriptedRun::clean("r", &["hm"], 0.3, 1));
        prove(&mut engine);
        if suite_fails {
            engine.dispatch(Command::MoveCard { card: 7, to: Phase::new("Checks"), by: Mover::Founder }).unwrap();
        }

        let why = refusal(&mut engine, 1);

        assert!(why.contains(if suite_fails { "nobody has read this work" } else { "did not fail" }), "{why}");
        assert!(engine.state().unchecked.contains(&7));
    }
}

#[test]
fn a_review_is_not_overridden_while_the_card_is_running() {
    let fakes = Fakes::new();
    let mut engine = review_failed(&fakes);
    let _going = engine.start_proving(7, "/repo").unwrap();

    assert!(refusal(&mut engine, 1).contains("running"));
}

#[test]
fn only_the_latest_runs_review_can_be_overridden() {
    let fakes = Fakes::new();
    let mut engine = review_failed(&fakes);
    finds_a_problem(&fakes);
    prove(&mut engine);

    assert!(refusal(&mut engine, 1).contains("not the latest"));
}

#[test]
fn a_review_of_work_an_agent_has_since_changed_cannot_be_overridden() {
    let fakes = Fakes::new();
    let mut engine = built(&fakes);
    finds_a_problem(&fakes);
    prove(&mut engine);
    script(&fakes, ScriptedRun::clean("build-session", &["Fixed"], 0.1, 1));
    engine.dispatch(Command::ResumeRun { card: 7, repo: "/repo".into() }).unwrap();
    engine.dispatch(Command::MoveCard { card: 7, to: Phase::new("Checks"), by: Mover::Founder }).unwrap();

    assert!(refusal(&mut engine, 1).contains("changed since run 1"));
}

#[test]
fn a_card_sent_back_is_moved_to_its_checks_before_the_override() {
    let fakes = Fakes::new();
    let mut engine = built(&fakes);
    finds_a_problem(&fakes);
    prove(&mut engine);

    assert!(refusal(&mut engine, 1).contains("move it to Checks"));
}

#[test]
fn an_override_releases_a_card_the_retry_limit_stopped() {
    let fakes = Fakes::new();
    let mut engine = built(&fakes);
    fakes.repo.put("factory.toml", &TOML.replace("retries = 2", "retries = 0"));
    finds_a_problem(&fakes);
    prove(&mut engine);
    assert_eq!(card_at(&engine), (Phase::new("Checks"), Status::NeedsYou));

    override_review(&mut engine, 1).unwrap();

    assert_eq!(card_at(&engine), (Phase::new("Checks"), Status::NeedsYou), "ready to send to review");
    assert_eq!(page(&engine).proving.unwrap().stopped, None);
    assert!(!refused_for_checks(&mut engine));
}

#[test]
fn a_new_proving_run_starts_without_the_override() {
    let fakes = Fakes::new();
    let mut engine = review_failed(&fakes);
    override_review(&mut engine, 1).unwrap();

    finds_a_problem(&fakes);
    prove(&mut engine);

    let run = last_run(&engine);
    assert!(!run.passed);
    assert_eq!(run.review.unwrap().overridden, None);
    assert!(engine.state().unchecked.contains(&7));
}

#[test]
fn no_agent_can_override_a_review() {
    let fakes = Fakes::new();
    let mut engine = review_failed(&fakes);
    engine.dispatch(Command::ConnectFolder { folder: "/repo".into() }).unwrap();

    for actor in [Actor::Orchestrator, Actor::Worker { card: 7 }] {
        let input = serde_json::json!({ "card": 7, "run": 1, "note": "fine" }).to_string();
        let events = engine.dispatch(Command::ToolCall { actor, tool: "override_review".into(), input }).unwrap();
        assert!(events.iter().any(|e| matches!(e, Event::ToolAnswered { is_error: true, .. })), "{events:?}");
    }

    assert_eq!(last_run(&engine).review.unwrap().overridden, None);
    assert!(!last_run(&engine).passed);
}

// Pull requests over a failed review.

const SENDS: &str = "\n[autopilot]\nopen_pull_request = true\n";

/// Card 7 in Checks, with the Orchestrator allowed to send pull requests.
fn built_to_send(fakes: &Fakes) -> Engine {
    let mut engine = built(fakes);
    fakes.repo.put("factory.toml", &format!("{TOML}{SENDS}"));
    engine.dispatch(Command::ConnectFolder { folder: "/repo".into() }).unwrap();
    engine
}

fn pushes(fakes: &Fakes) -> usize {
    fakes.github.pushes().len()
}

#[test]
fn the_pull_request_is_opened_only_once_a_failed_review_is_overridden() {
    let fakes = Fakes::new();
    let mut engine = built_to_send(&fakes);
    finds_a_problem(&fakes);
    prove(&mut engine);
    engine.dispatch(Command::MoveCard { card: 7, to: Phase::new("Checks"), by: Mover::Founder }).unwrap();

    run_on(&mut engine);
    assert!(fakes.github.pull_requests().is_empty(), "{:?}", timeline(&engine));

    override_review(&mut engine, 1).unwrap();
    run_on(&mut engine);
    assert_eq!(fakes.github.pull_requests().len(), 1, "{:?}", timeline(&engine));
}

#[test]
fn a_passed_review_does_not_block_the_orchestrators_pull_request() {
    let fakes = Fakes::new();
    let mut engine = built(&fakes);
    fakes.repo.put("factory.toml", &format!("{TOML}{SENDS}"));
    engine.dispatch(Command::ConnectFolder { folder: "/repo".into() }).unwrap();
    nothing_found(&fakes);
    prove(&mut engine);

    run_on(&mut engine);

    assert_eq!(fakes.github.pull_requests().len(), 1, "{:?}", timeline(&engine));
}

#[test]
fn the_pull_request_is_updated_only_once_a_failed_review_is_overridden() {
    let fakes = Fakes::new();
    let mut engine = built_to_send(&fakes);
    nothing_found(&fakes);
    prove(&mut engine);
    run_on(&mut engine);
    let review = fakes.github.pull_requests().len() as u64;
    assert_eq!(review, 1, "{:?}", timeline(&engine));
    let number = *engine.state().pull_requests.keys().next().unwrap();
    engine.dispatch(Command::RequestChanges { card: number, note: "Tidy it".into() }).unwrap();
    script(&fakes, ScriptedRun::clean("build-session", &["Tidied"], 0.1, 1));
    engine.dispatch(Command::ResumeRun { card: 7, repo: "/repo".into() }).unwrap();
    engine.dispatch(Command::MoveCard { card: 7, to: Phase::new("Checks"), by: Mover::Agent }).unwrap();
    finds_a_problem(&fakes);
    prove(&mut engine);
    engine.dispatch(Command::MoveCard { card: 7, to: Phase::new("Checks"), by: Mover::Founder }).unwrap();
    let before = pushes(&fakes);

    run_on(&mut engine);
    assert_eq!(pushes(&fakes), before, "{:?}", timeline(&engine));

    override_review(&mut engine, 2).unwrap();
    run_on(&mut engine);
    assert_eq!(pushes(&fakes), before + 1, "{:?}", timeline(&engine));
}

fn move_to(engine: &mut Engine, phase: &str) -> Vec<Event> {
    engine.dispatch(Command::MoveCard { card: 7, to: Phase::new(phase), by: Mover::Founder }).unwrap()
}

/// Why the founder may not move the card to Review, if they may not.
fn refused_at_review(engine: &mut Engine) -> Option<String> {
    let from = card_at(engine).0;
    let events = move_to(engine, "Review");
    let why = events.iter().find_map(|e| match e {
        Event::MoveRefused { reason, .. } => Some(reason.clone()),
        _ => None,
    });
    assert_eq!(card_at(engine).0 == from, why.is_some(), "{events:?}");
    why
}

/// Whether the guard lets this run make this call.
fn allowed(request: &RunRequest, tool: &str, input: serde_json::Value) -> bool {
    let raw = serde_json::json!({ "tool_name": tool, "tool_input": input }).to_string();
    guard(&request.gate, &raw) == GateVerdict::Allow
}

fn last_request(fakes: &Fakes) -> RunRequest {
    fakes.agent.requests.lock().unwrap().last().unwrap().clone()
}

#[test]
fn the_reviewer_may_read_this_runs_proof_folder_and_no_earlier_one() {
    let fakes = Fakes::new();
    let mut engine = built(&fakes);
    finds_a_problem(&fakes);
    prove(&mut engine);
    move_to(&mut engine, "Checks");
    nothing_found(&fakes);
    prove(&mut engine);

    let request = last_request(&fakes);
    for name in ["ui/a.txt", "checks/01-build.log"] {
        let now = format!("/fake-proof/card-7/run-2/{name}");
        assert!(allowed(&request, "Read", serde_json::json!({ "file_path": now })), "{name}");
        assert!(request.prompt.contains(&now), "the reviewer is told about {name}: {}", request.prompt);
        let before = format!("/fake-proof/card-7/run-1/{name}");
        assert!(!allowed(&request, "Read", serde_json::json!({ "file_path": before })), "{name}");
    }
    assert!(!allowed(&request, "Grep", serde_json::json!({ "pattern": "x", "path": "/fake-proof/card-7" })));
}

/// The builder's transcript and memory live under the agent's home, where a search from above
/// would reach them as well as a direct read.
#[test]
fn the_reviewer_reads_only_the_worktree_and_their_evidence() {
    let fakes = Fakes::new();
    let mut engine = built(&fakes);
    nothing_found(&fakes);

    prove(&mut engine);

    let requests = fakes.agent.requests.lock().unwrap().clone();
    let [_, reviewer] = &requests[..] else { panic!("build, reviewer: {}", requests.len()) };
    for request in [reviewer] {
        let cwd = &request.cwd;
        for (tool, input) in [
            ("Read", serde_json::json!({ "file_path": format!("{cwd}/src/export.rs") })),
            ("Read", serde_json::json!({ "file_path": "src/export.rs" })),
            ("Grep", serde_json::json!({ "pattern": "/api/users" })),
            ("Glob", serde_json::json!({ "pattern": "**/*.rs" })),
        ] {
            assert!(allowed(request, tool, input.clone()), "{tool} {input}");
        }
        for (tool, input) in [
            ("Read", serde_json::json!({ "file_path": "/Users/sam/.claude/projects/x/session.jsonl" })),
            ("Read", serde_json::json!({ "file_path": "/Users/sam/.claude/projects/x/memory/MEMORY.md" })),
            ("Grep", serde_json::json!({ "pattern": "BUILDER", "path": "/Users/sam" })),
            ("Grep", serde_json::json!({ "pattern": "BUILDER", "path": "/" })),
            ("Grep", serde_json::json!({ "pattern": "BUILDER", "path": "~" })),
            ("Glob", serde_json::json!({ "pattern": "/Users/sam/**/*.jsonl" })),
            ("Glob", serde_json::json!({ "pattern": "../../**/*.jsonl" })),
            ("LS", serde_json::json!({ "path": ".." })),
        ] {
            assert!(!allowed(request, tool, input.clone()), "{tool} {input}");
        }
    }
}

#[test]
fn notes_pass_the_card_and_stay_out_of_the_next_build_prompt() {
    let fakes = Fakes::new();
    let mut engine = built(&fakes);
    let mut run = ScriptedRun::reviewing(&[SHOWN], &[FINDING], 0.3);
    for m in &mut run.messages {
        if let AgentMessage::Review(Ok(answer)) = m {
            answer.findings[0].note = true;
        }
    }
    script(&fakes, run);

    prove(&mut engine);

    let run = last_run(&engine);
    assert!(run.passed, "{:?}", run.explanation);
    let review = run.review.unwrap();
    assert_eq!(review.status, ReviewStatus::Passed);
    assert_eq!(review.reason, "Nothing that has to be fixed.");
    assert_eq!(review.findings.len(), 1, "kept for the founder to read");
    assert!(said(&engine, "Reviewer noted: src/export.rs:3"), "{:?}", timeline(&engine));
    assert!(!engine.state().unchecked.contains(&7));
}

fn reviewing(findings: &[(&str, bool, Option<u32>)]) -> ScriptedRun {
    let words: Vec<(&str, &str, &str)> = findings.iter().map(|f| (f.0, "Looked", f.0)).collect();
    let mut run = ScriptedRun::reviewing(&[SHOWN], &words, 0.3);
    for m in &mut run.messages {
        if let AgentMessage::Review(Ok(answer)) = m {
            for (finding, (_, test, earlier)) in answer.findings.iter_mut().zip(findings) {
                finding.test = *test;
                finding.earlier = *earlier;
            }
        }
    }
    run
}

/// Card 7 reviewed once, sent back for one finding, rebuilt and waiting to be proved again.
fn rebuilt_after_a_finding(fakes: &Fakes) -> Engine {
    let mut engine = built(fakes);
    finds_a_problem(fakes);
    prove(&mut engine);
    script(fakes, ScriptedRun::clean("build-session", &["Fixed it"], 0.1, 3));
    engine.dispatch(Command::ResumeRun { card: 7, repo: "/repo".into() }).unwrap();
    engine.dispatch(Command::MoveCard { card: 7, to: Phase::new("Checks"), by: Mover::Agent }).unwrap();
    engine
}

#[test]
fn a_second_review_is_told_what_the_first_one_asked_for() {
    let fakes = Fakes::new();
    let mut engine = rebuilt_after_a_finding(&fakes);
    nothing_found(&fakes);

    prove(&mut engine);

    let prompt = prompt_of_last_request(&fakes);
    assert!(prompt.contains("=== EARLIER FINDINGS ===\n1. src/export.rs:3: No file is written"), "{prompt}");
}

#[test]
fn a_new_wish_about_tests_on_a_second_review_does_not_send_the_card_back() {
    let fakes = Fakes::new();
    let mut engine = rebuilt_after_a_finding(&fakes);
    script(&fakes, reviewing(&[("tests/export.rs: the button is never clicked", true, None)]));

    prove(&mut engine);

    let run = last_run(&engine);
    assert!(run.passed, "{:?}", run.explanation);
    assert!(run.review.unwrap().findings[0].note, "kept for the founder to read");
}

#[test]
fn a_second_review_still_fails_an_open_finding_and_a_new_fault_in_the_product() {
    for finding in [("tests/export.rs: still asserts nothing", true, Some(1)), ("src/export.rs:9 loses rows", false, None)] {
        let fakes = Fakes::new();
        let mut engine = rebuilt_after_a_finding(&fakes);
        script(&fakes, reviewing(&[finding]));

        prove(&mut engine);

        assert!(!last_run(&engine).passed, "{finding:?}");
    }
}

#[test]
fn the_first_review_still_sends_a_card_back_for_an_empty_test() {
    let fakes = Fakes::new();
    let mut engine = built(&fakes);
    script(&fakes, reviewing(&[("tests/export.rs: asserts nothing", true, None)]));

    prove(&mut engine);

    assert!(!last_run(&engine).passed);
}

#[test]
fn the_builder_is_told_what_the_reviewer_will_send_back() {
    let fakes = Fakes::new();
    let _engine = built(&fakes);

    let build = fakes.agent.requests.lock().unwrap().first().unwrap().prompt.clone();

    assert!(build.contains("Only these send the work back"), "{build}");
    assert!(build.contains("Criterion 1: before and after screenshots"), "{build}");
}

#[test]
fn an_earlier_number_written_as_a_list_or_text_does_not_lose_the_review() {
    for (written, read) in [("[2, 3]", Some(2)), ("\"1\"", Some(1)), ("[]", None), ("null", None), ("4", Some(4))] {
        let json = format!(r#"{{"findings": [{{"where": "a.rs:1", "tried": "t", "happened": "h", "earlier": {written}}}]}}"#);
        assert_eq!(parsed(&json).unwrap().findings[0].earlier, read, "{written}");
    }
}

const OWN_REVIEWER: &str = "---\nmodel: reviewer-model\nseverities: blocker, remark\nsend_back: blocker\n---\n## Sends the work back\n\nONLY DATA LOSS SENDS THE WORK BACK.\n\n## Notes\n\nREMARKS ARE STYLE.\n";

#[test]
fn the_reviewer_and_the_builder_read_what_sends_work_back_from_the_project() {
    let fakes = Fakes::new();
    fakes.repo.put(".claude/rubrics/reviewer.md", OWN_REVIEWER);
    let mut engine = built(&fakes);
    nothing_found(&fakes);

    prove(&mut engine);

    let requests = fakes.agent.requests.lock().unwrap();
    let (builder, reviewer) = (&requests.first().unwrap().prompt, requests.last().unwrap());
    assert!(builder.contains("ONLY DATA LOSS SENDS THE WORK BACK."), "{builder}");
    assert!(!builder.contains("lets someone do what they must not"), "{builder}");
    for told in ["ONLY DATA LOSS SENDS THE WORK BACK.", "REMARKS ARE STYLE.", "A blocker sends the work back", "Everything else is a remark"] {
        assert!(reviewer.prompt.contains(told), "missing {told}: {}", reviewer.prompt);
    }
    assert!(reviewer.prompt.contains("factory-review"), "the answer's format stays the board's");
    assert_eq!(reviewer.model.as_deref(), Some("reviewer-model"));
}

#[test]
fn with_no_file_the_reviewer_is_told_what_it_was_told_before() {
    let fakes = Fakes::new();
    let mut engine = built(&fakes);
    nothing_found(&fakes);

    prove(&mut engine);

    let requests = fakes.agent.requests.lock().unwrap();
    for prompt in [&requests.first().unwrap().prompt, &requests.last().unwrap().prompt] {
        assert!(prompt.contains("Only these send the work back: the change does something wrong or loses data"), "{prompt}");
    }
    assert!(requests.last().unwrap().prompt.contains("A finding sends the work back to be rebuilt"));
}

#[test]
fn a_reviewer_file_the_board_cannot_act_on_stops_the_review_with_the_fix() {
    let fakes = Fakes::new();
    fakes.repo.put(".claude/rubrics/reviewer.md", "---\nseverities: blocker\nsend_back: blocker\n---\n## Sends the work back\n\nData loss.\n");
    let mut engine = built(&fakes);

    prove(&mut engine);

    let review = last_run(&engine).review.unwrap();
    assert_eq!(review.status, ReviewStatus::NoVerdict);
    assert!(review.reason.contains("reviewer was not started") && review.reason.contains("Fix:"), "{}", review.reason);
}

/// The default Blueprint with a second building step, Polish, after Build.
fn with_polish() -> String {
    format!("{DEFAULT_BLUEPRINT}\n[[blueprints.software.steps]]\nname = \"Polish\"\n")
}

/// Card 7 through Build and Polish and in Checks.
fn polished(fakes: &Fakes) -> Engine {
    fakes.repo.put("factory.toml", TOML);
    fakes.repo.put("blueprint.toml", &with_polish());
    put_card(fakes);
    let mut engine = Engine::new(fakes.ports(100)).unwrap();
    engine.register_proof_runner(Arc::new(Shots));
    for session in ["build-session", "polish-session"] {
        script(fakes, ScriptedRun::clean(session, &["Done"], 0.1, 1));
        engine.dispatch(Command::StartRun { card: 7, repo: "/repo".into(), prompt: None }).unwrap();
    }
    assert_eq!(card_at(&engine).0, Phase::new("Polish"));
    move_to(&mut engine, "Checks");
    engine
}

fn proves_and_passes(fakes: &Fakes, engine: &mut Engine) {
    nothing_found(fakes);
    prove(engine);
    assert!(last_run(engine).passed, "{:?}", last_run(engine).explanation);
}

#[test]
fn work_in_any_step_after_a_passing_review_needs_a_review_again() {
    for step in ["Build", "Polish"] {
        let fakes = Fakes::new();
        let mut engine = polished(&fakes);
        proves_and_passes(&fakes, &mut engine);
        move_to(&mut engine, step);
        script(&fakes, ScriptedRun::clean("rework-session", &["Changed it"], 0.1, 1));
        engine.dispatch(Command::ResumeRun { card: 7, repo: "/repo".into() }).unwrap();

        let why = refused_at_review(&mut engine).expect("the rework has not been reviewed");
        assert!(why.contains("Checks"), "{why}");
        assert!(engine.dispatch(Command::OpenPullRequest { card: 7, repo: "/repo".into() }).is_err());

        move_to(&mut engine, "Checks");
        proves_and_passes(&fakes, &mut engine);
        assert_eq!(refused_at_review(&mut engine), None);
    }
}

#[test]
fn moving_past_a_failed_review_does_not_drop_it() {
    let fakes = Fakes::new();
    let mut engine = polished(&fakes);
    finds_a_problem(&fakes);
    prove(&mut engine);
    assert_eq!(card_at(&engine).0, Phase::new("Polish"), "back to the step that worked on it last");

    for step in ["Build", "Polish", "Checks"] {
        move_to(&mut engine, step);
        assert!(refused_at_review(&mut engine).is_some(), "{step}");
    }

    proves_and_passes(&fakes, &mut engine);
    assert_eq!(refused_at_review(&mut engine), None);
}

#[test]
fn work_done_in_review_without_its_review_is_not_merged_or_moved_to_done() {
    let fakes = Fakes::new();
    let mut engine = built(&fakes);
    proves_and_passes(&fakes, &mut engine);
    assert_eq!(refused_at_review(&mut engine), None);
    let opened = engine.dispatch(Command::OpenPullRequest { card: 7, repo: "/repo".into() }).unwrap();
    let review = opened.iter().find_map(|e| match e {
        Event::PullRequestOpened { review, .. } => Some(*review),
        _ => None,
    });
    script(&fakes, ScriptedRun::clean("rework-session", &["Changed it"], 0.1, 1));
    engine.dispatch(Command::ResumeRun { card: 7, repo: "/repo".into() }).unwrap();

    let merged = engine.dispatch(Command::MergePullRequest { card: review.expect("opened"), repo: "/repo".into() });
    assert!(merged.unwrap_err().to_string().contains("checks"));
    let done = move_to(&mut engine, "Done");
    assert!(done.iter().any(|e| matches!(e, Event::MoveRefused { .. })), "{done:?}");

    move_to(&mut engine, "Checks");
    proves_and_passes(&fakes, &mut engine);
    assert_eq!(refused_at_review(&mut engine), None);
}

#[test]
fn the_card_page_says_when_a_failed_review_can_be_overridden() {
    let fakes = Fakes::new();
    let mut engine = built(&fakes);
    finds_a_problem(&fakes);
    prove(&mut engine);
    let says = |engine: &Engine| {
        let review = last_run(engine).review.unwrap();
        (review.can_override, review.override_in)
    };
    // The failed review sent the card back to Build.
    assert_eq!(says(&engine), (false, Some("Checks".to_string())));
    let why = override_review(&mut engine, 1).expect_err("not in Checks").to_string();
    assert!(why.contains("Checks"), "{why}");

    move_to(&mut engine, "Checks");
    assert_eq!(says(&engine), (true, None));

    override_review(&mut engine, 1).unwrap();
    assert_eq!(says(&engine), (false, None));
    assert_eq!(refused_at_review(&mut engine), None);
}
