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

/// A card with three criteria, shown by these pages.
fn with_pages(fakes: &Fakes, recipe: &str, pages: &[Option<&str>]) -> Engine {
    drop(engine(fakes, ""));
    let shown: Vec<_> = (1..=pages.len() as u32).map(|n| (n, factory_board_engine::Verdict::Shown, "ok")).collect();
    fakes.agent.scripted.lock().unwrap()[0] = ScriptedRun::judging(&shown, 0.0);
    fakes.repo.put("factory.toml", &format!("[repo]\nbase_branch = \"main\"\n{recipe}"));
    {
        let mut state = fakes.store.saved.lock().unwrap();
        let list: String = (1..=pages.len()).map(|n| format!("{n}. Thing {n}\n")).collect();
        state.github.issues.entry(7).or_default().body = format!("Body\n\n## Acceptance criteria\n\n{list}");
        state.plans.get_mut(&7).unwrap().criteria = pages
            .iter()
            .enumerate()
            .map(|(i, p)| factory_board_engine::CriterionPlan { number: i as u32 + 1, proof: ProofKind::Ui, page: p.map(String::from), ..Default::default() })
            .collect();
    }
    Engine::new(fakes.ports(100)).unwrap()
}

const OWN_PORT: &str = r#"
[[proof.screenshot]]
name = "app"
url = "http://localhost:{port}/"
serve = "pnpm dev --port {port}"
ready_url = "http://localhost:{port}/"
"#;

#[test]
fn each_criterion_is_shown_by_the_page_it_names_from_one_start_of_the_app() {
    let fakes = Fakes::new();
    let mut e = with_pages(&fakes, OWN_PORT, &[Some("/skills"), Some("/clients?tab=lead"), Some("/skills")]);
    let page = prove(&mut e);
    let run = &page.proving.as_ref().unwrap().runs[0];
    let names: Vec<&str> = run.proofs.iter().map(|p| p.name.as_str()).collect();
    assert_eq!(names, ["app /skills", "app /clients?tab=lead"], "{:?}", run.explanation);
    assert_eq!(
        fakes.browser.shots()[..4],
        [
            "http://localhost:42007/skills light 390x844",
            "http://localhost:42007/skills dark 390x844",
            "http://localhost:42007/clients?tab=lead light 390x844",
            "http://localhost:42007/clients?tab=lead dark 390x844",
        ]
    );
    let serves: Vec<String> = fakes.worktrees.commands().into_iter().filter(|c| c.contains(" until ")).collect();
    assert_eq!(serves.len(), 2, "once on the base, once with the change: {serves:?}");
    assert!(serves[1].contains("pnpm dev --port 42007 until http://localhost:42007/"), "{}", serves[1]);
    let evidence = |n: u32| e.state().criteria[&7][&n].evidence.clone().unwrap();
    assert!(evidence(1).ends_with("ui/app-skills-after-light.png") && evidence(3) == evidence(1), "{}", evidence(1));
    assert!(evidence(2).ends_with("ui/app-clients-tab-lead-after-light.png"), "{}", evidence(2));
}

#[test]
fn a_criterion_that_names_no_page_is_not_proved_by_a_screenshot_of_another() {
    let fakes = Fakes::new();
    let mut e = with_pages(&fakes, OWN_PORT, &[Some("/skills"), None]);
    prove(&mut e);
    let proved = e.state().criteria.get(&7).cloned().unwrap_or_default();
    assert!(proved.contains_key(&1) && !proved.contains_key(&2), "{proved:?}");
    assert!(e.timeline(7).iter().any(|t| t.text.contains("names no page for criteria 2")));
}

#[test]
fn a_page_cannot_lead_the_browser_off_this_machine() {
    let fakes = Fakes::new();
    let mut e = with_pages(&fakes, OWN_PORT, &[Some("//example.com/"), Some("https://example.com/"), Some("@example.com/")]);
    prove(&mut e);
    assert!(!fakes.browser.shots().is_empty());
    assert!(fakes.browser.shots().iter().all(|s| s.starts_with("http://localhost:42007/ ")), "{:?}", fakes.browser.shots());
}

#[test]
fn a_capture_command_is_given_the_page_the_criterion_names() {
    let fakes = Fakes::new();
    let recipe = "[[proof.screenshot]]\nname = \"today\"\nurl = \"http://localhost/today\"\ncapture = \"node shot.mjs\"\n";
    let mut e = with_pages(&fakes, recipe, &[Some("/pipeline"), Some("/today")]);
    let page = prove(&mut e);
    let names: Vec<String> = page.proving.unwrap().runs[0].proofs.iter().map(|p| p.name.clone()).collect();
    assert_eq!(names, ["today /pipeline", "today"], "the recipe's own page keeps its name");
    let urls = fakes.worktrees.capture_urls();
    assert_eq!((urls[0].as_str(), urls[2].as_str()), ("http://localhost/pipeline", "http://localhost/today"));
}
