//! Readiness: trying the Project on its base branch with no Card and no agent.

use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Arc;

use factory_board_engine::fakes::Fakes;
use factory_board_engine::ports::Clock;
use factory_board_engine::{Command, Engine, Event, ReadinessItem, ReadyState};

const DIR: &str = "/repo";

struct Now(Arc<AtomicU64>);
impl Clock for Now {
    fn now_unix(&self) -> u64 {
        self.0.load(Ordering::SeqCst)
    }
}

const FILE: &str = r#"[repo]
base_branch = "main"

[worktree]
setup = ["prepare it"]
teardown = ["clean up"]

[[services]]
name = "db"
ready = "pg_isready"
start = "docker start pg"

[[checks]]
name = "lint"
command = "run lint"

[[checks]]
name = "tests"
command = "run tests"
"#;

fn engine(file: &str) -> (Fakes, Engine) {
    let fakes = Fakes::new();
    fakes.repo.put("factory.toml", file);
    let engine = Engine::new(fakes.ports(1_000)).unwrap();
    (fakes, engine)
}

fn try_it(engine: &mut Engine) -> Vec<ReadinessItem> {
    engine.dispatch(Command::TryProject { repo: DIR.into() }).unwrap();
    engine.readiness(DIR).expect("a result").items
}

fn item<'a>(items: &'a [ReadinessItem], name: &str) -> &'a ReadinessItem {
    items.iter().find(|i| i.name == name).unwrap_or_else(|| panic!("no item {name}: {:?}", items.iter().map(|i| &i.name).collect::<Vec<_>>()))
}

#[test]
fn a_project_that_works_is_ready_and_each_item_says_so() {
    let (_, mut engine) = engine(FILE);
    let items = try_it(&mut engine);

    for name in ["Project file", "Agent", "Command sandbox", "Service db", "Setup", "Check lint", "Check tests"] {
        assert_eq!(item(&items, name).state, ReadyState::Ready, "{name}");
    }
    let view = engine.readiness(DIR).unwrap();
    assert!(view.ready && view.trusted);
}

#[test]
fn every_item_is_reported_when_several_fail_and_what_could_not_run_names_what_it_waits_for() {
    let (fakes, mut engine) = engine(FILE);
    fakes.agent.set_agent_status("claude", true, false);
    fakes.worktrees.fail_commands_containing("prepare it");
    let items = try_it(&mut engine);

    assert_eq!(item(&items, "Agent").state, ReadyState::NotReady);
    let setup = item(&items, "Setup");
    assert_eq!(setup.state, ReadyState::NotReady);
    assert_eq!(setup.ran.as_deref(), Some("prepare it"));
    assert!(setup.output.as_deref().is_some_and(|o| !o.is_empty()));
    assert!(setup.fix.as_deref().is_some_and(|f| !f.is_empty()));
    for check in ["Check lint", "Check tests"] {
        let c = item(&items, check);
        assert_eq!((c.state, c.waits_for.as_deref()), (ReadyState::NotTried, Some("Setup")), "{check}");
    }
    assert!(!engine.readiness(DIR).unwrap().ready);
}

#[test]
fn every_check_is_run_and_a_failing_one_does_not_stop_the_others() {
    let (fakes, mut engine) = engine(FILE);
    fakes.worktrees.script_check("run lint", false, "3 problems found");
    fakes.worktrees.script_check("run tests", false, "1 test failed");
    let items = try_it(&mut engine);

    let lint = item(&items, "Check lint");
    assert_eq!((lint.state, lint.ran.as_deref(), lint.output.as_deref()), (ReadyState::NotReady, Some("run lint"), Some("3 problems found")));
    assert!(lint.fix.is_some());
    assert_eq!(item(&items, "Check tests").state, ReadyState::NotReady);
}

#[test]
fn a_service_that_is_down_holds_back_setup_and_the_checks_but_not_the_agent() {
    let (fakes, mut engine) = engine(FILE);
    fakes.worktrees.service_down("db");
    let items = try_it(&mut engine);

    assert_eq!(item(&items, "Service db").state, ReadyState::NotReady);
    assert_eq!(item(&items, "Setup").waits_for.as_deref(), Some("Service db"));
    assert_eq!(item(&items, "Agent").state, ReadyState::Ready);
}

#[test]
fn what_the_project_file_does_not_have_is_not_set_up_and_does_not_make_it_not_ready() {
    let (_, mut engine) = engine("[repo]\nbase_branch = \"main\"\n");
    let items = try_it(&mut engine);

    for name in ["Screenshot recipes", "Behaviour proof", "Performance proof", "Checks", "Setup"] {
        assert_eq!(item(&items, name).state, ReadyState::NotSetUp, "{name}");
    }
    assert!(engine.readiness(DIR).unwrap().ready, "a Project with no web page is ready without a recipe");
}

#[test]
fn commands_run_in_a_checkout_of_the_base_branch_with_a_database_and_port_no_card_has() {
    let (fakes, mut engine) = engine(&format!("{FILE}\n[worktree.x]\n").replace("\n[worktree.x]\n", "\n"));
    try_it(&mut engine);

    let envs = fakes.worktrees.envs();
    let (_, env) = envs.iter().find(|(c, _)| c.contains("run lint")).expect("the Check ran");
    let var = |name: &str| env.vars.iter().find(|(n, _)| n == name).map(|(_, v)| v.clone());
    assert_eq!(var("FACTORY_DB_NAME").as_deref(), Some("factory_readiness"));
    let port: u64 = var("FACTORY_PORT").unwrap().parse().unwrap();
    assert!(!(42_000..=48_999).contains(&port), "{port} is in the Cards' range");
    assert!(env.sandbox.is_some(), "the sandbox of a Card's commands");
    assert!(fakes.worktrees.commands().iter().all(|c| c.starts_with("/fake/checkouts/") || c.starts_with(DIR) || c.contains("service")), "{:?}", fakes.worktrees.commands());
}

#[test]
fn the_checkout_is_removed_and_teardown_has_run_after_a_pass_and_after_a_failure() {
    for fail in [false, true] {
        let (fakes, mut engine) = engine(FILE);
        if fail {
            fakes.worktrees.fail_commands_containing("prepare it");
        }
        try_it(&mut engine);

        assert!(fakes.worktrees.open_checkouts().is_empty(), "fail={fail}");
        let cleanups = fakes.worktrees.commands().iter().filter(|c| c.ends_with("clean up")).count();
        assert!(cleanups >= 1, "fail={fail}: teardown ran");
        let last = fakes.worktrees.commands().into_iter().rev().find(|c| c.contains(": ")).unwrap();
        assert!(last.ends_with("clean up"), "fail={fail}: teardown runs last, not {last}");
    }
}

#[test]
fn a_try_that_is_stopped_leaves_the_rest_not_tried_and_still_cleans_up() {
    let (fakes, mut engine) = engine(FILE);
    let prepared = engine.prepare_readiness(DIR);
    let stop = std::sync::atomic::AtomicBool::new(true);
    let report = prepared.execute(&stop);
    engine.finish_readiness(report).unwrap();

    let items = engine.readiness(DIR).unwrap().items;
    assert_eq!(item(&items, "Check lint").state, ReadyState::NotTried);
    assert!(fakes.worktrees.open_checkouts().is_empty());
}

#[test]
fn a_try_starts_no_agent() {
    let (fakes, mut engine) = engine(FILE);
    try_it(&mut engine);

    assert!(fakes.agent.calls().is_empty(), "{:?}", fakes.agent.calls());
}

#[test]
fn nothing_a_person_has_not_read_is_run_and_no_secret_value_is_kept() {
    let file = format!("{FILE}\n[review]\ne2e = \"run the agentic suite\"\n\n[sandbox]\nagent = \"docker\"\n");
    let (fakes, mut engine) = engine(&file);
    fakes.repo.put(
        "blueprint.toml",
        r#"version = 1
default = "software"

[blueprints.software]

[[blueprints.software.phases]]
name = "Building"
step = "agent"

[[blueprints.software.phases]]
name = "Proving"
step = "checks"
project_checks = true
commands = ["./unread.sh"]

[[blueprints.software.phases]]
name = "Review"
step = "approval"

[[blueprints.software.phases]]
name = "Ship"
step = "deliver"
commands = ["./deploy.sh"]
secrets = ["DEPLOY_TOKEN"]
"#,
    );
    engine
        .dispatch(Command::SetSecret { repo: DIR.into(), name: "DEPLOY_TOKEN".into(), value: factory_board_engine::Secret("super-secret-value".into()) })
        .unwrap();
    let items = try_it(&mut engine);

    let ran = fakes.worktrees.commands().join("\n");
    assert!(!ran.contains("unread.sh"), "an unapproved phase command is not run");
    assert!(!ran.contains("deploy.sh"), "a delivery command is never run");
    assert!(!ran.contains("agentic suite"), "the end-to-end suite is never run");
    let phase = items.iter().find(|i| i.name.starts_with("Phase command")).expect("listed");
    assert_eq!(phase.state, ReadyState::NotReady);
    assert_eq!(item(&items, "End-to-end suite").state, ReadyState::NotTried);
    assert_eq!(item(&items, "Agent sandbox").state, ReadyState::NotTried);
    assert_eq!(item(&items, "Delivery secret DEPLOY_TOKEN").state, ReadyState::Ready, "stored, and only its name is looked at");
    let kept = serde_json::to_string(&engine.state().readiness).unwrap();
    assert!(!kept.contains("super-secret-value"));
}

#[test]
fn a_changed_project_file_makes_the_result_untrusted_but_a_merge_within_a_day_does_not() {
    let (fakes, mut engine) = engine(FILE);
    try_it(&mut engine);
    assert!(engine.readiness(DIR).unwrap().trusted);

    fakes.worktrees.set_commits("merged-later", "x");
    assert!(engine.readiness(DIR).unwrap().trusted, "the base moved, and the result is under a day old");

    fakes.repo.put("factory.toml", &FILE.replace("run tests", "run all the tests"));
    assert!(!engine.readiness(DIR).unwrap().trusted, "the project file changed");
}

#[test]
fn a_result_a_day_old_is_trusted_only_while_the_base_has_not_moved() {
    let fakes = Fakes::new();
    fakes.repo.put("factory.toml", FILE);
    fakes.worktrees.set_commits("tip-1", "x");
    let now = Arc::new(AtomicU64::new(1_000));
    let mut ports = fakes.ports(1_000);
    ports.clock = Arc::new(Now(now.clone()));
    let mut engine = Engine::new(ports).unwrap();
    try_it(&mut engine);
    now.store(1_000 + 25 * 60 * 60, Ordering::SeqCst);
    assert!(engine.readiness(DIR).unwrap().trusted, "old, but the base is where it was");

    fakes.worktrees.set_commits("tip-2", "x");
    assert!(!engine.readiness(DIR).unwrap().trusted, "old, and a merge moved the base");
}

#[test]
fn a_folder_without_git_is_tried_for_what_applies_and_not_reported_broken_for_the_rest() {
    let fakes = Fakes::new();
    fakes.folders.set_folder(DIR, false);
    fakes.worktrees.known_folder(DIR);
    let mut engine = Engine::new(fakes.ports(1_000)).unwrap();
    let items = try_it(&mut engine);

    assert_eq!(item(&items, "Project file").state, ReadyState::Ready);
    assert_eq!(item(&items, "Agent").state, ReadyState::Ready);
    assert_eq!(item(&items, "Command sandbox").state, ReadyState::Ready);
    assert!(engine.readiness(DIR).unwrap().ready);
    assert!(fakes.worktrees.open_checkouts().is_empty() && fakes.worktrees.checkouts().is_empty(), "no checkout without Git");
}

#[test]
fn the_result_is_kept_with_the_board_and_announced() {
    let (_, mut engine) = engine(FILE);
    let events = engine.dispatch(Command::TryProject { repo: DIR.into() }).unwrap();

    assert!(matches!(events.as_slice(), [Event::ProjectTried { ready: true, .. }]), "{events:?}");
    assert!(engine.state().readiness.is_some());
}

#[test]
fn the_proof_recipes_are_tried_once_each_and_a_proof_with_nothing_to_try_it_with_is_not_tried() {
    let file = format!(
        r#"{FILE}
[[proof.screenshot]]
name = "home"
url = "http://localhost:{{port}}/"
serve = "run app"
capture = "run capture"

[proof.behaviour]
test = "run tests {{files}}"
test_paths = ["tests/*.rs"]

[proof.performance]
build = "run build"
run = "run bench"
"#
    );
    let (fakes, mut engine) = engine(&file);
    fakes.worktrees.script_check("run bench", true, "median 12.5 ms");
    fakes.folders.add_file("/fake/checkouts/main-1", "tests/home.rs");
    let items = try_it(&mut engine);

    assert_eq!(item(&items, "Screenshot recipe home").state, ReadyState::Ready);
    assert_eq!(item(&items, "Behaviour proof").state, ReadyState::Ready);
    assert_eq!(item(&items, "Performance proof").state, ReadyState::Ready);
    assert!(fakes.worktrees.commands().iter().any(|c| c.contains("run tests") && c.contains("tests/home.rs")));

    let (fakes, mut second) = self::engine(&file);
    let engine = &mut second;
    fakes.worktrees.script_check("run bench", true, "no number here");
    let items = try_it(engine);
    assert_eq!(item(&items, "Behaviour proof").state, ReadyState::NotTried, "no test file in the repository");
    let perf = item(&items, "Performance proof");
    assert_eq!((perf.state, perf.ran.as_deref()), (ReadyState::NotReady, Some("run bench")));
}

#[test]
fn a_screenshot_recipe_that_cannot_capture_is_not_ready_with_what_it_printed() {
    let file = format!("{FILE}\n[[proof.screenshot]]\nname = \"home\"\nurl = \"http://localhost:{{port}}/\"\ncapture = \"run capture\"\n");
    let (fakes, mut engine) = engine(&file);
    fakes.worktrees.fail_capture("the script crashed");
    let items = try_it(&mut engine);

    let shot = item(&items, "Screenshot recipe home");
    assert_eq!(shot.state, ReadyState::NotReady);
    assert!(shot.output.as_deref().is_some_and(|o| o.contains("the script crashed")), "{shot:?}");
}
