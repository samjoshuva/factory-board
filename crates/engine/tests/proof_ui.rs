//! UI proof through the engine interface: before shots on the base branch, after shots on the
//! finished worktree, from the project's fixed recipe, stored in the proof folder.

use factory_board_engine::fakes::{Fakes, ScriptedRun};
use factory_board_engine::{Card, CardPage, Command, Engine, Mover, Phase, PlanState, ProofKind, ResultStatus, Status};

fn toml(recipes: usize, extra: &str) -> String {
    let mut t = String::from("[repo]\nbase_branch = \"main\"\n\n[worktree]\nsetup = []\n\n");
    for i in 1..=recipes {
        t.push_str(&format!(
            "[[proof.screenshot]]\nname = \"page-{i}\"\nurl = \"http://localhost:1420/{i}\"\nserve = \"pnpm dev\"\nseed = \"pnpm seed\"\ncapture = \"node shot.mjs\"\n{extra}\n"
        ));
    }
    t
}

fn card(fakes: &Fakes, toml: &str) -> Engine {
    fakes.repo.put("factory.toml", toml);
    {
        let mut state = fakes.store.saved.lock().unwrap();
        state.cards.push(Card { id: 7, title: "Look".into(), phase: Phase::new("Build"), waiting: true, status: Status::Idle, kind: Default::default(), created_at: 0 , origin: Default::default()});
        state.github.issues.entry(7).or_default().body = "Body\n\n## Acceptance criteria\n\n1. Looks right\n".into();
        state.plans.insert(
            7,
            factory_board_engine::Plan {
                summary: "x".into(),
                proof_kinds: vec![ProofKind::Ui],
                criteria: vec![factory_board_engine::CriterionPlan { number: 1, proof: ProofKind::Ui, ..Default::default() }],
                split: Default::default(),
                decisions: vec![], pr_group: vec![],
                state: PlanState::Approved,
                notes: vec![],
                approved_at: Some(1),
            },
        );
    }
    fakes.agent.scripted.lock().unwrap().push(ScriptedRun::clean("s", &["built"], 0.1, 1));
    fakes.agent.scripted.lock().unwrap().push(ScriptedRun::judging(&[(1, factory_board_engine::Verdict::Shown, "ok")], 0.0));
    fakes.agent.reviewer_finds_nothing();
    let mut engine = Engine::new(fakes.ports(100)).unwrap();
    engine.dispatch(Command::StartRun { card: 7, repo: "/repo".into(), prompt: None }).unwrap();
    engine.dispatch(Command::MoveCard { card: 7, to: Phase::new("Checks"), by: Mover::Agent }).unwrap();
    engine
}

fn prove(engine: &mut Engine) -> CardPage {
    engine.dispatch(Command::RunProving { card: 7, repo: "/repo".into() }).unwrap();
    engine.card_page(7).unwrap()
}

#[test]
fn a_scenario_stores_before_and_after_in_light_and_dark_as_png() {
    let fakes = Fakes::new();
    let mut engine = card(&fakes, &toml(1, ""));
    let page = prove(&mut engine);
    let run = &page.proving.unwrap().runs[0];
    assert!(run.passed, "{:?}", run.explanation);
    assert_eq!(run.proofs.len(), 1);
    let item = &run.proofs[0];
    assert_eq!(item.kind, ProofKind::Ui);
    assert_eq!(item.status, ResultStatus::Passed);
    assert_eq!(item.files.len(), 4, "{:?}", item.files);
    for name in ["before-light", "before-dark", "after-light", "after-dark"] {
        let file = format!("ui/page-1-{name}.png");
        let bytes = fakes.proof.bytes(7, 1, &file).unwrap_or_else(|| panic!("missing {file}"));
        assert!(bytes.starts_with(b"\x89PNG"), "{file} is not a PNG");
        assert!(item.files.contains(&format!("proof/card-7/run-1/{file}")));
    }
}

#[test]
fn the_recipe_sets_viewport_theme_and_role_and_before_is_taken_on_the_base_branch_first() {
    let fakes = Fakes::new();
    let mut engine = card(&fakes, &toml(1, ""));
    prove(&mut engine);
    let cmds: Vec<String> = fakes.worktrees.commands().into_iter().filter(|c| c.contains("capture")).collect();
    assert_eq!(
        cmds,
        vec![
            "/fake/worktrees/card-7 capture on main: page-1 light 390x844 member",
            "/fake/worktrees/card-7 capture on main: page-1 dark 390x844 member",
            "/fake/worktrees/card-7 capture: page-1 light 390x844 member",
            "/fake/worktrees/card-7 capture: page-1 dark 390x844 member",
        ]
    );
}

#[test]
fn a_base_that_cannot_be_captured_is_reported_and_no_before_is_invented() {
    let fakes = Fakes::new();
    fakes.worktrees.fail_base_capture("base build broke");
    let mut engine = card(&fakes, &toml(1, ""));
    let page = prove(&mut engine);
    let item = &page.proving.unwrap().runs[0].proofs[0];
    assert!(item.summary.contains("before") && item.summary.contains("base build broke"), "{}", item.summary);
    assert_eq!(item.status, ResultStatus::Skipped);
    assert!(item.files.iter().all(|f| f.contains("-after-")), "{:?}", item.files);
    assert!(fakes.proof.bytes(7, 1, "ui/page-1-before-light.png").is_none());
    assert!(fakes.proof.bytes(7, 1, "ui/page-1-after-light.png").is_some());
}

#[test]
fn a_failing_capture_command_fails_the_proof_with_its_output() {
    let fakes = Fakes::new();
    fakes.worktrees.fail_capture("playwright is not installed");
    let mut engine = card(&fakes, &toml(1, ""));
    let page = prove(&mut engine);
    let run = &page.proving.unwrap().runs[0];
    assert!(!run.passed);
    assert_eq!(run.proofs[0].status, ResultStatus::Failed);
    assert!(run.proofs[0].summary.contains("playwright is not installed"), "{}", run.proofs[0].summary);
}

#[test]
fn at_most_eight_pairs_per_ticket_extra_ones_are_ignored_with_a_note() {
    let fakes = Fakes::new();
    // Three scenarios x two themes = six pairs fit; five scenarios = ten pairs, two are over.
    let mut engine = card(&fakes, &toml(5, ""));
    let page = prove(&mut engine);
    let run = &page.proving.unwrap().runs[0];
    let files: usize = run.proofs.iter().map(|p| p.files.len()).sum();
    assert_eq!(files, 8 * 2);
    let notes: Vec<&str> = run.proofs.iter().map(|p| p.summary.as_str()).collect();
    assert!(notes.iter().any(|s| s.contains("At most 8")), "{notes:?}");
    assert!(fakes.proof.bytes(7, 1, "ui/page-5-after-light.png").is_none());
}

#[test]
fn a_ui_plan_without_a_recipe_fails_with_the_fix() {
    let fakes = Fakes::new();
    let mut engine = card(&fakes, &toml(0, ""));
    let page = prove(&mut engine);
    let run = &page.proving.unwrap().runs[0];
    assert!(!run.passed);
    assert!(run.explanation.as_deref().unwrap().contains("proof.screenshot"), "{:?}", run.explanation);
}
