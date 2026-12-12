//! UI proof with the board's own browser: a recipe with `serve` and `ready_url` and no `capture`
//! is started, waited for, opened by the browser at the viewport and theme, and stopped.

use factory_board_engine::fakes::{Fakes, ScriptedRun};
use factory_board_engine::{Card, CardPage, Command, Engine, FailureClass, Mover, Phase, PlanState, ProofKind, ResultStatus, Status};

const RECIPE: &str = r#"
[[proof.screenshot]]
name = "home"
url = "http://localhost:3000/"
serve = "pnpm dev"
ready_url = "http://localhost:3000/health"
"#;

fn engine(fakes: &Fakes, extra: &str) -> Engine {
    fakes.repo.put("factory.toml", &format!("[repo]\nbase_branch = \"main\"\n\n[worktree]\nsetup = []\n{RECIPE}{extra}"));
    {
        let mut state = fakes.store.saved.lock().unwrap();
        state.cards.push(Card { id: 7, title: "Look".into(), phase: Phase::new("Building"), waiting: true, status: Status::Idle, kind: Default::default(), created_at: 0 });
        state.github.issues.entry(7).or_default().body = "Body\n\n## Acceptance criteria\n\n1. Looks right\n".into();
        state.plans.insert(
            7,
            factory_board_engine::Plan {
                summary: "x".into(),
                proof_kinds: vec![ProofKind::Ui],
                criteria: vec![factory_board_engine::CriterionPlan { number: 1, proof: ProofKind::Ui, recipe: None }],
                split: Default::default(),
                pr_group: vec![],
                state: PlanState::Approved,
                notes: vec![],
                approved_at: Some(1),
            },
        );
    }
    fakes.agent.scripted.lock().unwrap().push(ScriptedRun::clean("s", &["built"], 0.1, 1));
    fakes.agent.scripted.lock().unwrap().push(ScriptedRun::judging(&[(1, factory_board_engine::Verdict::Shows, "ok")], 0.0));
    fakes.agent.reviewer_finds_nothing();
    let mut engine = Engine::new(fakes.ports(100)).unwrap();
    engine.dispatch(Command::StartRun { card: 7, repo: "/repo".into(), prompt: None }).unwrap();
    engine.dispatch(Command::MoveCard { card: 7, to: Phase::new("Proving"), by: Mover::Agent }).unwrap();
    engine
}

fn prove(engine: &mut Engine) -> CardPage {
    engine.dispatch(Command::RunProving { card: 7, repo: "/repo".into() }).unwrap();
    engine.card_page(7).unwrap()
}

#[test]
fn a_recipe_without_capture_is_served_and_shot_by_the_browser_before_and_after() {
    let fakes = Fakes::new();
    let mut e = engine(&fakes, "");
    let run = prove(&mut e).proving.unwrap().runs.remove(0);
    assert!(run.passed, "{:?} {:?}", run.explanation, run.proofs);
    let item = &run.proofs[0];
    assert_eq!(item.status, ResultStatus::Passed);
    assert_eq!(item.files.len(), 4);
    assert!(fakes.proof.bytes(7, 1, "ui/home-before-dark.png").unwrap().starts_with(b"\x89PNG"));
    assert_eq!(
        fakes.browser.shots(),
        vec![
            "http://localhost:3000/ light 390x844",
            "http://localhost:3000/ dark 390x844",
            "http://localhost:3000/ light 390x844",
            "http://localhost:3000/ dark 390x844",
        ]
    );
    let serve: Vec<String> = fakes.worktrees.commands().into_iter().filter(|c| c.contains("serve")).collect();
    assert_eq!(
        serve,
        vec![
            "/fake/worktrees/card-7 serve on main: pnpm dev until http://localhost:3000/health",
            "/fake/worktrees/card-7 stop serve",
            "/fake/worktrees/card-7 serve: pnpm dev until http://localhost:3000/health",
            "/fake/worktrees/card-7 stop serve",
        ]
    );
}

#[test]
fn an_app_that_never_answers_is_an_environment_failure_and_the_server_is_still_stopped() {
    let fakes = Fakes::new();
    fakes.worktrees.never_ready();
    let mut e = engine(&fakes, "");
    let run = prove(&mut e).proving.unwrap().runs.remove(0);
    let item = &run.proofs[0];
    assert_eq!(item.failure, Some(FailureClass::Environment));
    assert!(item.summary.contains("http://localhost:3000/health") && item.summary.contains("Fix:"), "{}", item.summary);
    assert!(fakes.browser.shots().is_empty());
    assert!(fakes.worktrees.commands().iter().any(|c| c.contains("stop serve")));
}

#[test]
fn a_browser_that_is_not_installed_is_an_environment_failure_with_the_fix() {
    let fakes = Fakes::new();
    fakes.browser.uninstall();
    let mut e = engine(&fakes, "");
    let item = prove(&mut e).proving.unwrap().runs.remove(0).proofs.remove(0);
    assert_eq!(item.failure, Some(FailureClass::Environment));
    assert!(item.summary.contains("Install the browser in Settings"), "{}", item.summary);
    assert!(fakes.worktrees.commands().iter().all(|c| !c.contains("serve")), "nothing is started");
}

#[test]
fn a_login_runs_its_sql_on_the_card_database_then_the_request_in_the_browser() {
    let fakes = Fakes::new();
    let login = r#"
[[proof.screenshot.login]]
sql = "insert into users(email) values ('a@b.c')"

[[proof.screenshot.login]]
request = "http://localhost:3000/api/login"
body = '{"email":"a@b.c"}'
"#;
    let mut e = engine(&fakes, login);
    let run = prove(&mut e).proving.unwrap().runs.remove(0);
    assert!(run.passed, "{:?} {:?}", run.explanation, run.proofs);
    let sql: Vec<String> = fakes.worktrees.commands().into_iter().filter(|c| c.contains("psql")).collect();
    assert_eq!(sql.len(), 2, "once per served app: {sql:?}");
    assert!(sql[0].contains("psql factory_card_7") || sql[0].contains("psql "), "{}", sql[0]);
    assert!(sql[0].contains("'insert into users(email) values ('\\''a@b.c'\\'')'"), "{}", sql[0]);
    assert_eq!(fakes.browser.logins()[0], "POST http://localhost:3000/api/login {\"email\":\"a@b.c\"}");
}

#[test]
fn a_custom_capture_command_still_wins() {
    let fakes = Fakes::new();
    let mut e = engine(&fakes, "capture = \"node shot.mjs\"\n");
    let run = prove(&mut e).proving.unwrap().runs.remove(0);
    assert!(run.passed);
    assert!(fakes.browser.shots().is_empty());
    assert!(fakes.worktrees.commands().iter().any(|c| c.contains("capture on main")));
}

fn config_error(text: &str) -> String {
    let fakes = Fakes::new();
    fakes.repo.put("factory.toml", text);
    fakes.agent.reviewer_finds_nothing();
    let engine = Engine::new(fakes.ports(0)).unwrap();
    engine.project_config("/repo").map(|_| String::new()).unwrap_or_else(|e| e.to_string())
}

#[test]
fn the_config_refuses_urls_that_are_not_localhost_and_bad_login_steps() {
    let base = |extra: &str| format!("[repo]\nbase_branch = \"main\"\n{RECIPE}{extra}");
    assert_eq!(config_error(&base("")), "");
    let remote = config_error(&base("").replace("http://localhost:3000/\"\nserve", "https://example.com/\"\nserve"));
    assert!(remote.contains("localhost"), "{remote}");
    let both = config_error(&base("[[proof.screenshot.login]]\nsql = \"x\"\nrequest = \"http://localhost:1/\"\n"));
    assert!(both.contains("either"), "{both}");
    let remote_login = config_error(&base("[[proof.screenshot.login]]\nrequest = \"http://example.com/\"\n"));
    assert!(remote_login.contains("localhost"), "{remote_login}");
    let late_sql = config_error(&base("[[proof.screenshot.login]]\nrequest = \"http://localhost:1/\"\n\n[[proof.screenshot.login]]\nsql = \"x\"\n"));
    assert!(late_sql.contains("before"), "{late_sql}");
    let bad_json = config_error(&base("[[proof.screenshot.login]]\nrequest = \"http://localhost:1/\"\nbody = \"{nope\"\n"));
    assert!(bad_json.contains("JSON"), "{bad_json}");
    let no_ready = config_error("[repo]\nbase_branch = \"main\"\n[[proof.screenshot]]\nname = \"a\"\nurl = \"http://localhost:1/\"\nserve = \"x\"\n");
    assert!(no_ready.contains("ready_url"), "{no_ready}");
}
