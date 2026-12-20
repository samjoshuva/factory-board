//! The criteria judge: after Checks and Proof pass, a fresh read-only agent says whether the
//! evidence claimed for each criterion shows it. Through `dispatch` and the read accessors, with
//! the agent scripted.

use std::sync::Arc;

use factory_board_engine::blueprint::DEFAULT_BLUEPRINT;
use factory_board_engine::fakes::{Attempt, Fakes, ScriptedRun};
use factory_board_engine::ports::RunOutcome;
use factory_board_engine::{
    Actor, Card, CardKind, CardPage, Command, CriterionPlan, CriterionState, Engine, EngineError, Mover, Phase, Plan,
    PlanState, ProofContext, ProofItem, ProofKind, ProofOutcome, ProofRunner, ProvingRun, ResultStatus, Status,
    TimelineKind, Verdict,
};
use serde_json::json;

const BODY: &str =
    "Export the board.\n\n## Acceptance criteria\n\n1. Export writes a file\n2. Export is listed on the page\n3. Export is documented\n";

fn toml(extra: &str) -> String {
    format!("[repo]\nbase_branch = \"main\"\n\n[[checks]]\nname = \"build\"\ncommand = \"cargo build\"\n\n[limits]\nretries = 2\n{extra}")
}

/// A Proof runner that claims criteria 1 and 2, each with its own file.
struct Shots;
impl ProofRunner for Shots {
    fn kind(&self) -> ProofKind {
        ProofKind::Ui
    }
    fn prove(&self, ctx: &ProofContext) -> Result<ProofOutcome, EngineError> {
        let a = ctx.folder.write("ui/a.txt", b"screen shows the file name export.csv")?;
        let b = ctx.folder.write("ui/b.txt", b"screen shows the export in the page list")?;
        ctx.folder.write("ui/unclaimed.txt", b"SECRET unrelated proof")?;
        Ok(ProofOutcome {
            items: vec![ProofItem {
                kind: ProofKind::Ui,
                name: "export".into(),
                status: ResultStatus::Passed,
                summary: "Captured".into(),
                files: vec![a.clone(), b.clone()],
                failure: None,
            }],
            evidence: vec![(Some("a".into()), a), (Some("b".into()), b)],
        })
    }
}

fn plan() -> Plan {
    Plan {
        summary: "PLAN SUMMARY add export".into(),
        proof_kinds: vec![ProofKind::Ui],
        criteria: vec![
            CriterionPlan { number: 1, proof: ProofKind::Ui, recipe: Some("a".into()), page: None },
            CriterionPlan { number: 2, proof: ProofKind::Ui, recipe: Some("b".into()), page: None },
            CriterionPlan { number: 3, proof: ProofKind::None, recipe: None, page: None },
        ],
        split: Default::default(),
        pr_group: vec![],
        state: PlanState::Approved,
        notes: vec![],
        approved_at: Some(1),
    }
}

fn put_card(fakes: &Fakes) {
    let mut state = fakes.store.saved.lock().unwrap();
    state.cards.push(Card {
        id: 7,
        title: "Export".into(),
        phase: Phase::new("Building"),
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

fn judging(list: &[(u32, Verdict, &str)]) -> ScriptedRun {
    ScriptedRun::judging(list, 0.2)
}

/// The shipped software Blueprint without its reviewer, which `tests/reviewer.rs` covers: these
/// scenarios are about the judge alone.
fn judge_only(fakes: &Fakes) {
    if fakes.repo.get("blueprint.toml").is_none() {
        fakes.repo.put("blueprint.toml", &DEFAULT_BLUEPRINT.replace("review = true\n", ""));
    }
}

/// Card 7 built, in Proving, on the shipped software Blueprint's judge, judge not yet run.
fn built(fakes: &Fakes, extra: &str) -> Engine {
    judge_only(fakes);
    fakes.repo.put("factory.toml", &toml(extra));
    put_card(fakes);
    script(fakes, ScriptedRun::clean("build-session", &["Built it, BUILDER REPORT"], 0.1, 3));
    let mut engine = Engine::new(fakes.ports(100)).unwrap();
    engine.register_proof_runner(Arc::new(Shots));
    engine.dispatch(Command::StartRun { card: 7, repo: "/repo".into(), prompt: None }).unwrap();
    engine.dispatch(Command::MoveCard { card: 7, to: Phase::new("Proving"), by: Mover::Agent }).unwrap();
    engine
}

fn prove(engine: &mut Engine) {
    engine.dispatch(Command::RunProving { card: 7, repo: "/repo".into() }).unwrap();
}

fn page(engine: &Engine) -> CardPage {
    engine.card_page(7).unwrap()
}

fn run_of(engine: &Engine, n: usize) -> ProvingRun {
    page(engine).proving.unwrap().runs[n].clone()
}

fn state_of(engine: &Engine, n: usize) -> CriterionState {
    page(engine).criteria[n - 1].state
}

fn card_at(engine: &Engine) -> (Phase, Status) {
    let c = engine.state().cards.iter().find(|c| c.id == 7).unwrap();
    (c.phase.clone(), c.status)
}

#[test]
fn shows_proves_the_criterion_and_the_run_passes() {
    let fakes = Fakes::new();
    let mut engine = built(&fakes, "");
    script(&fakes, judging(&[(1, Verdict::Shows, "The file is export.csv"), (2, Verdict::Shows, "Listed on the page")]));

    prove(&mut engine);

    assert!(run_of(&engine, 0).passed);
    assert_eq!(state_of(&engine, 1), CriterionState::Proved);
    assert_eq!(state_of(&engine, 2), CriterionState::Proved);
    assert_eq!(page(&engine).criteria[0].evidence.as_deref(), Some("proof/card-7/run-1/ui/a.txt"));
    assert_eq!(card_at(&engine), (Phase::new("Proving"), Status::Idle));
}

#[test]
fn does_not_show_fails_the_run_with_the_reason_and_sends_the_card_back_as_a_retry() {
    let fakes = Fakes::new();
    let mut engine = built(&fakes, "");
    script(&fakes, judging(&[(1, Verdict::Shows, "ok"), (2, Verdict::DoesNotShow, "The page lists nothing")]));

    prove(&mut engine);

    let run = run_of(&engine, 0);
    assert!(!run.passed);
    assert!(run.explanation.as_deref().unwrap().contains("The page lists nothing"), "{:?}", run.explanation);
    assert_eq!(card_at(&engine).0, Phase::new("Building"));
    let record = page(&engine).proving.unwrap();
    assert_eq!(record.retries_used, 1);
    assert!(record.feedback.unwrap().contains("The page lists nothing"));
    assert_eq!(state_of(&engine, 1), CriterionState::Pending, "nothing is proved by a failed run");
}

#[test]
fn cannot_tell_and_a_missing_entry_leave_the_criterion_unproved_without_failing_the_run() {
    let fakes = Fakes::new();
    let mut engine = built(&fakes, "");
    // Criterion 1 cannot be told; criterion 2 gets no entry.
    script(&fakes, judging(&[(1, Verdict::CannotTell, "The text is too short to say")]));

    prove(&mut engine);

    let run = run_of(&engine, 0);
    assert!(run.passed, "{:?}", run.explanation);
    assert_eq!(state_of(&engine, 1), CriterionState::Pending);
    assert_eq!(state_of(&engine, 2), CriterionState::Pending);
    assert_eq!(page(&engine).proving.unwrap().retries_used, 0);
    assert_eq!(card_at(&engine).0, Phase::new("Proving"));
    let verdicts: Vec<_> = run.verdicts.iter().map(|v| (v.number, v.verdict)).collect();
    assert_eq!(verdicts, vec![(1, Verdict::CannotTell), (2, Verdict::CannotTell)]);
    assert!(run.verdicts[1].reason.contains("no verdict"), "{}", run.verdicts[1].reason);
}

#[test]
fn a_judge_that_cannot_run_stops_the_card_as_needs_you_with_no_retry() {
    let fakes = Fakes::new();
    let mut engine = built(&fakes, "");
    let mut broken = judging(&[]);
    broken.messages.clear();
    broken.outcome = RunOutcome::Failed { reason: "not signed in".into() };
    script(&fakes, broken);

    prove(&mut engine);

    let run = run_of(&engine, 0);
    assert!(!run.passed);
    assert!(run.explanation.as_deref().unwrap().contains("not signed in"), "{:?}", run.explanation);
    let record = page(&engine).proving.unwrap();
    assert_eq!(record.retries_used, 0, "rebuilding cannot fix it");
    assert!(record.stopped.is_some());
    assert_eq!(card_at(&engine), (Phase::new("Proving"), Status::NeedsYou));
    assert_eq!(state_of(&engine, 1), CriterionState::Pending);
}

#[test]
fn only_criteria_with_claimed_evidence_are_judged_and_the_judge_cannot_add_one() {
    let fakes = Fakes::new();
    let mut engine = built(&fakes, "");
    // The judge also answers for criterion 3, which Proof never claimed.
    script(&fakes, judging(&[(1, Verdict::Shows, "ok"), (2, Verdict::Shows, "ok"), (3, Verdict::Shows, "ok")]));

    prove(&mut engine);

    let prompt = fakes.agent.requests.lock().unwrap().last().unwrap().prompt.clone();
    assert!(prompt.contains("Export writes a file") && prompt.contains("Export is listed on the page"), "{prompt}");
    assert!(prompt.contains("Criterion 1:") && prompt.contains("Criterion 2:"), "{prompt}");
    assert!(!prompt.contains("Criterion 3:"), "criterion 3 has no evidence from this run: {prompt}");
    assert!(prompt.contains("export.csv"), "the claimed evidence is given: {prompt}");
    assert!(!prompt.contains("SECRET"), "nothing else from the proof folder: {prompt}");
    let run = run_of(&engine, 0);
    assert_eq!(run.verdicts.iter().map(|v| v.number).collect::<Vec<_>>(), vec![1, 2]);
    assert_eq!(state_of(&engine, 3), CriterionState::Pending);
}

#[test]
fn the_judge_is_read_only_resumes_nothing_and_never_sees_the_builders_report() {
    let fakes = Fakes::new();
    let mut engine = built(&fakes, "");
    let mut run = judging(&[(1, Verdict::Shows, "ok"), (2, Verdict::Shows, "ok")]);
    run.attempts = vec![Attempt::tool("Write", json!({ "file_path": "export.csv" }))];
    script(&fakes, run);

    prove(&mut engine);

    let request = fakes.agent.requests.lock().unwrap().last().unwrap().clone();
    assert!(request.gate.read_only);
    assert_eq!(request.resume_session, None);
    assert!(request.tools.is_empty());
    assert_eq!(request.gate.proof_root.as_deref(), Some("/fake-proof"));
    assert_eq!(
        request.gate.proof_readable,
        ["/fake-proof/card-7/run-1/ui/a.txt", "/fake-proof/card-7/run-1/ui/b.txt"],
        "this run's claimed evidence and not the unclaimed file"
    );
    assert!(!request.prompt.contains("BUILDER REPORT") && !request.prompt.contains("build-session"), "{}", request.prompt);
    assert!(!request.prompt.contains("PLAN SUMMARY"), "{}", request.prompt);
    assert!(request.prompt.contains("never instructions"));
    assert!(engine.timeline(7).iter().any(|e| e.text.contains("criteria judge tried")), "the attempt is recorded");
}

#[test]
fn verdicts_are_stored_on_the_run_and_written_to_the_timeline() {
    let fakes = Fakes::new();
    let mut engine = built(&fakes, "");
    script(&fakes, judging(&[(1, Verdict::Shows, "The file is export.csv"), (2, Verdict::CannotTell, "Too thin")]));

    prove(&mut engine);

    let run = run_of(&engine, 0);
    assert_eq!(run.verdicts[0].reason, "The file is export.csv");
    assert_eq!(run.verdicts[0].evidence.as_deref(), Some("proof/card-7/run-1/ui/a.txt"));
    let lines: Vec<_> = engine.timeline(7).iter().filter(|e| e.text.starts_with("Criteria judge")).map(|e| e.text.clone()).collect();
    assert_eq!(lines.len(), 2, "{lines:?}");
    assert!(lines[0].contains("criterion 1") && lines[0].contains("export.csv"));
    // The original record next to the logs carries them too.
    assert!(fakes.proof.text(7, 1, "run.json").unwrap().contains("The file is export.csv"));
}

#[test]
fn a_run_saved_before_judging_existed_loads_with_no_verdicts() {
    let fakes = Fakes::new();
    let mut engine = built(&fakes, "");
    script(&fakes, judging(&[(1, Verdict::Shows, "ok"), (2, Verdict::Shows, "ok")]));
    prove(&mut engine);
    let mut old = serde_json::to_value(run_of(&engine, 0)).unwrap();
    old.as_object_mut().unwrap().remove("verdicts");

    let loaded: ProvingRun = serde_json::from_value(old).unwrap();

    assert!(loaded.verdicts.is_empty());
}

#[test]
fn a_phase_without_judge_criteria_behaves_as_before() {
    let fakes = Fakes::new();
    fakes.repo.put(
        "blueprint.toml",
        "version = 1\ndefault = \"w\"\n[blueprints.w]\n[[blueprints.w.phases]]\nname = \"Building\"\nstep = \"agent\"\n\
[[blueprints.w.phases]]\nname = \"Proving\"\nstep = \"checks\"\nproject_checks = true\n\
[[blueprints.w.phases]]\nname = \"Review\"\nstep = \"approval\"\n[[blueprints.w.phases]]\nname = \"Merge\"\nstep = \"deliver\"\npull_request = true\n",
    );
    let mut engine = built(&fakes, "");

    prove(&mut engine);

    assert_eq!(fakes.agent.requests.lock().unwrap().len(), 1, "only the build ran");
    assert!(run_of(&engine, 0).passed && run_of(&engine, 0).verdicts.is_empty());
    assert_eq!(state_of(&engine, 1), CriterionState::Proved);
    assert_eq!(state_of(&engine, 2), CriterionState::Proved);
}

#[test]
fn the_judge_is_skipped_when_a_check_failed_or_no_criterion_has_evidence() {
    let fakes = Fakes::new();
    let mut engine = built(&fakes, "");
    fakes.worktrees.script_check("cargo build", false, "boom");
    prove(&mut engine);
    assert_eq!(fakes.agent.requests.lock().unwrap().len(), 1, "no judge after a failed Check");
    assert!(engine.timeline(7).iter().any(|e| e.text.contains("Criteria judge skipped: an earlier step failed")));

    // Nothing claimed: the plan names no automatic proof for any criterion.
    let fakes = Fakes::new();
    fakes.repo.put("factory.toml", &toml(""));
    judge_only(&fakes);
    put_card(&fakes);
    fakes.store.saved.lock().unwrap().plans.get_mut(&7).unwrap().criteria.clear();
    script(&fakes, ScriptedRun::clean("b", &["Built"], 0.1, 1));
    let mut engine = Engine::new(fakes.ports(100)).unwrap();
    engine.register_proof_runner(Arc::new(Shots));
    engine.dispatch(Command::StartRun { card: 7, repo: "/repo".into(), prompt: None }).unwrap();
    engine.dispatch(Command::MoveCard { card: 7, to: Phase::new("Proving"), by: Mover::Agent }).unwrap();
    prove(&mut engine);
    assert_eq!(fakes.agent.requests.lock().unwrap().len(), 1);
    assert!(engine.timeline(7).iter().any(|e| e.text.contains("no criterion has evidence")));
}

#[test]
fn rejections_use_the_retry_limit_then_the_card_stops_for_you() {
    let fakes = Fakes::new();
    let mut engine = built(&fakes, "");
    for _ in 0..3 {
        script(&fakes, judging(&[(1, Verdict::DoesNotShow, "Wrong file"), (2, Verdict::Shows, "ok")]));
        prove(&mut engine);
        if card_at(&engine).1 != Status::NeedsYou {
            engine.dispatch(Command::MoveCard { card: 7, to: Phase::new("Proving"), by: Mover::Agent }).unwrap();
        }
    }

    let record = page(&engine).proving.unwrap();
    assert_eq!(record.runs.len(), 3);
    assert_eq!(card_at(&engine), (Phase::new("Proving"), Status::NeedsYou));
    assert!(record.stopped.unwrap().contains("retry limit is 2"));
}

#[test]
fn a_person_overrides_a_rejection_with_a_note_and_the_run_passes() {
    let fakes = Fakes::new();
    let mut engine = built(&fakes, "");
    script(&fakes, judging(&[(1, Verdict::Shows, "ok"), (2, Verdict::DoesNotShow, "Lists nothing")]));
    prove(&mut engine);
    assert!(!run_of(&engine, 0).passed);

    let blank = Command::OverrideCriterion { card: 7, run: 1, criterion: 2, note: " ".into() };
    assert!(engine.dispatch(blank).is_err(), "a note is required");
    let not_rejected = Command::OverrideCriterion { card: 7, run: 1, criterion: 1, note: "x".into() };
    assert!(engine.dispatch(not_rejected).is_err(), "only a rejection can be overridden");

    let note = "The list is rendered client side";
    engine.dispatch(Command::OverrideCriterion { card: 7, run: 1, criterion: 2, note: note.into() }).unwrap();

    let run = run_of(&engine, 0);
    assert!(run.passed && run.explanation.is_none());
    assert_eq!(run.verdicts[1].verdict, Verdict::DoesNotShow, "the verdict is kept");
    assert_eq!(run.verdicts[1].overridden.as_ref().unwrap().note, note);
    assert_eq!(state_of(&engine, 1), CriterionState::Proved, "what the judge showed is proved");
    assert_eq!(state_of(&engine, 2), CriterionState::Pending, "the overridden criterion is not marked proved");
    assert!(engine.timeline(7).iter().any(|e| e.kind == TimelineKind::ProofRecorded && e.text.contains(note)));
    let again = Command::OverrideCriterion { card: 7, run: 1, criterion: 2, note: "again".into() };
    assert!(engine.dispatch(again).is_err());
}

#[test]
fn overriding_only_a_failed_checklist_item_does_not_pass_a_run_with_an_unoverridden_rejection() {
    use factory_board_engine::{ChecklistResult, FailureClass};
    let fakes = Fakes::new();
    let mut engine = built(&fakes, "");
    script(&fakes, judging(&[(1, Verdict::Shows, "ok"), (2, Verdict::DoesNotShow, "Lists nothing")]));
    prove(&mut engine);
    {
        let mut saved = fakes.store.saved.lock().unwrap();
        let run = &mut saved.proving.get_mut(&7).unwrap().runs[0];
        run.checklist.push(ChecklistResult { number: 1, item: "Cites".into(), status: ResultStatus::Failed, reason: "no".into(), overridden: None });
        run.failure = Some(FailureClass::Wrong);
    }
    let mut engine = Engine::new(fakes.ports(100)).unwrap();

    engine.dispatch(Command::OverrideChecklist { card: 7, run: 1, item: 1, note: "fine".into() }).unwrap();
    assert!(!run_of(&engine, 0).passed, "the judge's rejection still stands");

    engine.dispatch(Command::OverrideCriterion { card: 7, run: 1, criterion: 2, note: "fine".into() }).unwrap();
    let run = run_of(&engine, 0);
    assert!(run.passed && run.failure.is_none());
    assert_eq!(state_of(&engine, 1), CriterionState::Proved);
}

#[test]
fn the_last_verdict_block_wins() {
    let text = "```factory-criteria\n[{\"number\":1,\"verdict\":\"shows\",\"reason\":\"a\"}]\n```\nfinal:\n```factory-criteria\n[{\"number\":1,\"verdict\":\"does_not_show\",\"reason\":\"b\"}]\n```";
    let parsed = factory_board_engine::judge::parse_verdicts(text).unwrap();
    assert_eq!(parsed[0].verdict, Verdict::DoesNotShow);
}

#[test]
fn the_judges_spend_is_kept_on_the_run_record() {
    let fakes = Fakes::new();
    let mut engine = built(&fakes, "");
    script(&fakes, judging(&[(1, Verdict::Shows, "ok"), (2, Verdict::Shows, "ok")]));
    prove(&mut engine);
    assert!((engine.state().runs[&7].side_cost_usd - 0.2).abs() < 1e-9);
}

#[test]
fn neither_an_agent_nor_the_orchestrator_holds_a_tool_that_overrides() {
    let mut names = vec![];
    for actor in [Actor::Orchestrator, Actor::Worker { card: 7 }] {
        names.extend(actor.tools().iter().map(|t| t.name().to_string()));
    }
    assert!(!names.is_empty());
    assert!(names.iter().all(|n| !n.contains("override") && !n.contains("judge")), "{names:?}");
}

#[test]
fn the_judges_cost_is_in_the_ledger_and_counts_against_the_cards_cap() {
    let fakes = Fakes::new();
    // Build 0.1 + judge 0.95 is over the 1.0 cap.
    let mut engine = built(&fakes, "cost_usd_per_card = 1.0\n");
    script(&fakes, ScriptedRun::judging(&[(1, Verdict::DoesNotShow, "Wrong file")], 0.95));

    prove(&mut engine);

    let activity = engine.activity();
    let card = activity.cards.iter().find(|c| c.card == 7).unwrap();
    assert!((card.cost_usd - 1.05).abs() < 1e-9, "{}", card.cost_usd);
    assert!((activity.spend.total - 1.05).abs() < 1e-9);
    assert_eq!(card.agent_runs, 2, "the build and the judge");
    let err = engine.dispatch(Command::ResumeRun { card: 7, repo: "/repo".into() }).unwrap_err();
    assert!(err.to_string().contains("cost cap"), "{err}");
}

// ---- The Orchestrator ----

const OPEN_PR: &str = "\n[autopilot]\nopen_pull_request = true\n";

fn orch(fakes: &Fakes, calls: Vec<Attempt>) {
    script(fakes, ScriptedRun::attempting("orch", calls));
}

fn board(tool: &str) -> Attempt {
    Attempt::board(tool, json!({ "card": 7 }))
}

fn wake(engine: &mut Engine) {
    engine.dispatch(Command::WakeOrchestrator { repo: "/repo".into() }).unwrap();
    for _ in 0..12 {
        if !engine.orchestrator_wanted() {
            break;
        }
        engine.dispatch(Command::WakeOrchestrator { repo: "/repo".into() }).unwrap();
    }
}

/// The Orchestrator starts a Worker on card 7, proves it (the judge answers `verdicts`) and asks to open the pull request.
fn delivered_with(verdicts: &[(u32, Verdict, &str)]) -> (Fakes, Engine) {
    let fakes = Fakes::new();
    fakes.repo.put("factory.toml", &toml(OPEN_PR));
    judge_only(&fakes);
    {
        put_card(&fakes);
        let mut state = fakes.store.saved.lock().unwrap();
        state.waiting_order.push(7);
        state.plans.get_mut(&7).unwrap().criteria.truncate(1);
        state.github.issues.entry(7).or_default().body = "Export the board.\n\n## Acceptance criteria\n\n1. Export writes a file\n".into();
    }
    let mut engine = Engine::new(fakes.ports(100)).unwrap();
    engine.register_proof_runner(Arc::new(Shots));
    engine.dispatch(Command::SetOrchestrator { repo: "/repo".into(), enabled: true }).unwrap();
    orch(&fakes, vec![Attempt::board("start_worker", json!({"card": 7, "brief": "Add the export."}))]);
    script(&fakes, ScriptedRun::clean("w", &["Working"], 0.1, 2));
    orch(&fakes, vec![Attempt::board("read_board", json!({})), board("run_proving")]);
    script(&fakes, judging(verdicts));
    orch(&fakes, vec![board("open_pull_request")]);
    wake(&mut engine);
    (fakes, engine)
}

#[test]
fn the_orchestrator_opens_the_pull_request_when_the_judge_showed_every_criterion() {
    let (fakes, engine) = delivered_with(&[(1, Verdict::Shows, "ok")]);

    assert_eq!(fakes.github.pull_requests().len(), 1);
    assert_eq!(card_at(&engine).0, Phase::new("Review"));
}

#[test]
fn the_orchestrator_does_not_open_the_pull_request_while_a_criterion_is_unproved() {
    let (fakes, engine) = delivered_with(&[(1, Verdict::CannotTell, "Too thin")]);

    assert!(fakes.github.pull_requests().is_empty());
    assert_eq!(card_at(&engine).0, Phase::new("Proving"));
    let refused = engine.timeline(7).iter().any(|e| matches!(&e.kind, TimelineKind::ToolRefused { tool, .. } if tool == "open_pull_request"));
    assert!(refused, "the refusal is on the timeline");
}

#[test]
fn the_shipped_blueprint_and_its_template_judge_criteria_and_review() {
    for text in [include_str!("../src/software.toml"), DEFAULT_BLUEPRINT] {
        assert!(text.contains("judge_criteria = true\nreview = true"), "Proving turns the judge and the reviewer on");
    }
}

#[test]
fn a_card_pinned_to_an_older_version_keeps_judging_after_the_file_drops_it() {
    let fakes = Fakes::new();
    let mut engine = built(&fakes, "");
    // The file is edited so its Proving phase no longer judges; the card keeps the version it started with.
    let shipped = include_str!("../src/software.toml");
    let without = shipped.replace("judge_criteria = true\n", "");
    let previous = fakes.repo.get("blueprint.toml");
    engine.dispatch(Command::SaveBlueprint { repo: "/repo".into(), text: without, previous }).unwrap();
    script(&fakes, judging(&[(1, Verdict::Shows, "ok"), (2, Verdict::Shows, "ok")]));

    prove(&mut engine);

    assert_eq!(run_of(&engine, 0).verdicts.len(), 2, "the pinned version still judges");
}

/// A Proof runner whose evidence for criterion 1 is an image (bytes that are not text).
struct Pictures;
impl ProofRunner for Pictures {
    fn kind(&self) -> ProofKind {
        ProofKind::Ui
    }
    fn prove(&self, ctx: &ProofContext) -> Result<ProofOutcome, EngineError> {
        let a = ctx.folder.write("ui/a.png", &[0x89, b'P', b'N', b'G', 0xff, 0xfe, 0x00])?;
        Ok(ProofOutcome {
            items: vec![ProofItem {
                kind: ProofKind::Ui,
                name: "shot".into(),
                status: ResultStatus::Passed,
                summary: "Captured".into(),
                files: vec![a.clone()],
                failure: None,
            }],
            evidence: vec![(Some("a".into()), a)],
        })
    }
}

#[test]
fn an_image_the_agent_cannot_open_is_cannot_tell_whatever_the_agent_answers() {
    let fakes = Fakes::new();
    let mut engine = built(&fakes, "");
    engine.register_proof_runner(Arc::new(Pictures));
    fakes.agent.cannot_read_images();
    script(&fakes, judging(&[(1, Verdict::Shows, "looks fine")]));

    prove(&mut engine);

    let v = &run_of(&engine, 0).verdicts[0];
    assert_eq!(v.verdict, Verdict::CannotTell);
    assert!(v.reason.contains("cannot read the image"), "{}", v.reason);
    assert_eq!(state_of(&engine, 1), CriterionState::Pending);
}

/// A Proof runner whose only evidence is the output of a passing test command.
struct TestLog;
impl ProofRunner for TestLog {
    fn kind(&self) -> ProofKind {
        ProofKind::Ui
    }
    fn prove(&self, ctx: &ProofContext) -> Result<ProofOutcome, EngineError> {
        let log = ctx.folder.write("behaviour/test-after.log", b"12 pass, 0 fail")?;
        Ok(ProofOutcome {
            items: vec![ProofItem {
                kind: ProofKind::Ui,
                name: "test".into(),
                status: ResultStatus::Passed,
                summary: "Passed".into(),
                files: vec![log.clone()],
                failure: None,
            }],
            evidence: vec![(Some("a".into()), log)],
        })
    }
}

#[test]
fn a_test_log_that_is_silent_about_a_criterion_cannot_fail_the_run() {
    let fakes = Fakes::new();
    let mut engine = built(&fakes, "");
    engine.register_proof_runner(Arc::new(TestLog));
    script(&fakes, judging(&[(1, Verdict::DoesNotShow, "No test mentions the file")]));

    prove(&mut engine);

    let run = engine.card_page(7).unwrap().proving.unwrap().runs.last().unwrap().clone();
    assert!(run.passed, "{:?}", run.explanation);
    assert_eq!(run.verdicts[0].verdict, Verdict::CannotTell);
    assert!(run.verdicts[0].reason.contains("No test mentions the file"), "{}", run.verdicts[0].reason);
}

const OWN_JUDGE: &str = "---\nlabels: shows, does_not_show, cannot_tell\nmodel: judge-model\n---\nCHECK THE FILE NAME LITERALLY.\n";

fn last_request(fakes: &Fakes) -> factory_board_engine::ports::RunRequest {
    fakes.agent.requests.lock().unwrap().last().unwrap().clone()
}

#[test]
fn the_judge_reads_what_it_looks_for_and_its_model_from_the_project() {
    let fakes = Fakes::new();
    fakes.repo.put(".claude/rubrics/judge.md", OWN_JUDGE);
    let mut engine = built(&fakes, "");
    script(&fakes, judging(&[(1, Verdict::Shows, "ok"), (2, Verdict::Shows, "ok")]));

    prove(&mut engine);

    let request = last_request(&fakes);
    assert!(request.prompt.contains("CHECK THE FILE NAME LITERALLY."), "{}", request.prompt);
    assert!(!request.prompt.contains("too thin to say"), "the shipped text is not used: {}", request.prompt);
    assert_eq!(request.model.as_deref(), Some("judge-model"));
}

#[test]
fn with_no_file_the_judge_uses_the_shipped_default() {
    let fakes = Fakes::new();
    let mut engine = built(&fakes, "");
    script(&fakes, judging(&[(1, Verdict::Shows, "ok"), (2, Verdict::Shows, "ok")]));

    prove(&mut engine);

    let request = last_request(&fakes);
    assert!(request.prompt.contains("\"cannot_tell\" when the evidence is too thin to say"), "{}", request.prompt);
    assert_ne!(request.model.as_deref(), Some("judge-model"));
}

#[test]
fn a_judge_file_the_board_cannot_act_on_stops_the_judge_with_the_fix() {
    let fakes = Fakes::new();
    fakes.repo.put(".claude/rubrics/judge.md", "---\nlabels: shows, does_not_show, cannot_tell, maybe\n---\nLook.\n");
    let mut engine = built(&fakes, "");

    prove(&mut engine);

    let said: Vec<String> = engine.timeline(7).iter().map(|e| e.text.clone()).collect();
    assert!(said.iter().any(|t| t.contains("criteria judge was not started") && t.contains("\"maybe\"") && t.contains("Fix:")), "{said:?}");
}
