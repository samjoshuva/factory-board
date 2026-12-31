//! Each criterion has the proof its plan names, and its own evidence: a test by its name, a page,
//! what a command prints, or a person's look.

use factory_board_engine::fakes::{Fakes, ScriptedRun};
use factory_board_engine::{Card, CardPage, Cause, Command, CriterionPlan, CriterionState, Engine, Mover, Phase, Plan, PlanDraft, PlanState, ProofKind, ProvingRun, ResultStatus, Status, Verdict};

const BODY: &str = "Export the board.\n\n## Acceptance criteria\n\n1. Export writes a file\n2. An empty board writes a header\n";
const FILE: &str = "tests/export.test.ts";

fn toml(test: &str) -> String {
    format!("[repo]\nbase_branch = \"main\"\n\n[proof.behaviour]\ntest = \"{test}\"\ntest_paths = [\"tests/**\"]\n\n[limits]\nretries = 2\n")
}

const BY_NAME: &str = "vitest run {file} -t {name}";

fn test_of(number: u32, name: &str) -> CriterionPlan {
    CriterionPlan { number, proof: ProofKind::BehaviourOrData, test_file: Some(FILE.into()), test_name: Some(name.into()), ..Default::default() }
}

fn command_of(number: u32, command: &str) -> CriterionPlan {
    CriterionPlan { number, proof: ProofKind::Command, command: Some(command.into()), expect: Some("three rows".into()), ..Default::default() }
}

/// Card 7, built with this approved plan and in Checks; the reviewer says every criterion is shown.
fn built(test: &str, criteria: Vec<CriterionPlan>) -> (Fakes, Engine) {
    let fakes = Fakes::new();
    fakes.repo.put("factory.toml", &toml(test));
    {
        let mut state = fakes.store.saved.lock().unwrap();
        state.cards.push(Card { id: 7, title: "Export".into(), phase: Phase::new("Build"), waiting: true, status: Status::Idle, kind: Default::default(), created_at: 0, origin: Default::default() });
        state.github.issues.entry(7).or_default().body = BODY.into();
        let mut proof_kinds = vec![];
        for c in &criteria {
            if !proof_kinds.contains(&c.proof) {
                proof_kinds.push(c.proof);
            }
        }
        state.plans.insert(7, Plan { summary: "Add export".into(), proof_kinds, criteria, split: vec![], decisions: vec![], pr_group: vec![], state: PlanState::Approved, notes: vec![], approved_at: Some(1) });
    }
    fakes.worktrees.set_changed_files(&["src/export.ts", FILE]);
    fakes.agent.scripted.lock().unwrap().extend([
        ScriptedRun::clean("build", &["Built it"], 0.1, 3),
        ScriptedRun::judging(&[(1, Verdict::Shown, "seen"), (2, Verdict::Shown, "seen")], 0.0),
    ]);
    let mut engine = Engine::new(fakes.ports(100)).unwrap();
    engine.dispatch(Command::StartRun { card: 7, repo: "/repo".into(), prompt: None }).unwrap();
    engine.dispatch(Command::MoveCard { card: 7, to: Phase::new("Checks"), by: Mover::Agent }).unwrap();
    (fakes, engine)
}

fn prove(engine: &mut Engine) -> (ProvingRun, CardPage) {
    engine.dispatch(Command::RunProving { card: 7, repo: "/repo".into() }).unwrap();
    let page = engine.card_page(7).unwrap();
    (page.proving.clone().unwrap().runs[0].clone(), page)
}

#[test]
fn two_criteria_proved_by_different_tests_have_different_evidence() {
    let (fakes, mut engine) = built(BY_NAME, vec![test_of(1, "writes a file"), test_of(2, "writes a header")]);
    fakes.worktrees.script_on_base("vitest", false, "FAILED");
    fakes.worktrees.script_check("-t 'writes a file'", true, "ok: a file");
    fakes.worktrees.script_check("-t 'writes a header'", true, "ok: a header");

    let (run, page) = prove(&mut engine);

    assert!(run.passed, "{:?}", run.explanation);
    let ran = fakes.worktrees.commands();
    assert!(ran.contains(&format!("/fake/worktrees/card-7 on main + [{FILE}]: vitest run '{FILE}' -t 'writes a file'")), "{ran:?}");
    let links: Vec<_> = page.criteria.iter().map(|c| c.evidence.clone().unwrap()).collect();
    assert_eq!(links, ["proof/card-7/run-1/behaviour/criterion-1-after.log", "proof/card-7/run-1/behaviour/criterion-2-after.log"]);
    let first = fakes.proof.text(7, 1, "behaviour/criterion-1-after.log").unwrap();
    assert!(first.contains("run alone") && first.contains("ok: a file") && !first.contains("a header"), "{first}");
    let prompt = fakes.agent.requests.lock().unwrap().last().unwrap().prompt.clone();
    assert!(prompt.contains("ok: a file") && prompt.contains("ok: a header"), "the reviewer reads each");
}

#[test]
fn one_test_that_does_not_fail_first_names_its_criterion_and_goes_back_to_the_builder() {
    let (fakes, mut engine) = built(BY_NAME, vec![test_of(1, "writes a file"), test_of(2, "writes a header")]);
    fakes.worktrees.script_on_base("-t 'writes a file'", false, "FAILED");
    fakes.worktrees.script_on_base("-t 'writes a header'", true, "0 tests ran");

    let (run, page) = prove(&mut engine);

    assert!(!run.passed);
    assert_eq!(run.proofs.iter().map(|p| p.status).collect::<Vec<_>>(), [ResultStatus::Passed, ResultStatus::Failed]);
    assert_eq!(run.faults.iter().map(|f| (f.cause, f.key.as_str())).collect::<Vec<_>>(), [(Cause::Work, "proof:failing-first-test")], "the same key whichever criterion it is");
    assert!(run.explanation.unwrap().contains("Criterion 2: The test passed without the change"));
    assert!(page.criteria.iter().all(|c| c.state == CriterionState::Pending));
    assert_eq!(page.card.phase, Phase::new("Build"));
}

#[test]
fn a_test_the_builder_put_somewhere_else_goes_back_with_where_it_belongs() {
    let mut elsewhere = test_of(1, "writes a file");
    elsewhere.test_file = Some("tests/other.test.ts".into());
    let (_, mut engine) = built(BY_NAME, vec![elsewhere]);
    let (run, _) = prove(&mut engine);
    assert!(run.explanation.unwrap().contains("\"writes a file\" in tests/other.test.ts, and that file was not added or changed"));
    assert_eq!(run.faults[0].cause, Cause::Work);
}

#[test]
fn a_runner_that_cannot_pick_a_test_runs_its_file_and_says_so() {
    let (fakes, mut engine) = built("vitest run {files}", vec![test_of(1, "writes a file")]);
    fakes.worktrees.script_on_base("vitest", false, "FAILED");
    prove(&mut engine);
    let log = fakes.proof.text(7, 1, "behaviour/criterion-1-after.log").unwrap();
    assert!(log.contains("cannot run one test by name, so this is its whole file"), "{log}");
}

#[test]
fn a_test_that_only_fails_to_load_on_the_base_branch_is_recorded_as_such() {
    let (fakes, mut engine) = built(BY_NAME, vec![test_of(1, "writes a file")]);
    fakes.worktrees.script_on_base("vitest", false, "Error: Cannot find module '../src/export'");
    let (run, _) = prove(&mut engine);
    assert!(run.proofs[0].summary.contains("Could not be loaded on the base branch"), "{}", run.proofs[0].summary);
    assert!(fakes.proof.text(7, 1, "behaviour/criterion-1-after.log").unwrap().contains("says nothing about the behaviour"));
}

#[test]
fn what_a_command_prints_is_the_evidence_of_its_criterion() {
    let (fakes, mut engine) = built(BY_NAME, vec![command_of(1, "./export --db {db}"), CriterionPlan { number: 2, ..Default::default() }]);
    fakes.worktrees.script_check("./export", true, "row 1\nrow 2\nrow 3");

    let (run, page) = prove(&mut engine);

    assert!(run.proofs.iter().all(|p| p.kind == ProofKind::Command && p.status == ResultStatus::Passed), "{:?}", run.proofs);
    assert_eq!(page.criteria[0].evidence.as_deref(), Some("proof/card-7/run-1/command/criterion-1.txt"));
    let kept = fakes.proof.text(7, 1, "command/criterion-1.txt").unwrap();
    assert!(kept.contains("three rows") && kept.contains("row 3") && kept.contains("--db factory_card_7"), "{kept}");
    assert_eq!(page.criteria[1].state, CriterionState::Pending, "the second is for the person to look at");
}

#[test]
fn a_command_that_ends_badly_is_the_works_and_one_that_cannot_run_is_the_setups() {
    for (starts, cause) in [(true, Cause::Work), (false, Cause::Setup)] {
        let (fakes, mut engine) = built(BY_NAME, vec![command_of(1, "./export")]);
        if starts {
            fakes.worktrees.script_check("./export", false, "no such board");
        } else {
            fakes.worktrees.script_unstartable("./export");
        }
        let (run, _) = prove(&mut engine);
        assert_eq!(run.faults[0].cause, cause, "{:?}", run.faults);
        assert!(run.faults[0].key.starts_with("proof:command"));
    }
}

#[test]
fn a_command_never_reaches_a_shared_database() {
    for command in ["psql postgres://db.internal/app -c 'select 1'", "DATABASE_URL=$PROD_URL ./count", "./count --env production"] {
        let (fakes, mut engine) = built(BY_NAME, vec![command_of(1, command)]);
        let (run, _) = prove(&mut engine);
        assert!(run.explanation.unwrap().contains("shared or production database"), "{command}");
        assert!(!fakes.worktrees.commands().iter().any(|c| c.contains(command)));
    }
}

/// What the board keeps of a drafted plan's criteria.
fn drafted(criteria: Vec<CriterionPlan>) -> Plan {
    let fakes = Fakes::new();
    fakes.repo.put("factory.toml", &toml(BY_NAME));
    {
        let mut state = fakes.store.saved.lock().unwrap();
        state.cards.push(Card { id: 1, title: "Export".into(), phase: Phase::new("Plan"), waiting: false, status: Status::Idle, kind: Default::default(), created_at: 0, origin: Default::default() });
        state.github.issues.entry(1).or_default().body = BODY.into();
    }
    fakes.agent.scripted.lock().unwrap().push(ScriptedRun::planning("plan", PlanDraft { summary: "Add it".into(), criteria, ..Default::default() }));
    let mut engine = Engine::new(fakes.ports(100)).unwrap();
    engine.dispatch(Command::PlanCard { card: 1, repo: "/repo".into() }).unwrap();
    engine.state().plans[&1].clone()
}

#[test]
fn a_plan_keeps_what_each_proof_needs_and_leaves_to_you_what_it_names_no_proof_for() {
    let plan = drafted(vec![test_of(1, "writes a file")]);
    assert_eq!(plan.criteria, [test_of(1, "writes a file"), CriterionPlan { number: 2, ..Default::default() }]);
    assert_eq!(plan.proof_kinds, [ProofKind::BehaviourOrData]);
}

#[test]
fn a_test_outside_the_project_and_a_command_with_nothing_to_run_are_not_kept() {
    let outside = CriterionPlan { test_file: Some("../../etc/passwd".into()), ..test_of(1, "x") };
    let empty = CriterionPlan { command: Some("  ".into()), ..command_of(2, "") };
    let plan = drafted(vec![outside, empty]);
    assert_eq!((plan.criteria[0].test_file.clone(), plan.criteria[0].test_name.clone()), (None, None));
    assert_eq!(plan.criteria[1].proof, ProofKind::None);
}

#[test]
fn the_words_a_planning_agent_uses_are_read() {
    let kinds: Vec<ProofKind> = serde_json::from_str(r#"["test", "screenshot", "command", "you", "ui", "behaviour_or_data", "none"]"#).unwrap();
    use ProofKind::*;
    assert_eq!(kinds, [BehaviourOrData, Ui, Command, None, Ui, BehaviourOrData, None]);
}
