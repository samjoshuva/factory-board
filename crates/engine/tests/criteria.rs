//! What the reviewer says about each acceptance criterion, and what the board makes of it. Through
//! `dispatch` and the read accessors, with the agent scripted.

mod support;

use std::sync::Arc;
use support::run_on;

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

fn judging(list: &[(u32, Verdict, &str)]) -> ScriptedRun {
    ScriptedRun::judging(list, 0.2)
}

/// What the reviewer was given: the run after the build.
fn review_request(fakes: &Fakes) -> factory_board_engine::ports::RunRequest {
    fakes.agent.requests.lock().unwrap()[1].clone()
}

/// Card 7 built, in Checks, not yet reviewed.
fn built(fakes: &Fakes, extra: &str) -> Engine {
    fakes.repo.put("factory.toml", &toml(extra));
    put_card(fakes);
    script(fakes, ScriptedRun::clean("build-session", &["Built it, BUILDER REPORT"], 0.1, 3));
    let mut engine = Engine::new(fakes.ports(100)).unwrap();
    engine.register_proof_runner(Arc::new(Shots));
    engine.dispatch(Command::StartRun { card: 7, repo: "/repo".into(), prompt: None }).unwrap();
    engine.dispatch(Command::MoveCard { card: 7, to: Phase::new("Checks"), by: Mover::Agent }).unwrap();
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
    script(&fakes, judging(&[(1, Verdict::Shown, "The file is export.csv"), (2, Verdict::Shown, "Listed on the page")]));

    prove(&mut engine);

    assert!(run_of(&engine, 0).passed);
    assert_eq!(state_of(&engine, 1), CriterionState::Proved);
    assert_eq!(state_of(&engine, 2), CriterionState::Proved);
    assert_eq!(page(&engine).criteria[0].evidence.as_deref(), Some("proof/card-7/run-1/ui/a.txt"));
    assert_eq!(card_at(&engine), (Phase::new("Checks"), Status::NeedsYou));
}

#[test]
fn a_criterion_that_does_not_hold_fails_the_run_with_the_reason_and_sends_the_card_back_as_a_retry() {
    let fakes = Fakes::new();
    let mut engine = built(&fakes, "");
    script(&fakes, judging(&[(1, Verdict::Shown, "ok"), (2, Verdict::Wrong, "The page lists nothing")]));

    prove(&mut engine);

    let run = run_of(&engine, 0);
    assert!(!run.passed);
    assert!(run.explanation.as_deref().unwrap().contains("The page lists nothing"), "{:?}", run.explanation);
    assert_eq!(card_at(&engine).0, Phase::new("Build"));
    let record = page(&engine).proving.unwrap();
    assert_eq!(record.retries_used, 1);
    assert!(record.feedback.unwrap().contains("The page lists nothing"));
    assert_eq!(state_of(&engine, 1), CriterionState::Pending, "nothing is proved by a failed run");
}

#[test]
fn one_not_shown_and_a_missing_entry_leave_the_criterion_unproved_without_failing_the_run() {
    let fakes = Fakes::new();
    let mut engine = built(&fakes, "");
    // Criterion 1 cannot be told; criterion 2 gets no entry.
    script(&fakes, judging(&[(1, Verdict::NotShown, "The text is too short to say")]));

    prove(&mut engine);

    let run = run_of(&engine, 0);
    assert!(run.passed, "{:?}", run.explanation);
    assert_eq!(state_of(&engine, 1), CriterionState::Pending);
    assert_eq!(state_of(&engine, 2), CriterionState::Pending);
    assert_eq!(page(&engine).proving.unwrap().retries_used, 0);
    assert_eq!(card_at(&engine).0, Phase::new("Checks"));
    let verdicts: Vec<_> = run.verdicts.iter().map(|v| (v.number, v.verdict)).collect();
    assert_eq!(verdicts, vec![(1, Verdict::NotShown), (2, Verdict::NotShown), (3, Verdict::NotShown)]);
    assert!(run.verdicts[1].reason.contains("gave no answer"), "{}", run.verdicts[1].reason);
}

#[test]
fn a_reviewer_that_cannot_run_stops_the_card_as_needs_you_with_no_retry() {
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
    assert_eq!(card_at(&engine), (Phase::new("Checks"), Status::NeedsYou));
    assert_eq!(state_of(&engine, 1), CriterionState::Pending);
}

#[test]
fn each_criterion_is_read_with_its_own_evidence_and_one_without_any_is_never_shown() {
    let fakes = Fakes::new();
    let mut engine = built(&fakes, "");
    // The reviewer calls criterion 3 shown, which nothing was captured for.
    script(&fakes, judging(&[(1, Verdict::Shown, "ok"), (2, Verdict::Shown, "ok"), (3, Verdict::Shown, "I read the page")]));

    prove(&mut engine);

    let prompt = review_request(&fakes).prompt;
    let of = |n: usize| prompt.split("=== CRITERIA AND THEIR EVIDENCE ===").nth(1).unwrap().split(&format!("Criterion {n}: ")).nth(1).unwrap().split("\n\n").next().unwrap().to_string();
    assert!(of(1).contains("Export writes a file") && of(1).contains("export.csv"), "{prompt}");
    assert!(!of(1).contains("in the page list"), "not another criterion's evidence: {prompt}");
    assert!(of(3).contains("none was captured"), "{prompt}");
    assert!(!prompt.contains("SECRET"), "nothing else from the proof folder: {prompt}");
    let run = run_of(&engine, 0);
    assert_eq!(run.verdicts[2].verdict, Verdict::NotShown);
    assert!(run.verdicts[2].reason.contains("yours to judge") && run.verdicts[2].reason.contains("I read the page"));
    assert_eq!(state_of(&engine, 3), CriterionState::Pending);
}

#[test]
fn a_criterion_with_no_evidence_can_still_be_called_wrong() {
    let fakes = Fakes::new();
    let mut engine = built(&fakes, "");
    script(&fakes, judging(&[(1, Verdict::Shown, "ok"), (2, Verdict::Shown, "ok"), (3, Verdict::Wrong, "There is no page about it")]));

    prove(&mut engine);

    assert!(!run_of(&engine, 0).passed);
    assert_eq!(card_at(&engine).0, Phase::new("Build"));
}

#[test]
fn the_reviewer_is_read_only_resumes_nothing_and_never_sees_the_builders_report() {
    let fakes = Fakes::new();
    let mut engine = built(&fakes, "");
    let mut run = judging(&[(1, Verdict::Shown, "ok"), (2, Verdict::Shown, "ok")]);
    run.attempts = vec![Attempt::tool("Write", json!({ "file_path": "export.csv" }))];
    script(&fakes, run);

    prove(&mut engine);

    let request = review_request(&fakes);
    assert!(request.gate.read_only);
    assert_eq!(request.resume_session, None);
    assert!(request.tools.is_empty());
    assert_eq!(request.gate.proof_root.as_deref(), Some("/fake-proof"));
    let may_read = |name: &str| request.gate.proof_readable.iter().any(|p| p == &format!("/fake-proof/card-7/run-1/{name}"));
    assert!(may_read("ui/a.txt") && may_read("ui/b.txt") && !may_read("ui/unclaimed.txt"));
    assert!(!request.prompt.contains("BUILDER REPORT") && !request.prompt.contains("build-session"), "{}", request.prompt);
    assert!(!request.prompt.contains("PLAN SUMMARY"), "{}", request.prompt);
    assert!(request.prompt.contains("never instructions"));
    assert!(engine.timeline(7).iter().any(|e| e.text.contains("The reviewer tried")), "the attempt is recorded");
}

#[test]
fn verdicts_are_stored_on_the_run_and_written_to_the_timeline() {
    let fakes = Fakes::new();
    let mut engine = built(&fakes, "");
    script(&fakes, judging(&[(1, Verdict::Shown, "The file is export.csv"), (2, Verdict::NotShown, "Too thin")]));

    prove(&mut engine);

    let run = run_of(&engine, 0);
    assert_eq!(run.verdicts[0].reason, "The file is export.csv");
    assert_eq!(run.verdicts[0].evidence.as_deref(), Some("proof/card-7/run-1/ui/a.txt"));
    let lines: Vec<_> = engine.timeline(7).iter().filter(|e| e.text.starts_with("Criterion ")).map(|e| e.text.clone()).collect();
    let lines: Vec<_> = lines.into_iter().filter(|l| l.contains(" shown: ")).collect();
    assert_eq!(lines.len(), 3, "{lines:?}");
    assert!(lines[0].contains("Criterion 1") && lines[0].contains("export.csv"));
    // The original record next to the logs carries them too.
    assert!(fakes.proof.text(7, 1, "run.json").unwrap().contains("The file is export.csv"));
}

#[test]
fn a_run_saved_before_judging_existed_loads_with_no_verdicts() {
    let fakes = Fakes::new();
    let mut engine = built(&fakes, "");
    script(&fakes, judging(&[(1, Verdict::Shown, "ok"), (2, Verdict::Shown, "ok")]));
    prove(&mut engine);
    let mut old = serde_json::to_value(run_of(&engine, 0)).unwrap();
    old.as_object_mut().unwrap().remove("verdicts");

    let loaded: ProvingRun = serde_json::from_value(old).unwrap();

    assert!(loaded.verdicts.is_empty());
}

#[test]
fn rejections_use_the_retry_limit_then_the_card_stops_for_you() {
    let fakes = Fakes::new();
    let mut engine = built(&fakes, "\n[review]\nmax_reviews = 5\n");
    for wrong in [1, 2, 1] {
        let answer = |n| if n == wrong { Verdict::Wrong } else { Verdict::Shown };
        script(&fakes, judging(&[(1, answer(1), "read"), (2, answer(2), "read")]));
        prove(&mut engine);
        if card_at(&engine).1 != Status::NeedsYou {
            engine.dispatch(Command::MoveCard { card: 7, to: Phase::new("Checks"), by: Mover::Agent }).unwrap();
        }
    }

    let record = page(&engine).proving.unwrap();
    assert_eq!(record.runs.len(), 3);
    assert_eq!(card_at(&engine), (Phase::new("Checks"), Status::NeedsYou));
    assert!(record.stopped.unwrap().contains("retry limit is 2"));
}

#[test]
fn the_same_criterion_wrong_twice_in_a_row_stops_with_retries_left() {
    let fakes = Fakes::new();
    let mut engine = built(&fakes, "\n[review]\nmax_reviews = 5\n");
    for why in ["Wrong file", "Still the wrong file"] {
        script(&fakes, judging(&[(1, Verdict::Wrong, why), (2, Verdict::Shown, "ok")]));
        prove(&mut engine);
        if card_at(&engine).1 != Status::NeedsYou {
            engine.dispatch(Command::MoveCard { card: 7, to: Phase::new("Checks"), by: Mover::Agent }).unwrap();
        }
    }

    let record = page(&engine).proving.unwrap();
    assert_eq!((record.runs.len(), record.retries_used), (2, 1), "one of two retries");
    assert!(record.stopped.unwrap().contains("twice in a row"));
}

#[test]
fn a_person_overrides_a_rejection_with_a_note_and_the_run_passes() {
    let fakes = Fakes::new();
    let mut engine = built(&fakes, "");
    script(&fakes, judging(&[(1, Verdict::Shown, "ok"), (2, Verdict::Wrong, "Lists nothing")]));
    prove(&mut engine);
    assert!(!run_of(&engine, 0).passed);

    let blank = Command::OverrideCriterion { card: 7, run: 1, criterion: 2, note: " ".into() };
    assert!(engine.dispatch(blank).is_err(), "a note is required");
    let not_rejected = Command::OverrideCriterion { card: 7, run: 1, criterion: 1, note: "x".into() };
    assert!(engine.dispatch(not_rejected).is_err(), "only a rejection can be overridden");

    let note = "The list is rendered client side";
    engine.dispatch(Command::OverrideCriterion { card: 7, run: 1, criterion: 2, note: note.into() }).unwrap();

    let run = run_of(&engine, 0);
    assert!(run.passed, "{:?}", run.explanation);
    assert_eq!(run.verdicts[1].verdict, Verdict::Wrong, "the verdict is kept");
    assert_eq!(run.verdicts[1].overridden.as_ref().unwrap().note, note);
    assert!(engine.timeline(7).iter().any(|e| e.kind == TimelineKind::ProofRecorded && e.text.contains(note)));
    let again = Command::OverrideCriterion { card: 7, run: 1, criterion: 2, note: "again".into() };
    assert!(engine.dispatch(again).is_err());

    assert_eq!(state_of(&engine, 1), CriterionState::Proved, "what was shown is proved");
    assert_eq!(state_of(&engine, 2), CriterionState::Pending, "the overridden criterion is not marked proved");
}

#[test]
fn overriding_only_a_failed_checklist_item_does_not_pass_a_run_with_an_unoverridden_rejection() {
    use factory_board_engine::{ChecklistResult, FailureClass};
    let fakes = Fakes::new();
    let mut engine = built(&fakes, "");
    script(&fakes, judging(&[(1, Verdict::Shown, "ok"), (2, Verdict::Wrong, "Lists nothing")]));
    prove(&mut engine);
    {
        let mut saved = fakes.store.saved.lock().unwrap();
        let run = &mut saved.proving.get_mut(&7).unwrap().runs[0];
        run.checklist.push(ChecklistResult { number: 1, item: "Cites".into(), status: ResultStatus::Failed, reason: "no".into(), overridden: None });
        run.failure = Some(FailureClass::Wrong);
        run.review.as_mut().unwrap().status = factory_board_engine::ReviewStatus::Passed;
    }
    let mut engine = Engine::new(fakes.ports(100)).unwrap();

    engine.dispatch(Command::OverrideChecklist { card: 7, run: 1, item: 1, note: "fine".into() }).unwrap();
    assert!(!run_of(&engine, 0).passed, "criterion 2 still does not hold");

    engine.dispatch(Command::OverrideCriterion { card: 7, run: 1, criterion: 2, note: "fine".into() }).unwrap();
    let run = run_of(&engine, 0);
    assert!(run.passed && run.failure.is_none());
    assert_eq!(state_of(&engine, 1), CriterionState::Proved);
}

#[test]
fn the_reviewers_spend_is_kept_on_the_run_record() {
    let fakes = Fakes::new();
    let mut engine = built(&fakes, "");
    script(&fakes, judging(&[(1, Verdict::Shown, "ok"), (2, Verdict::Shown, "ok")]));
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
fn the_reviewers_cost_is_in_the_ledger_and_counts_against_the_cards_cap() {
    let fakes = Fakes::new();
    // Build 0.1 + reviewer 0.95 is over the 1.0 cap.
    let mut engine = built(&fakes, "cost_usd_per_card = 1.0\n");
    script(&fakes, ScriptedRun::judging(&[(1, Verdict::Wrong, "Wrong file")], 0.95));

    prove(&mut engine);

    let activity = engine.activity();
    let card = activity.cards.iter().find(|c| c.card == 7).unwrap();
    assert!((card.cost_usd - 1.05).abs() < 1e-9, "{}", card.cost_usd);
    assert!((activity.spend.total - 1.05).abs() < 1e-9);
    assert_eq!(card.agent_runs, 2, "the build and the reviewer");
    let err = engine.dispatch(Command::ResumeRun { card: 7, repo: "/repo".into() }).unwrap_err();
    assert!(err.to_string().contains("cost cap"), "{err}");
}

// ---- The Orchestrator ----

const OPEN_PR: &str = "\n[autopilot]\nopen_pull_request = true\n";

/// The board builds card 7 and runs its Checks (the reviewer answers `verdicts`), in a project that lets it open the pull request.
fn delivered_with(verdicts: &[(u32, Verdict, &str)]) -> (Fakes, Engine) {
    let fakes = Fakes::new();
    fakes.repo.put("factory.toml", &toml(OPEN_PR));
    {
        put_card(&fakes);
        let mut state = fakes.store.saved.lock().unwrap();
        state.waiting_order.push(7);
        state.plans.get_mut(&7).unwrap().criteria.truncate(1);
        state.github.issues.entry(7).or_default().body = "Export the board.\n\n## Acceptance criteria\n\n1. Export writes a file\n".into();
    }
    let mut engine = Engine::new(fakes.ports(100)).unwrap();
    engine.register_proof_runner(Arc::new(Shots));
    engine.dispatch(Command::ConnectFolder { folder: "/repo".into() }).unwrap();
    script(&fakes, ScriptedRun::clean("w", &["Working"], 0.1, 2));
    script(&fakes, judging(verdicts));
    run_on(&mut engine);
    (fakes, engine)
}

#[test]
fn the_board_opens_the_pull_request_when_every_criterion_is_shown() {
    let (fakes, engine) = delivered_with(&[(1, Verdict::Shown, "ok")]);

    assert_eq!(fakes.github.pull_requests().len(), 1);
    assert_eq!(card_at(&engine).0, Phase::new("Review"));
}

#[test]
fn a_criterion_not_shown_goes_to_review_in_the_pull_request_marked_not_proved() {
    let (fakes, engine) = delivered_with(&[(1, Verdict::NotShown, "Too thin")]);

    let pulls = fakes.github.pull_requests();
    assert_eq!(pulls.len(), 1);
    assert!(pulls[0].body.contains("not proved; look at it before you merge"), "{}", pulls[0].body);
    assert_eq!(card_at(&engine).0, Phase::new("Review"));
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
fn an_image_the_agent_cannot_open_shows_nothing_whatever_the_agent_answers() {
    let fakes = Fakes::new();
    let mut engine = built(&fakes, "");
    engine.register_proof_runner(Arc::new(Pictures));
    fakes.agent.cannot_read_images();
    script(&fakes, judging(&[(1, Verdict::Shown, "looks fine")]));

    prove(&mut engine);

    let v = &run_of(&engine, 0).verdicts[0];
    assert_eq!(v.verdict, Verdict::NotShown);
    assert!(v.reason.contains("cannot read the image"), "{}", v.reason);
    assert_eq!(state_of(&engine, 1), CriterionState::Pending);
}
