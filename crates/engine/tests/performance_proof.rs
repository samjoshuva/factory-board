//! Performance proof through the engine interface: scripted measurements in fake worktrees.

use factory_board_engine::fakes::{Fakes, ScriptedRun};
use factory_board_engine::{
    Card, CardPage, Command, CriterionState, Engine, Mover, Phase, PlanState, ProofKind, ResultStatus, Status,
};

fn toml_with(extra: &str) -> String {
    format!(
        r#"
[repo]
base_branch = "main"

[worktree]
setup = ["createdb {{db}}"]

[proof.performance]
build = "pnpm build"
run = "node measure.js --db {{db}}"
warmup = 1
runs = 3
criteria = [1]
{extra}
"#
    )
}

const BODY: &str = "Faster list.\n\n## Acceptance criteria\n\n1. The list loads faster\n";

fn proving_card(fakes: &Fakes, toml: &str) -> Engine {
    fakes.repo.put("factory.toml", toml);
    {
        let mut state = fakes.store.saved.lock().unwrap();
        state.cards.push(Card {
            id: 7,
            title: "Faster".into(),
            phase: Phase::new("Building"), waiting: true,
            status: Status::Idle,
            kind: Default::default(),
            created_at: 0, origin: Default::default(),
        });
        state.github.issues.entry(7).or_default().body = BODY.into();
        state.plans.insert(
            7,
            factory_board_engine::Plan {
                summary: "Speed up".into(),
                proof_kinds: vec![ProofKind::Performance],
                criteria: vec![factory_board_engine::CriterionPlan { number: 1, proof: ProofKind::Performance, recipe: None, page: None }],
                split: Default::default(),
                pr_group: vec![],
                state: PlanState::Approved,
                notes: vec![],
                approved_at: Some(1),
            },
        );
    }
    fakes.agent.scripted.lock().unwrap().push(ScriptedRun::clean("sess-1", &["Built it"], 0.1, 3));
    fakes.agent.scripted.lock().unwrap().push(ScriptedRun::judging(&[(1, factory_board_engine::Verdict::Shows, "ok")], 0.0));
    fakes.agent.reviewer_finds_nothing();
    let mut engine = Engine::new(fakes.ports(100)).unwrap();
    engine.dispatch(Command::StartRun { card: 7, repo: "/repo".into(), prompt: None }).unwrap();
    engine.dispatch(Command::MoveCard { card: 7, to: Phase::new("Proving"), by: Mover::Agent }).unwrap();
    engine
}

fn page(engine: &Engine) -> CardPage {
    engine.card_page(7).unwrap()
}

fn prove(engine: &mut Engine) {
    engine.dispatch(Command::RunProving { card: 7, repo: "/repo".into() }).unwrap();
}

#[test]
fn a_clear_difference_passes_with_median_spread_runs_and_commits() {
    let fakes = Fakes::new();
    // Warm-up first, then three runs.
    fakes.worktrees.script_measurements("measure.js", true, &[900.0, 520.0, 500.0, 510.0]);
    fakes.worktrees.script_measurements("measure.js", false, &[400.0, 300.0, 310.0, 305.0]);
    fakes.worktrees.set_commits("abc1234", "def5678");
    let mut engine = proving_card(&fakes, &toml_with(""));

    prove(&mut engine);

    let run = &page(&engine).proving.unwrap().runs[0];
    assert!(run.passed, "{:?}", run.explanation);
    let item = &run.proofs[0];
    assert_eq!(item.kind, ProofKind::Performance);
    assert_eq!(item.status, ResultStatus::Passed);
    for needle in ["510", "305", "20", "10", "3 runs", "abc1234", "def5678"] {
        assert!(item.summary.contains(needle), "missing {needle}: {}", item.summary);
    }
    // Production build on the private database, both sides, warm-up discarded.
    let commands = fakes.worktrees.commands();
    assert!(commands.contains(&"/fake/worktrees/card-7 on main: pnpm build".to_string()));
    assert!(commands.contains(&"/fake/worktrees/card-7: pnpm build".to_string()));
    assert!(commands.iter().filter(|c| c.contains("node measure.js --db factory_card_7")).count() >= 8);
    // Raw numbers are kept as evidence, and the criterion links to the result.
    assert!(fakes.proof.text(7, 1, "performance/before.txt").unwrap().contains("520"));
    assert!(fakes.proof.text(7, 1, "performance/after.txt").unwrap().contains("300"));
    assert!(fakes.proof.text(7, 1, "performance/result.txt").unwrap().contains("abc1234"));
    let criteria = page(&engine).criteria;
    assert_eq!(criteria[0].state, CriterionState::Proved);
    assert_eq!(criteria[0].evidence.as_deref(), Some("proof/card-7/run-1/performance/result.txt"));
}

#[test]
fn a_change_within_the_noise_fails_with_a_plain_explanation() {
    let fakes = Fakes::new();
    fakes.worktrees.script_measurements("measure.js", true, &[900.0, 500.0, 540.0, 520.0]);
    fakes.worktrees.script_measurements("measure.js", false, &[900.0, 505.0, 535.0, 515.0]);
    let mut engine = proving_card(&fakes, &toml_with(""));

    prove(&mut engine);

    let run = &page(&engine).proving.unwrap().runs[0];
    assert!(!run.passed);
    assert_eq!(run.proofs[0].status, ResultStatus::Failed);
    let why = run.explanation.as_deref().unwrap();
    assert!(why.contains("smaller than the spread"), "{why}");
    assert!(why.contains("40"), "{why}");
    assert_eq!(page(&engine).criteria[0].state, CriterionState::Pending);
}

#[test]
fn a_failing_build_or_unreadable_measurement_fails_with_the_fix() {
    let fakes = Fakes::new();
    fakes.worktrees.script_on_base("pnpm build", false, "error: no such script");
    let mut engine = proving_card(&fakes, &toml_with(""));
    prove(&mut engine);
    let run = &page(&engine).proving.unwrap().runs[0];
    assert!(!run.passed);
    assert!(run.explanation.as_deref().unwrap().contains("build"), "{:?}", run.explanation);

    // The measuring command printed no number.
    let fakes = Fakes::new();
    let mut engine = proving_card(&fakes, &toml_with(""));
    prove(&mut engine);
    let run = &page(&engine).proving.unwrap().runs[0];
    assert!(!run.passed);
    assert!(run.explanation.as_deref().unwrap().contains("number"), "{:?}", run.explanation);
}

#[test]
fn the_plan_asks_for_performance_proof_but_the_project_has_no_recipe() {
    let fakes = Fakes::new();
    let mut engine = proving_card(&fakes, "[repo]\nbase_branch = \"main\"\n");
    prove(&mut engine);
    let run = &page(&engine).proving.unwrap().runs[0];
    assert!(!run.passed);
    assert!(run.explanation.as_deref().unwrap().contains("[proof.performance]"), "{:?}", run.explanation);
}

fn load_err(text: &str) -> String {
    let fakes = Fakes::new();
    fakes.repo.put("factory.toml", text);
    fakes.agent.reviewer_finds_nothing();
    let engine = Engine::new(fakes.ports(0)).unwrap();
    engine.project_config("/repo").unwrap_err().to_string()
}

fn recipe(build: &str, run: &str, tail: &str) -> String {
    format!("[repo]\nbase_branch = \"main\"\n\n[proof.performance]\nbuild = \"{build}\"\nrun = \"{run}\"\n{tail}")
}

#[test]
fn a_recipe_that_uses_a_dev_server_is_rejected_naming_line_and_fix() {
    for (build, run) in [("pnpm dev", "node measure.js"), ("pnpm build", "npm run dev & node measure.js"), ("vite build", "next dev")] {
        let e = load_err(&recipe(build, run, ""));
        assert!(e.contains("dev server"), "{e}");
        assert!(e.contains("Fix:"), "{e}");
        assert!(e.contains("line "), "{e}");
    }
    let e = load_err(&recipe("pnpm dev", "node measure.js", ""));
    assert!(e.contains("line 5"), "{e}");
}

#[test]
fn a_recipe_that_points_at_a_shared_or_production_database_is_rejected() {
    for run in [
        "DATABASE_URL=postgres://db.example.com/app node measure.js",
        "psql postgresql://prod-db/app -f q.sql",
        "node measure.js --db production",
        "DATABASE_URL=$PROD_DATABASE_URL node measure.js",
    ] {
        let e = load_err(&recipe("pnpm build", run, ""));
        assert!(e.contains("private database"), "{run}: {e}");
        assert!(e.contains("{db}"), "{e}");
    }
}

#[test]
fn a_recipe_on_the_private_database_is_accepted_and_needs_a_warm_up() {
    let fakes = Fakes::new();
    fakes.repo.put("factory.toml", &recipe("pnpm build", "DATABASE_URL=postgres:///{db} node measure.js", ""));
    let engine = Engine::new(fakes.ports(0)).unwrap();
    assert!(engine.project_config("/repo").is_ok());

    let e = load_err(&recipe("pnpm build", "node measure.js", "warmup = 0\n"));
    assert!(e.contains("warm-up"), "{e}");
}
