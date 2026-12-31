//! Proving through the engine interface: scripted checks in fake worktrees, a fake proof folder.

use factory_board_engine::fakes::{Fakes, ScriptedRun};
use factory_board_engine::{
    Card, CardPage, Command, CriterionState, Engine, Event, Mover, Phase, PlanState, ProofKind, ResultStatus,
    Cause, FailureClass, Status, TimelineKind, BASE_SETUP_OK,
};

const FACTORY_TOML: &str = r#"
[repo]
base_branch = "main"

[worktree]
setup = ["createdb {db}"]

[[checks]]
name = "build"
command = "cargo build"

[[checks]]
name = "engine tests"
command = "cargo test"

[[checks]]
name = "frontend"
command = "pnpm build"

[proof.behaviour]
test = "cargo test --test export"
test_paths = ["tests/**"]
query = "psql {db} -c 'select count(*) from exports'"
criteria = [1]

[limits]
retries = 2
"#;

const BODY: &str = "Export the board.\n\n## Acceptance criteria\n\n1. Export writes a file\n2. Export is listed on the page\n";

/// A card that has been built (worktree exists) and moved to Checks by the agent.
fn proving_card(fakes: &Fakes, kinds: &[ProofKind]) -> Engine {
    proving_card_with(fakes, kinds, FACTORY_TOML)
}

fn proving_card_with(fakes: &Fakes, kinds: &[ProofKind], toml: &str) -> Engine {
    fakes.repo.put("factory.toml", toml);
    {
        let mut state = fakes.store.saved.lock().unwrap();
        state.cards.push(Card {
            id: 7,
            title: "Export".into(),
            phase: Phase::new("Build"), waiting: true,
            status: Status::Idle,
            kind: Default::default(),
            created_at: 0, origin: Default::default(),
        });
        state.github.issues.entry(7).or_default().body = BODY.into();
        state.plans.insert(
            7,
            factory_board_engine::Plan {
                summary: "Add export".into(),
                proof_kinds: kinds.to_vec(),
                criteria: kinds.iter().map(|k| factory_board_engine::CriterionPlan { number: 1, proof: *k, ..Default::default() }).take(1).collect(),
                split: Default::default(),
                decisions: vec![], pr_group: vec![],
                state: PlanState::Approved,
                notes: vec![],
                approved_at: Some(1),
            },
        );
    }
    fakes.agent.scripted.lock().unwrap().push(ScriptedRun::clean("sess-1", &["Built it"], 0.1, 3));
    fakes.agent.scripted.lock().unwrap().push(ScriptedRun::judging(&[(1, factory_board_engine::Verdict::Shown, "ok")], 0.0));
    fakes.agent.reviewer_finds_nothing();
    let mut engine = Engine::new(fakes.ports(100)).unwrap();
    engine.dispatch(Command::StartRun { card: 7, repo: "/repo".into(), prompt: None }).unwrap();
    engine.dispatch(Command::MoveCard { card: 7, to: Phase::new("Checks"), by: Mover::Agent }).unwrap();
    engine
}

fn prove(engine: &mut Engine) -> Vec<Event> {
    engine.dispatch(Command::RunProving { card: 7, repo: "/repo".into() }).unwrap()
}

fn page(engine: &Engine) -> CardPage {
    engine.card_page(7).unwrap()
}

fn phase(engine: &Engine) -> (Phase, Status) {
    let c = engine.state().cards.iter().find(|c| c.id == 7).unwrap();
    (c.phase.clone(), c.status)
}

#[test]
fn a_clean_build_moves_to_proving_and_is_ready_to_check() {
    let fakes = Fakes::new();
    let mut engine = proving_card(&fakes, &[]);
    // Not in Build any more: there is nothing to follow up.
    assert!(engine.start_follow_up(7, "/repo").unwrap().is_none());

    engine.dispatch(Command::MoveCard { card: 7, to: Phase::new("Build"), by: Mover::Founder }).unwrap();
    assert!(engine.start_follow_up(7, "/repo").unwrap().is_some());
    assert_eq!(phase(&engine), (Phase::new("Checks"), Status::Running));
}

#[test]
fn proving_runs_the_checks_in_order_and_stores_each_result_with_its_log() {
    let fakes = Fakes::new();
    fakes.worktrees.script_check("cargo test", true, "test result: ok. 12 passed");
    let mut engine = proving_card(&fakes, &[ProofKind::None]);

    let events = prove(&mut engine);

    let run = &page(&engine).proving.unwrap().runs[0];
    let seen: Vec<_> = run.checks.iter().map(|c| (c.name.as_str(), c.status)).collect();
    assert_eq!(
        seen,
        vec![
            ("build", ResultStatus::Passed),
            ("engine tests", ResultStatus::Passed),
            ("frontend", ResultStatus::Passed)
        ]
    );
    assert!(run.passed);
    // The check commands ran in the card's worktree, in the listed order.
    let ran: Vec<_> = fakes
        .worktrees
        .commands()
        .into_iter()
        .filter(|c| c.contains("cargo") || c.contains("pnpm"))
        .collect();
    assert_eq!(
        ran,
        vec![
            "/fake/worktrees/card-7: cargo build",
            "/fake/worktrees/card-7: cargo test",
            "/fake/worktrees/card-7: pnpm build"
        ]
    );
    // Each result keeps its log, in the proof folder under this run.
    let tests = &run.checks[1];
    assert!(tests.log_tail.contains("12 passed"));
    let stored = fakes.proof.text(7, 1, "checks/02-engine-tests.log").unwrap();
    assert!(stored.contains("cargo test") && stored.contains("12 passed"), "{stored}");
    assert_eq!(tests.log, "proof/card-7/run-1/checks/02-engine-tests.log");
    // The card stays in Checks, idle: the founder decides on review.
    assert_eq!(phase(&engine), (Phase::new("Checks"), Status::NeedsYou));
    assert!(events.iter().any(|e| matches!(e, Event::ProvingEnded { card: 7, run: 1, passed: true, .. })));
}

#[test]
fn a_failing_check_is_never_marked_passed_and_later_checks_do_not_run() {
    let fakes = Fakes::new();
    fakes.worktrees.script_check("cargo test", false, "test engine::export ... FAILED\nassertion failed");
    let mut engine = proving_card(&fakes, &[ProofKind::None]);

    prove(&mut engine);

    let record = page(&engine).proving.unwrap();
    let run = &record.runs[0];
    let seen: Vec<_> = run.checks.iter().map(|c| c.status).collect();
    assert_eq!(seen, vec![ResultStatus::Passed, ResultStatus::Failed, ResultStatus::Skipped]);
    assert!(!run.passed);
    let why = run.explanation.as_deref().unwrap();
    assert!(why.contains("engine tests") && why.contains("assertion failed"), "{why}");
    assert!(!fakes.worktrees.commands().iter().any(|c| c.contains("pnpm build")));
    // The failed log is stored too.
    assert!(fakes.proof.text(7, 1, "checks/02-engine-tests.log").unwrap().contains("FAILED"));
}

#[test]
fn a_failed_run_sends_the_card_back_to_building_and_the_next_run_is_told_why() {
    let fakes = Fakes::new();
    fakes.worktrees.script_check("cargo test", false, "assertion failed: exports are empty");
    let mut engine = proving_card(&fakes, &[ProofKind::None]);

    let events = prove(&mut engine);

    assert_eq!(phase(&engine), (Phase::new("Build"), Status::Idle));
    assert!(events.iter().any(|e| matches!(
        e,
        Event::CardMoved { card: 7, from, to, by: Mover::Agent } if *from == "Checks" && *to == "Build"
    )));
    assert!(engine.timeline(7).iter().any(|t| t.kind == TimelineKind::SentBack && t.text.contains("1 of 2")));

    // Resuming the build tells the agent which check failed.
    fakes.agent.scripted.lock().unwrap().push(ScriptedRun::clean("sess-1", &["Fixed it"], 0.1, 2));
    engine.dispatch(Command::ResumeRun { card: 7, repo: "/repo".into() }).unwrap();
    let prompt = fakes.agent.requests.lock().unwrap().last().unwrap().prompt.clone();
    assert!(prompt.contains("engine tests") && prompt.contains("exports are empty"), "{prompt}");
    // The note is delivered once.
    assert!(page(&engine).proving.unwrap().feedback.is_none());
}

#[test]
fn the_retry_limit_is_honoured_then_the_card_stops_as_needs_you_with_a_plain_explanation() {
    let fakes = Fakes::new();
    fakes.worktrees.script_check("cargo test", false, "assertion failed: exports are empty {run}");
    let mut engine = proving_card(&fakes, &[ProofKind::None]);

    for attempt in 1..=3u32 {
        prove(&mut engine);
        if attempt < 3 {
            assert_eq!(phase(&engine), (Phase::new("Build"), Status::Idle), "attempt {attempt}");
            fakes.agent.scripted.lock().unwrap().push(ScriptedRun::clean("sess-1", &["Tried again"], 0.1, 1));
            engine.dispatch(Command::ResumeRun { card: 7, repo: "/repo".into() }).unwrap();
            engine.dispatch(Command::MoveCard { card: 7, to: Phase::new("Checks"), by: Mover::Agent }).unwrap();
        }
    }

    // Two retries were allowed, so the third failure stops the card.
    assert_eq!(phase(&engine), (Phase::new("Checks"), Status::NeedsYou));
    let record = page(&engine).proving.unwrap();
    assert_eq!(record.runs.len(), 3);
    let stopped = record.stopped.unwrap();
    assert!(
        stopped.contains("engine tests") && stopped.contains("exports are empty") && stopped.contains("2"),
        "{stopped}"
    );
    assert!(engine.timeline(7).iter().any(|t| t.kind == TimelineKind::ProvingFailed && t.text.contains("exports are empty")));
    // No fourth run happens on its own, and it shows in the Morning review.
    assert_eq!(engine.morning_review().needs_you.len(), 1);
}

#[test]
fn a_retry_limit_of_zero_stops_at_the_first_failure() {
    let fakes = Fakes::new();
    fakes.worktrees.script_check("cargo build", false, "error[E0432]: unresolved import");
    let mut engine = proving_card(&fakes, &[ProofKind::None]);
    fakes.repo.put("factory.toml", &FACTORY_TOML.replace("retries = 2", "retries = 0"));

    prove(&mut engine);

    assert_eq!(phase(&engine), (Phase::new("Checks"), Status::NeedsYou));
    assert!(page(&engine).proving.unwrap().stopped.unwrap().contains("unresolved import"));
}

#[test]
fn a_pass_clears_the_retry_count() {
    let fakes = Fakes::new();
    fakes.worktrees.script_check("cargo test", false, "boom");
    let mut engine = proving_card(&fakes, &[ProofKind::None]);
    prove(&mut engine);
    assert_eq!(page(&engine).proving.unwrap().retries_used, 1);

    // Fixed: resume the build, back to Checks, and the same check now passes.
    fakes.agent.scripted.lock().unwrap().push(ScriptedRun::clean("sess-1", &["Fixed"], 0.1, 1));
    engine.dispatch(Command::ResumeRun { card: 7, repo: "/repo".into() }).unwrap();
    engine.dispatch(Command::MoveCard { card: 7, to: Phase::new("Checks"), by: Mover::Agent }).unwrap();
    fakes.worktrees.script_check("cargo test", true, "ok");
    prove(&mut engine);

    let record = page(&engine).proving.unwrap();
    assert!(record.runs[1].passed);
    assert_eq!(record.retries_used, 0);
    assert_eq!(phase(&engine), (Phase::new("Checks"), Status::NeedsYou));
}

#[test]
fn a_criterion_without_evidence_cannot_be_proved() {
    let fakes = Fakes::new();
    let mut engine = proving_card(&fakes, &[ProofKind::None]);
    let before = engine.state().clone();

    let err = engine
        .dispatch(Command::SetCriterion { card: 7, number: 1, state: CriterionState::Proved, evidence: None })
        .unwrap_err();
    assert!(err.to_string().contains("evidence"), "{err}");
    let blank = engine
        .dispatch(Command::SetCriterion { card: 7, number: 1, state: CriterionState::Proved, evidence: Some("  ".into()) })
        .unwrap_err();
    assert!(blank.to_string().contains("evidence"), "{blank}");
    assert_eq!(engine.state(), &before);

    // Unproved and not applicable need no link; proved does.
    engine
        .dispatch(Command::SetCriterion { card: 7, number: 1, state: CriterionState::Unproved, evidence: None })
        .unwrap();
    engine
        .dispatch(Command::SetCriterion {
            card: 7,
            number: 2,
            state: CriterionState::Proved,
            evidence: Some("proof/card-7/run-1/checks/02-engine-tests.log".into()),
        })
        .unwrap();
    assert_eq!(page(&engine).criteria[1].state, CriterionState::Proved);
}

fn send(engine: &mut Engine, approve: bool) -> Vec<Event> {
    engine.dispatch(Command::SendToReview { card: 7, approve_unproved: approve }).unwrap()
}

#[test]
fn sending_to_review_with_an_unproved_criterion_needs_explicit_approval_recorded_on_the_timeline() {
    let fakes = Fakes::new();
    let mut engine = proving_card(&fakes, &[ProofKind::None]);
    prove(&mut engine);
    engine
        .dispatch(Command::SetCriterion {
            card: 7,
            number: 1,
            state: CriterionState::Proved,
            evidence: Some("proof/card-7/run-1/x".into()),
        })
        .unwrap();
    // Criterion 2 is still pending.

    let events = send(&mut engine, false);
    assert!(matches!(events.as_slice(), [Event::MoveRefused { card: 7, .. }]), "{events:?}");
    assert_eq!(phase(&engine), (Phase::new("Checks"), Status::NeedsYou));
    let refused = engine
        .timeline(7)
        .iter()
        .filter(|t| matches!(t.kind, TimelineKind::MoveRefused { .. }))
        .last()
        .unwrap();
    assert!(refused.text.contains('2'), "{}", refused.text);

    // A plain founder move is held to the same rule.
    let moved = engine.dispatch(Command::MoveCard { card: 7, to: Phase::new("Review"), by: Mover::Founder }).unwrap();
    assert!(matches!(moved.as_slice(), [Event::MoveRefused { .. }]));

    // With approval it goes, and the approval is recorded for the pull request to list.
    let events = send(&mut engine, true);
    assert!(events.iter().any(|e| matches!(e, Event::CardMoved { card: 7, to, by: Mover::Founder, .. } if *to == "Review")));
    assert_eq!(phase(&engine), (Phase::new("Review"), Status::Idle));
    assert_eq!(page(&engine).proving.unwrap().approved_unproved, vec![2]);
    assert!(engine.timeline(7).iter().any(|t| t.kind == TimelineKind::UnprovedApproved && t.text.contains('2')));
}

#[test]
fn a_fully_accounted_ticket_goes_to_review_without_an_approval() {
    let fakes = Fakes::new();
    let mut engine = proving_card(&fakes, &[ProofKind::None]);
    prove(&mut engine);
    for (n, state, evidence) in [
        (1, CriterionState::Proved, Some("proof/card-7/run-1/a")),
        (2, CriterionState::NotApplicable, None),
    ] {
        engine
            .dispatch(Command::SetCriterion { card: 7, number: n, state, evidence: evidence.map(String::from) })
            .unwrap();
    }
    send(&mut engine, false);
    assert_eq!(phase(&engine), (Phase::new("Review"), Status::Idle));
    assert!(page(&engine).proving.map_or(true, |p| p.approved_unproved.is_empty()));
}

#[test]
fn an_agent_cannot_send_a_ticket_to_review() {
    let fakes = Fakes::new();
    let mut engine = proving_card(&fakes, &[ProofKind::None]);
    let events = engine.dispatch(Command::MoveCard { card: 7, to: Phase::new("Review"), by: Mover::Agent }).unwrap();
    assert!(matches!(events.as_slice(), [Event::MoveRefused { .. }]));
    assert_eq!(phase(&engine).0, Phase::new("Checks"));
}

#[test]
fn behaviour_proof_needs_a_test_that_fails_first_and_stores_the_record_count() {
    let fakes = Fakes::new();
    fakes.worktrees.script_on_base("cargo test --test export", false, "export_writes_file ... FAILED");
    fakes.worktrees.script_check("cargo test --test export", true, "export_writes_file ... ok");
    fakes.worktrees.script_check("select count(*)", true, " count\n-------\n     3\n(1 row)");
    fakes.worktrees.set_changed_files(&["src/export.rs", "tests/export.rs"]);
    let mut engine = proving_card(&fakes, &[ProofKind::BehaviourOrData]);

    prove(&mut engine);

    let run = &page(&engine).proving.unwrap().runs[0];
    assert!(run.passed, "{:?}", run.explanation);
    // Only the changed test file went on top of the base code.
    assert!(fakes
        .worktrees
        .commands()
        .contains(&"/fake/worktrees/card-7 on main + [tests/export.rs]: cargo test --test export".to_string()));
    // The card's private database was used for the query.
    assert!(fakes.worktrees.commands().iter().any(|c| c.contains("psql factory_card_7")));
    assert_eq!(run.proofs.len(), 2);
    assert!(run.proofs.iter().all(|p| p.kind == ProofKind::BehaviourOrData && p.status == ResultStatus::Passed));
    assert!(run.proofs[1].summary.contains('3'), "{}", run.proofs[1].summary);
    assert!(fakes.proof.text(7, 1, "behaviour/test-before.log").unwrap().contains("FAILED"));
    assert!(fakes.proof.text(7, 1, "behaviour/test-after.log").unwrap().contains("ok"));
    assert!(fakes.proof.text(7, 1, "behaviour/query.txt").unwrap().contains("3"));
    // The recipe names criterion 1: it is proved, with a link to the passing test log.
    let criteria = page(&engine).criteria;
    assert_eq!(criteria[0].state, CriterionState::Proved);
    assert_eq!(criteria[0].evidence.as_deref(), Some("proof/card-7/run-1/behaviour/test-after.log"));
    assert_eq!(criteria[1].state, CriterionState::Pending);
}

#[test]
fn a_test_that_passes_without_the_change_does_not_prove_anything() {
    let fakes = Fakes::new();
    fakes.worktrees.script_on_base("cargo test --test export", true, "export_writes_file ... ok");
    fakes.worktrees.set_changed_files(&["tests/export.rs"]);
    let mut engine = proving_card(&fakes, &[ProofKind::BehaviourOrData]);

    prove(&mut engine);

    let record = page(&engine).proving.unwrap();
    let run = &record.runs[0];
    assert!(!run.passed);
    assert_eq!(run.proofs[0].status, ResultStatus::Failed);
    assert!(run.explanation.as_deref().unwrap().contains("passed without the change"), "{:?}", run.explanation);
    assert_eq!(page(&engine).criteria[0].state, CriterionState::Pending);
}

#[test]
fn behaviour_proof_without_a_changed_test_file_fails_with_the_fix() {
    let fakes = Fakes::new();
    fakes.worktrees.set_changed_files(&["src/export.rs"]);
    let mut engine = proving_card(&fakes, &[ProofKind::BehaviourOrData]);
    prove(&mut engine);
    let run = &page(&engine).proving.unwrap().runs[0];
    assert!(!run.passed);
    assert!(run.explanation.as_deref().unwrap().contains("test_paths"), "{:?}", run.explanation);
}

#[test]
fn proof_is_kept_per_card_and_per_run_and_nothing_goes_into_the_project_repo() {
    let fakes = Fakes::new();
    fakes.worktrees.script_check("cargo test", false, "boom");
    let mut engine = proving_card(&fakes, &[ProofKind::None]);
    prove(&mut engine);
    fakes.agent.scripted.lock().unwrap().push(ScriptedRun::clean("sess-1", &["x"], 0.1, 1));
    engine.dispatch(Command::ResumeRun { card: 7, repo: "/repo".into() }).unwrap();
    engine.dispatch(Command::MoveCard { card: 7, to: Phase::new("Checks"), by: Mover::Agent }).unwrap();
    prove(&mut engine);

    // Both runs have their own folder; the first run's proof is untouched by the second.
    let all = fakes.proof.everything();
    assert!(all.contains(&"7/1/checks/02-engine-tests.log".to_string()), "{all:?}");
    assert!(all.contains(&"7/2/checks/02-engine-tests.log".to_string()), "{all:?}");
    assert!(all.contains(&"7/1/run.json".to_string()), "{all:?}");
    assert_eq!(engine.proof_file(7, 1, "checks/02-engine-tests.log").unwrap().unwrap(), fakes.proof.text(7, 1, "checks/02-engine-tests.log").unwrap().into_bytes());
    // The project repo got nothing: only the project file is there, and no command committed anything.
    assert_eq!(fakes.repo.get("factory.toml").unwrap(), FACTORY_TOML);
    assert!(fakes.repo.list_all().iter().all(|f| f == "factory.toml"), "{:?}", fakes.repo.list_all());
    assert!(!fakes.worktrees.commands().iter().any(|c| c.contains("git add") || c.contains("git commit")));
    assert!(all.iter().all(|f| !f.contains("..")));
}

#[test]
fn proving_needs_the_card_to_be_in_proving_with_a_worktree() {
    let fakes = Fakes::new();
    let mut engine = proving_card(&fakes, &[ProofKind::None]);
    prove(&mut engine);
    engine.dispatch(Command::SendToReview { card: 7, approve_unproved: true }).unwrap();
    let before = engine.state().clone();
    let err = engine.dispatch(Command::RunProving { card: 7, repo: "/repo".into() }).unwrap_err();
    assert!(err.to_string().contains("must be in Checks"), "{err}");
    assert_eq!(engine.state(), &before);
}

#[test]
fn a_check_that_cannot_start_stops_without_spending_a_retry() {
    let fakes = Fakes::new();
    let mut engine = proving_card(&fakes, &[]);
    fakes.worktrees.script_unstartable("cargo test");

    prove(&mut engine);

    assert_eq!(phase(&engine), (Phase::new("Checks"), Status::NeedsYou));
    let record = page(&engine).proving.unwrap();
    assert_eq!(record.retries_used, 0);
    assert!(record.stopped.unwrap().contains("could not start"));
}

#[test]
fn a_check_that_times_out_stops_without_spending_a_retry_or_trying_the_base_branch() {
    let fakes = Fakes::new();
    let mut engine = proving_card(&fakes, &[]);
    fakes.worktrees.script_timeout("cargo test");

    prove(&mut engine);

    assert_eq!(phase(&engine), (Phase::new("Checks"), Status::NeedsYou));
    let record = page(&engine).proving.unwrap();
    assert_eq!(record.retries_used, 0);
    let stopped = record.stopped.unwrap();
    assert!(stopped.contains("Timed out") && stopped.contains("engine tests"), "{stopped}");
    assert!(!fakes.worktrees.commands().iter().any(|c| c.contains(" on main")), "the base branch is not tried");
}

#[test]
fn a_proof_command_that_times_out_is_not_the_works_fault() {
    let fakes = Fakes::new();
    let mut engine = proving_card(&fakes, &[ProofKind::BehaviourOrData]);
    fakes.worktrees.set_changed_files(&["tests/export.rs"]);
    fakes.worktrees.script_timeout("--test export");

    prove(&mut engine);

    let record = page(&engine).proving.unwrap();
    assert_eq!(record.retries_used, 0);
    assert_eq!(record.runs.last().unwrap().failure, Some(FailureClass::Environment));
}

#[test]
fn project_commands_get_the_time_limit_from_the_codebase_file() {
    for (toml, minutes) in [(FACTORY_TOML.to_string(), 30), (format!("{FACTORY_TOML}command_minutes = 5\n"), 5)] {
        let fakes = Fakes::new();
        let mut engine = proving_card_with(&fakes, &[], &toml);
        prove(&mut engine);
        let (_, env) = fakes.worktrees.full_envs().into_iter().find(|(c, _)| c == "cargo test").unwrap();
        assert_eq!(env.time_limit, Some(std::time::Duration::from_secs(minutes * 60)));
    }
}

#[test]
fn a_check_that_also_fails_on_the_base_branch_stops_without_spending_a_retry() {
    let fakes = Fakes::new();
    let mut engine = proving_card(&fakes, &[]);
    fakes.worktrees.script_check("cargo test", false, "boom");
    fakes.worktrees.script_on_base("cargo test", false, &format!("{BASE_SETUP_OK}\nboom"));

    prove(&mut engine);

    assert_eq!(phase(&engine), (Phase::new("Checks"), Status::NeedsYou));
    let record = page(&engine).proving.unwrap();
    assert_eq!(record.retries_used, 0);
    assert!(record.stopped.unwrap().contains("fails on main too"));
}

#[test]
fn a_base_checkout_that_cannot_be_set_up_is_retried_as_usual() {
    let fakes = Fakes::new();
    let mut engine = proving_card(&fakes, &[]);
    fakes.worktrees.script_check("cargo test", false, "boom");
    fakes.worktrees.script_on_base("cargo test", false, "createdb: database already exists");

    prove(&mut engine);

    assert_eq!(phase(&engine), (Phase::new("Build"), Status::Idle));
}

#[test]
fn a_check_that_passes_on_the_base_branch_is_retried() {
    let fakes = Fakes::new();
    let mut engine = proving_card(&fakes, &[]);
    fakes.worktrees.script_check("cargo test", false, "boom");
    fakes.worktrees.script_on_base("cargo test", true, &format!("{BASE_SETUP_OK}\nok"));

    prove(&mut engine);

    assert_eq!(phase(&engine), (Phase::new("Build"), Status::Idle));
}

#[test]
fn a_failed_proving_can_resume_the_build_with_the_failure_text() {
    let fakes = Fakes::new();
    let mut engine = proving_card(&fakes, &[]);
    assert!(engine.start_rebuild(7, "/repo").unwrap().is_none());
    // Fails in the worktree, passes on a clean base checkout: the card's own fault.
    fakes.worktrees.script_check("cargo build", false, "boom");
    prove(&mut engine);
    assert_eq!(phase(&engine), (Phase::new("Build"), Status::Idle));
    assert!(engine.start_rebuild(7, "/repo").unwrap().is_some());
    assert_eq!(phase(&engine), (Phase::new("Build"), Status::Running));
}

fn env_toml(drop_behaviour: bool) -> String {
    let t = FACTORY_TOML.replace("query = \"psql {db} -c 'select count(*) from exports'\"\n", "");
    if drop_behaviour {
        t.replace("[proof.behaviour]\ntest = \"cargo test --test export\"\ntest_paths = [\"tests/**\"]\ncriteria = [1]\n", "")
    } else {
        t
    }
}

#[test]
fn files_in_the_test_command_become_the_changed_test_files_quoted_on_the_base_and_in_the_worktree() {
    let fakes = Fakes::new();
    let toml = env_toml(false).replace("cargo test --test export", "pnpm vitest run {files}");
    fakes.worktrees.script_on_base("vitest", false, "FAILED");
    fakes.worktrees.set_changed_files(&["src/export.rs", "tests/export.test.ts", "tests/it's here.test.ts"]);
    let mut engine = proving_card_with(&fakes, &[ProofKind::BehaviourOrData], &toml);

    prove(&mut engine);

    let run = &page(&engine).proving.unwrap().runs[0];
    assert!(run.passed, "{:?}", run.explanation);
    let both = "'tests/export.test.ts' 'tests/it'\\''s here.test.ts'";
    let cmds = fakes.worktrees.commands();
    assert!(cmds.contains(&format!("/fake/worktrees/card-7 on main + [tests/export.test.ts, tests/it's here.test.ts]: pnpm vitest run {both}")), "{cmds:?}");
    assert!(cmds.contains(&format!("/fake/worktrees/card-7: pnpm vitest run {both}")), "{cmds:?}");
}

#[test]
fn a_missing_behaviour_recipe_is_an_environment_problem_that_spends_no_retry() {
    let fakes = Fakes::new();
    let mut engine = proving_card_with(&fakes, &[ProofKind::BehaviourOrData], &env_toml(true));

    prove(&mut engine);

    assert_eq!(phase(&engine), (Phase::new("Checks"), Status::NeedsYou));
    let record = page(&engine).proving.unwrap();
    assert_eq!(record.retries_used, 0);
    let run = &record.runs[0];
    assert_eq!(run.failure, Some(FailureClass::Environment));
    assert_eq!(run.proofs[0].failure, Some(FailureClass::Environment));
    let stopped = record.stopped.unwrap();
    assert!(stopped.contains("Fix:") && stopped.contains("[proof.behaviour]") && stopped.contains("no retry"), "{stopped}");
    assert!(engine.timeline(7).iter().any(|e| e.kind == TimelineKind::EnvironmentProblem && e.text.contains("[proof.behaviour]")));
}

#[test]
fn a_test_command_that_cannot_start_is_an_environment_problem_on_the_base_or_in_the_worktree() {
    for on_base in [true, false] {
        let fakes = Fakes::new();
        fakes.worktrees.set_changed_files(&["tests/export.rs"]);
        fakes.worktrees.script_on_base("cargo test --test export", false, "FAILED");
        fakes.worktrees.script_unstartable_in(on_base, "cargo test --test export");
        let mut engine = proving_card(&fakes, &[ProofKind::BehaviourOrData]);

        prove(&mut engine);

        assert_eq!(phase(&engine), (Phase::new("Checks"), Status::NeedsYou), "on_base {on_base}");
        let record = page(&engine).proving.unwrap();
        assert_eq!(record.retries_used, 0);
        assert_eq!(record.runs[0].failure, Some(FailureClass::Environment));
    }
}

#[test]
fn a_wrong_result_is_told_apart_and_still_spends_a_retry() {
    let fakes = Fakes::new();
    fakes.worktrees.set_changed_files(&["tests/export.rs"]);
    fakes.worktrees.script_on_base("cargo test --test export", false, "FAILED");
    fakes.worktrees.script_check("cargo test --test export", false, "assertion failed");
    let mut engine = proving_card(&fakes, &[ProofKind::BehaviourOrData]);

    prove(&mut engine);

    assert_eq!(phase(&engine), (Phase::new("Build"), Status::Idle));
    let record = page(&engine).proving.unwrap();
    assert_eq!(record.retries_used, 1);
    assert_eq!(record.runs[0].failure, Some(FailureClass::Wrong));
    assert_eq!(record.runs[0].proofs[0].failure, Some(FailureClass::Wrong));
    assert!(!engine.timeline(7).iter().any(|e| e.kind == TimelineKind::EnvironmentProblem));
}

#[test]
fn a_ui_proof_without_a_recipe_or_whose_capture_cannot_start_is_an_environment_problem() {
    for no_recipe in [true, false] {
        let fakes = Fakes::new();
        let toml = if no_recipe { env_toml(false) } else { env_toml(false) + "\n[[proof.screenshot]]\nname = \"home\"\nurl = \"http://localhost:1/\"\ncapture = \"node shot.mjs\"\n" };
        if !no_recipe {
            fakes.worktrees.fail_capture_environment("node: command not found");
        }
        let mut engine = proving_card_with(&fakes, &[ProofKind::Ui], &toml);

        prove(&mut engine);

        assert_eq!(phase(&engine), (Phase::new("Checks"), Status::NeedsYou), "no_recipe {no_recipe}");
        let record = page(&engine).proving.unwrap();
        assert_eq!(record.retries_used, 0);
        assert_eq!(record.runs[0].failure, Some(FailureClass::Environment));
    }
}

#[test]
fn a_capture_that_runs_and_fails_is_a_wrong_result() {
    let fakes = Fakes::new();
    let toml = env_toml(false) + "\n[[proof.screenshot]]\nname = \"home\"\nurl = \"http://localhost:1/\"\ncapture = \"node shot.mjs\"\n";
    fakes.worktrees.break_capture("the page threw");
    let mut engine = proving_card_with(&fakes, &[ProofKind::Ui], &toml);

    prove(&mut engine);

    let record = page(&engine).proving.unwrap();
    assert_eq!(record.retries_used, 1);
    assert_eq!(record.runs[0].failure, Some(FailureClass::Wrong));
}

#[test]
fn a_failed_check_names_the_error_even_when_the_tool_ends_with_noise() {
    let fakes = Fakes::new();
    let out = "/repo/apps/web/src/TaskBoard.tsx\n  1275:6  warning  React Hook missing\n  1280:3  error  Unescaped entity  react/no-unescaped-entities\n\n2 problems (1 error, 1 warning)\nerror: script \"lint\" exited with code 1\n WARNING  IO error: Operation not permitted (os error 1)\n ERROR  run failed: command  exited (1)";
    fakes.worktrees.script_check("cargo test", false, out);
    let mut engine = proving_card(&fakes, &[ProofKind::None]);

    prove(&mut engine);

    let why = page(&engine).proving.unwrap().runs[0].explanation.clone().unwrap();
    assert!(why.contains("Errors in the output:") && why.contains("TaskBoard.tsx 1280:3  error  Unescaped entity"), "{why}");
    assert!(!why.contains("React Hook missing"), "warnings are not listed as errors: {why}");
}

#[test]
fn a_branch_with_nothing_to_deliver_waits_for_a_person_and_spends_no_retry() {
    let fakes = Fakes::new();
    let mut engine = proving_card(&fakes, &[ProofKind::None]);
    fakes.worktrees.set_branch_state(&[], 0);

    prove(&mut engine);

    assert_eq!(phase(&engine), (Phase::new("Checks"), Status::NeedsYou));
    let record = page(&engine).proving.unwrap();
    assert_eq!(record.retries_used, 0);
    let stopped = record.stopped.unwrap();
    assert!(stopped.contains("no commits beyond main"), "stopped says why");
    assert!(stopped.contains("The agent finished without changing anything. It said:\n\nBuilt it"), "in the builder's own words: {stopped}");
}

fn read_only_requests(fakes: &Fakes) -> Vec<factory_board_engine::ports::RunRequest> {
    fakes.agent.requests.lock().unwrap().iter().filter(|r| r.gate.read_only).cloned().collect()
}

#[test]
fn the_judge_and_reviewer_run_lean_on_a_small_model_unless_the_project_says_otherwise() {
    let fakes = Fakes::new();
    let mut engine = proving_card(&fakes, &[ProofKind::None]);
    prove(&mut engine);
    let asked = read_only_requests(&fakes);
    assert!(!asked.is_empty());
    for r in &asked {
        assert_eq!(r.model.as_deref(), Some("haiku"));
        assert_eq!(r.effort, Some(factory_board_engine::Effort::Low));
        assert!(r.lean, "no skills or changing prompt parts");
    }

    let fakes = Fakes::new();
    let mut engine = proving_card_with(&fakes, &[ProofKind::None], &format!("{FACTORY_TOML}\n[review]\nmodel = \"sonnet\"\neffort = \"high\"\n"));
    prove(&mut engine);
    for r in &read_only_requests(&fakes) {
        assert_eq!(r.model.as_deref(), Some("sonnet"));
        assert_eq!(r.effort, Some(factory_board_engine::Effort::High));
    }
}

#[test]
fn the_reviewer_looks_at_a_card_only_as_often_as_the_project_file_allows() {
    let fakes = Fakes::new();
    let mut engine = proving_card_with(&fakes, &[ProofKind::None], &format!("{FACTORY_TOML}\n[review]\nmax_reviews = 1\n"));
    prove(&mut engine);
    let first = read_only_requests(&fakes).len();
    fakes.agent.scripted.lock().unwrap().push(ScriptedRun::judging(&[(1, factory_board_engine::Verdict::Shown, "ok")], 0.0));
    fakes.agent.reviewer_finds_nothing();

    prove(&mut engine);

    let runs = page(&engine).proving.unwrap().runs;
    let review = runs[1].review.clone().unwrap();
    assert_eq!(review.status, factory_board_engine::ReviewStatus::Off);
    assert!(review.reason.contains("max_reviews"), "{}", review.reason);
    assert!(read_only_requests(&fakes).len() < first * 2, "the second run asked the reviewer nothing");
}

fn capped_toml() -> String {
    format!("{FACTORY_TOML}\n[review]\nmax_reviews = 1\ne2e = \"pnpm e2e\"\n")
}

#[test]
fn a_capped_reviewer_never_stops_the_end_to_end_suite_from_running() {
    let fakes = Fakes::new();
    let mut engine = proving_card_with(&fakes, &[ProofKind::None], &capped_toml());
    fakes.worktrees.script_check("pnpm e2e", true, "ok");
    prove(&mut engine);
    fakes.agent.scripted.lock().unwrap().push(ScriptedRun::judging(&[(1, factory_board_engine::Verdict::Shown, "ok")], 0.0));
    fakes.worktrees.script_check("pnpm e2e", false, "checkout flow broke");

    prove(&mut engine);

    let run = page(&engine).proving.unwrap().runs[1].clone();
    assert!(!run.passed, "a failing suite fails the run with or without a reviewer");
    let review = run.review.unwrap();
    assert_eq!(review.e2e.unwrap().status, ResultStatus::Failed);
    assert!(run.explanation.unwrap().contains("checkout flow broke"));
}

#[test]
fn a_card_whose_last_review_failed_waits_for_a_person_once_the_reviews_are_used_up() {
    let fakes = Fakes::new();
    let mut engine = proving_card_with(&fakes, &[ProofKind::None], &capped_toml());
    fakes.worktrees.script_check("pnpm e2e", true, "ok");
    // With no evidence nothing can be shown, so the queued answer makes way for a reviewer that
    // finds a problem.
    fakes.agent.scripted.lock().unwrap().pop();
    fakes.agent.scripted.lock().unwrap().push(ScriptedRun::reviewing(&[], &[("src/a.rs:1", "tried it", "it broke")], 0.0));
    prove(&mut engine);
    assert_eq!(phase(&engine).0, Phase::new("Build"));
    let spent = page(&engine).proving.unwrap().retries_used;
    engine.dispatch(Command::MoveCard { card: 7, to: Phase::new("Checks"), by: Mover::Agent }).unwrap();

    prove(&mut engine);

    let record = page(&engine).proving.unwrap();
    assert!(!record.runs[1].passed, "nothing has cleared this work");
    assert_eq!(phase(&engine), (Phase::new("Checks"), Status::NeedsYou));
    assert_eq!(record.retries_used, spent, "no retry spent");
    assert!(record.stopped.unwrap().contains("max_reviews"));

    // Nothing but the cap holds it, so the founder may still send it on.
    let events = engine.dispatch(Command::SendToReview { card: 7, approve_unproved: true }).unwrap();
    assert!(!events.iter().any(|e| matches!(e, Event::MoveRefused { .. })), "{events:?}");
    assert_eq!(phase(&engine).0, Phase::new("Review"));
    assert!(!engine.state().unchecked.contains(&7));
}

#[test]
fn a_capped_card_whose_suite_fails_cannot_be_sent_on() {
    let fakes = Fakes::new();
    let mut engine = proving_card_with(&fakes, &[ProofKind::None], &capped_toml());
    fakes.worktrees.script_check("pnpm e2e", true, "ok");
    prove(&mut engine);
    fakes.agent.scripted.lock().unwrap().push(ScriptedRun::judging(&[(1, factory_board_engine::Verdict::Shown, "ok")], 0.0));
    fakes.worktrees.script_check("pnpm e2e", false, "checkout flow broke");
    prove(&mut engine);

    // It goes back to be rebuilt like any failed run: there is nothing to send on.
    let sent = engine.dispatch(Command::SendToReview { card: 7, approve_unproved: true });

    assert!(sent.map_or(true, |events| events.iter().any(|e| matches!(e, Event::MoveRefused { .. }))));
    assert_eq!(phase(&engine).0, Phase::new("Build"));
}

/// The proof failures in the founder's records up to 2026-12-31 were of four kinds, and each was sent
/// back to a builder who could not fix it. None may start another build.
#[test]
fn the_recorded_setup_failures_never_go_back_to_the_builder() {
    let recipe = "\n[[proof.screenshot]]\nname = \"home\"\nurl = \"http://localhost:1/\"\ncapture = \"node shot.mjs\"\n";
    let refused = "Is the server running on that host and accepting TCP/IP connections? connection refused";
    let cases = [
        ("no screenshot recipe", ProofKind::Ui, env_toml(false), "proof:screenshot-recipe:setup"),
        ("no test command", ProofKind::BehaviourOrData, env_toml(true), "proof:test-recipe:setup"),
        ("the script crashes", ProofKind::Ui, env_toml(false) + recipe, "proof:home:setup"),
        ("the database is down", ProofKind::BehaviourOrData, env_toml(false), "proof:service:setup"),
    ];
    for (what, kind, toml, key) in cases {
        let fakes = Fakes::new();
        fakes.worktrees.set_changed_files(&["tests/export.rs"]);
        fakes.worktrees.fail_capture("Cannot find module 'playwright' requireStack: [] Node.js v24.4.0");
        fakes.worktrees.script_on_base("--test export", false, refused);
        fakes.worktrees.script_check("--test export", false, refused);
        let mut engine = proving_card_with(&fakes, &[kind], &toml);

        prove(&mut engine);

        assert_eq!(phase(&engine), (Phase::new("Checks"), Status::NeedsYou), "{what}");
        let record = page(&engine).proving.unwrap();
        assert_eq!(record.retries_used, 0, "{what}");
        let faults = &record.runs[0].faults;
        assert_eq!((faults[0].cause, faults[0].key.as_str()), (Cause::Setup, key), "{what}: {faults:?}");
        assert!(record.stopped.unwrap().contains("Fix: "), "{what}");
    }
}

#[test]
fn a_failure_is_recorded_with_its_cause_and_the_run_it_was_gone_in() {
    let fakes = Fakes::new();
    fakes.worktrees.script_check("cargo test", false, "assertion failed: exports are empty");
    let mut engine = proving_card(&fakes, &[ProofKind::None]);
    prove(&mut engine);
    let fault = page(&engine).proving.unwrap().runs[0].faults[0].clone();
    assert_eq!((fault.cause, fault.source.as_str(), fault.key.as_str(), fault.fixed_by), (Cause::Work, "Check engine tests", "check:engine-tests", None));

    fakes.worktrees.script_check("cargo test", true, "ok");
    engine.dispatch(Command::MoveCard { card: 7, to: Phase::new("Checks"), by: Mover::Founder }).unwrap();
    prove(&mut engine);

    let runs = page(&engine).proving.unwrap().runs;
    assert!(runs[1].passed);
    assert_eq!(runs[0].faults[0].fixed_by, Some(2));
    assert!(runs[1].faults.iter().any(|f| f.cause == Cause::NotProved && f.key == "criterion:not-shown"), "{:?}", runs[1].faults);
}

#[test]
fn the_builder_is_told_which_checks_to_run_before_it_finishes() {
    let fakes = Fakes::new();
    proving_card(&fakes, &[ProofKind::None]);
    let prompt = fakes.agent.requests.lock().unwrap()[0].prompt.clone();
    assert!(prompt.contains("Run them yourself before you say you are done") && prompt.contains("`pnpm build`"), "{prompt}");
}
