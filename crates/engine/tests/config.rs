//! Project config and its first draft, through the engine interface with the fakes.

use factory_board_engine::fakes::Fakes;
use factory_board_engine::{Command, ConfigChange, ConfigValue, Effort, Engine};

const REPO: &str = "/work/app";

struct Draft {
    text: String,
    notes: Vec<String>,
}

/// The project file a standard setup drafts, with the board's notes on it.
fn drafted(engine: &mut Engine) -> Draft {
    engine.dispatch(Command::StandardSetup { repo: REPO.into(), template: "software".into() }).unwrap();
    let view = engine.setup_view(REPO).unwrap();
    let text = view.files.into_iter().find(|f| f.path == "project.toml").expect("a drafted project.toml").text;
    Draft { text, notes: view.notes }
}

fn engine_with(files: &[(&str, &str)]) -> (Fakes, Engine) {
    let fakes = Fakes::new();
    for (path, text) in files {
        fakes.repo.put(path, text);
    }
    let engine = Engine::new(fakes.ports(0)).unwrap();
    (fakes, engine)
}

const VALID: &str = r#"
[repo]
base_branch = "main"
[repo.merge_method]
main = "squash"

[agent]
agent = "claude"
model = "sonnet"
api_key_switch = false
allowed_env = ["PATH", "HOME"]

[worktree]
setup = ["pnpm install"]
teardown = []

[[checks]]
name = "build"
command = "pnpm build"

[[checks]]
name = "test"
command = "cargo test"

[gates]
migration_paths = ["db/migrations/**"]
auth_paths = ["src/auth/**"]

[limits]
concurrency = 2

[instructions]
files = ["CLAUDE.md"]
"#;

fn load_err(text: &str) -> String {
    let (_f, engine) = engine_with(&[("factory.toml", text)]);
    engine.project_config(REPO).unwrap_err().to_string()
}

#[test]
fn a_valid_file_loads_with_defaults_filled_in() {
    let (_f, engine) = engine_with(&[("factory.toml", VALID)]);
    let cfg = engine.project_config(REPO).unwrap();
    assert_eq!(cfg.repo.base_branch, "main");
    assert_eq!(cfg.checks.iter().map(|c| c.name.as_str()).collect::<Vec<_>>(), vec!["build", "test"]);
    assert_eq!(cfg.limits.retries, 2);
    assert_eq!(cfg.limits.concurrency, 2);
    assert_eq!(cfg.repo.merge_method_for("main"), "squash");
    assert_eq!(cfg.repo.merge_method_for("release"), "squash");
}

#[test]
fn a_missing_file_says_how_to_create_one() {
    let (_f, engine) = engine_with(&[]);
    let err = engine.project_config(REPO).unwrap_err().to_string();
    assert!(err.contains("project.toml") && err.contains("connect"), "{err}");
}

#[test]
fn a_misspelt_key_names_its_line_and_the_fix() {
    let text = "[repo]\nbase_branch = \"main\"\n[limits]\nretrys = 3\n";
    let err = load_err(text);
    assert!(err.contains("line 4"), "{err}");
    assert!(err.contains("retrys") && err.contains("Fix:"), "{err}");
}

#[test]
fn a_missing_base_branch_is_reported() {
    let err = load_err("[repo]\n");
    assert!(err.contains("base_branch") && err.contains("Fix:"), "{err}");
}

#[test]
fn a_secret_value_is_rejected_on_its_line() {
    let text = VALID.replace("pnpm install", "API_TOKEN=abc123 pnpm install");
    let err = load_err(&text);
    assert!(err.contains("line 14"), "{err}");
    assert!(err.to_lowercase().contains("secret"), "{err}");
    assert!(err.contains("variable name"), "{err}");
}

#[test]
fn a_known_key_format_is_rejected_as_a_secret() {
    let text = VALID.replace("sonnet", "sk-ant-api03-abcdefghijklmnopqrstuvwx");
    let err = load_err(&text);
    assert!(err.to_lowercase().contains("secret"), "{err}");
}

#[test]
fn the_api_key_switch_is_allowed_because_it_is_not_a_secret() {
    let text = VALID.replace("api_key_switch = false", "api_key_switch = true");
    let (_f, engine) = engine_with(&[("factory.toml", &text)]);
    assert!(engine.project_config(REPO).unwrap().agent.api_key_switch);
}

#[test]
fn a_production_database_pointer_is_rejected() {
    let text = VALID.replace(
        "pnpm install",
        "DATABASE_URL=postgres://app@db.prod.example.com:5432/app pnpm migrate",
    );
    let err = load_err(&text);
    assert!(err.contains("line 14"), "{err}");
    assert!(err.contains("database") && err.contains("private"), "{err}");
}

#[test]
fn a_local_database_is_fine() {
    let text = VALID.replace("pnpm install", "DATABASE_URL=postgres://localhost:5432/dev pnpm migrate");
    let (_f, engine) = engine_with(&[("factory.toml", &text)]);
    assert!(engine.project_config(REPO).is_ok());
}

#[test]
fn duplicate_check_names_are_rejected() {
    let text = VALID.replace("name = \"test\"", "name = \"build\"");
    let err = load_err(&text);
    assert!(err.contains("build") && err.contains("line 22") && err.contains("Fix:"), "{err}");
}

#[test]
fn zero_concurrency_and_escaping_instruction_paths_are_rejected() {
    assert!(load_err(&VALID.replace("concurrency = 2", "concurrency = 0")).contains("concurrency"));
    assert!(load_err(&VALID.replace("\"CLAUDE.md\"", "\"../CLAUDE.md\"")).contains("inside the repo"));
}

#[test]
fn proposing_drafts_from_scripts_ci_and_rules_files_without_writing_anything() {
    let fakes = Fakes::new();
    for (p, t) in [
        ("package.json", r#"{"scripts":{"build":"vite build","test":"vitest","lint":"eslint ."}}"#),
        ("pnpm-lock.yaml", ""),
        ("Cargo.toml", "[workspace]"),
        ("CLAUDE.md", "rules"),
        ("supabase/migrations/001.sql", "select 1;"),
        (
            ".github/workflows/ci.yml",
            "jobs:\n  t:\n    steps:\n      - run: pnpm install\n      - run: cargo clippy -- -D warnings\n      - run: pnpm run build\n      - run: echo hello\n      - run: TOKEN=abc123 cargo test\n",
        ),
    ] {
        fakes.repo.put(p, t);
    }
    let mut engine = Engine::new(fakes.ports(0)).unwrap();

    let draft = drafted(&mut engine);
    assert!(fakes.repo.get("project.toml").is_none(), "nothing is written before approval");
    assert!(draft.text.contains("pnpm install"));
    assert!(draft.text.contains("pnpm run lint") && draft.text.contains("pnpm run test"));
    assert!(draft.text.contains("cargo test"));
    assert!(draft.text.contains("cargo clippy -- -D warnings"), "CI command is carried over");
    assert_eq!(draft.text.matches("pnpm run build").count(), 1, "no duplicate of a CI command");
    assert!(!draft.text.contains("echo hello") && !draft.text.contains("abc123"));
    assert!(draft.text.contains("CLAUDE.md"));
    assert!(draft.text.contains("supabase/migrations/**"));
    assert!(draft.notes.iter().any(|n| n.contains("Work starts from main")));
    assert!(draft.notes.iter().any(|n| n.contains("TOKEN")), "skipped command explained");
}

#[test]
fn accepting_writes_the_draft_and_it_then_loads() {
    let (fakes, mut engine) = engine_with(&[("package.json", r#"{"scripts":{"build":"vite build"}}"#)]);
    drafted(&mut engine);
    engine.dispatch(Command::AcceptSetup { repo: REPO.into(), number: 1 }).unwrap();
    assert!(fakes.repo.get("project.toml").is_some());
    assert_eq!(engine.project_config(REPO).unwrap().checks[0].command, "npm run build");
}

#[test]
fn a_repo_that_already_has_a_file_keeps_it() {
    let (_f, mut engine) = engine_with(&[("factory.toml", VALID)]);
    engine.dispatch(Command::StandardSetup { repo: REPO.into(), template: "software".into() }).unwrap();
    let view = engine.setup_view(REPO).unwrap();
    assert!(view.files.iter().all(|f| f.path != "project.toml") && view.notes.is_empty());
}

#[test]
fn a_draft_from_a_bare_repo_starts_from_its_own_branch() {
    let (fakes, mut engine) = engine_with(&[]);
    fakes.worktrees.set_main_branch("master");
    let draft = drafted(&mut engine);
    assert!(draft.text.contains("base_branch = \"master\"") && draft.text.contains("\"master\" = \"squash\""), "{}", draft.text);
    engine.dispatch(Command::AcceptSetup { repo: REPO.into(), number: 1 }).unwrap();
    assert_eq!(engine.project_config(REPO).unwrap().repo.base_branch, "master");
}

#[test]
fn this_repos_own_project_file_loads() {
    let text = std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/../../factory.toml")).unwrap();
    let (_f, engine) = engine_with(&[("factory.toml", &text)]);
    let cfg = engine.project_config(REPO).unwrap();
    assert!(cfg.checks.iter().any(|c| c.command == "cargo test"));
    assert!(cfg.checks.iter().any(|c| c.command == "pnpm build"));
}

#[test]
fn a_behaviour_proof_recipe_is_read_and_one_without_test_paths_is_refused_with_the_fix() {
    let ok = format!("{VALID}\n[proof.behaviour]\ntest = \"cargo test --test x\"\ntest_paths = [\"tests/**\"]\nquery = \"psql {{db}} -c 'select 1'\"\ncriteria = [1]\n");
    let (_f, engine) = engine_with(&[("factory.toml", &ok)]);
    let c = engine.project_config(REPO).unwrap();
    assert_eq!(c.proof.behaviour.unwrap().criteria, vec![1]);

    let bad = format!("{VALID}\n[proof.behaviour]\ntest = \"cargo test\"\ntest_paths = []\n");
    let (_f, engine) = engine_with(&[("factory.toml", &bad)]);
    let err = engine.project_config(REPO).unwrap_err().to_string();
    assert!(err.contains("test_paths") && err.contains("Fix"), "{err}");
}

#[test]
fn files_belongs_in_the_test_command_only() {
    let ok = format!("{VALID}\n[proof.behaviour]\ntest = \"pnpm vitest run {{files}}\"\ntest_paths = [\"tests/**\"]\n");
    let (_f, engine) = engine_with(&[("factory.toml", &ok)]);
    assert!(engine.project_config(REPO).is_ok());

    let bad = format!("{VALID}\n[proof.behaviour]\ntest = \"pnpm test\"\ntest_paths = [\"tests/**\"]\nquery = \"psql {{db}} -c {{files}}\"\n");
    let (_f, engine) = engine_with(&[("factory.toml", &bad)]);
    let err = engine.project_config(REPO).unwrap_err().to_string();
    assert!(err.contains("{files}") && err.contains("test") && err.contains("Fix"), "{err}");
}

#[test]
fn the_old_autopilot_default_is_still_read_but_must_be_true_or_false() {
    let (_f, engine) = engine_with(&[("factory.toml", VALID)]);
    assert_eq!(engine.project_config(REPO).unwrap().limits.autopilot, None);

    let on = VALID.replace("concurrency = 2", "concurrency = 2\nautopilot = true");
    let (_f, engine) = engine_with(&[("factory.toml", &on)]);
    assert_eq!(engine.project_config(REPO).unwrap().limits.autopilot, Some(true));

    let err = load_err(&VALID.replace("concurrency = 2", "concurrency = 2\nautopilot = \"yes\""));
    assert!(err.contains("autopilot"), "{err}");
}

#[test]
fn the_founder_can_edit_the_project_file_and_a_bad_or_stale_edit_is_not_written() {
    let fakes = factory_board_engine::fakes::Fakes::new();
    let mut engine = factory_board_engine::Engine::new(fakes.ports(1)).unwrap();
    let save = |text: &str, previous: Option<&str>| factory_board_engine::Command::SaveConfig {
        repo: "/repo".into(),
        text: text.into(),
        previous: previous.map(Into::into),
    };
    let first = "[repo]\nbase_branch = \"main\"\n";
    assert!(!engine.config_file("/repo").unwrap().on_disk);
    engine.dispatch(save(first, None)).unwrap();
    assert_eq!(engine.config_file("/repo").unwrap().text, first);

    assert!(!engine.config_problems("[repo]\n").is_empty());
    assert!(engine.dispatch(save("[repo]\n", Some(first))).is_err());
    // Someone else changed the file since the editor read it.
    assert!(engine.dispatch(save(first, Some("old"))).is_err());
    assert_eq!(engine.config_file("/repo").unwrap().text, first);
}

#[test]
fn a_bun_repo_is_drafted_with_bun_and_no_check_runs_twice() {
    let (_, mut engine) = engine_with(&[
        ("bun.lock", ""),
        ("package.json", r#"{"scripts":{"lint":"turbo run lint","build":"turbo run build"}}"#),
        (
            ".github/workflows/ci.yml",
            "steps:\n  - run: bunx turbo run lint --continue --filter='!@a/b'\n  - run: bun run build\n  - run: bun run --cwd apps/web build\n",
        ),
    ]);

    let draft = drafted(&mut engine);
    assert!(draft.text.contains("setup = [\"bun install\"]"), "{}", draft.text);
    let commands: Vec<&str> = draft.text.lines().filter_map(|l| l.strip_prefix("command = ")).collect();
    assert_eq!(commands, ["\"bun run lint\"", "\"bun run build\"", "\"bun run --cwd apps/web build\""]);
}

#[test]
fn a_ci_step_is_drafted_with_its_folder_and_plain_values_and_one_needing_a_service_is_left_out() {
    let (_, mut engine) = engine_with(&[(
        ".github/workflows/ci.yml",
        "jobs:\n  site:\n    steps:\n      - run: bun run --cwd apps/site build\n        env:\n          PUBLIC_ORIGIN: https://app.example.com\n          API_KEY: abc\n      - name: Lint the api\n        working-directory: packages/api\n        run: bun run lint\n  db:\n    services:\n      postgres:\n        image: postgres\n    steps:\n      - run: bun run migrate:test\n",
    )]);

    let draft = drafted(&mut engine);
    let commands: Vec<&str> = draft.text.lines().filter_map(|l| l.strip_prefix("command = ")).collect();
    assert_eq!(
        commands,
        ["\"PUBLIC_ORIGIN=https://app.example.com bun run --cwd apps/site build\"", "\"cd packages/api && bun run lint\""]
    );
    assert!(draft.notes.iter().any(|n| n.contains("migrate:test") && n.contains("service")), "{:?}", draft.notes);
}

fn change(section: &str, key: &str, value: Option<ConfigValue>) -> ConfigChange {
    ConfigChange { section: section.into(), key: key.into(), value }
}

const COMMENTED: &str = r#"# Project file.
[repo]
base_branch = "main" # what pull requests merge into

# Runs first.
[[checks]]
name = "build"
command = "pnpm build"

# Runs second.
[[checks]]
name = "test"
command = "cargo test"

[limits]
retries = 2
"#;

#[test]
fn a_form_change_rewrites_one_setting_and_keeps_the_comments() {
    let (_f, engine) = engine_with(&[]);
    let out = engine.edit_config_text(COMMENTED, &change("repo", "base_branch", Some(ConfigValue::Text("trunk".into())))).unwrap();
    assert_eq!(out, COMMENTED.replace("\"main\"", "\"trunk\""));
    let out = engine.edit_config_text(&out, &change("limits", "retries", None)).unwrap();
    assert!(!out.contains("retries"), "{out}");
    let out = engine.edit_config_text(&out, &change("autopilot", "open_pull_request", Some(ConfigValue::Bool(true)))).unwrap();
    assert!(out.ends_with("\n[autopilot]\nopen_pull_request = true\n"), "{out}");
    let seen = engine.config_outline_of(&out);
    assert!(seen.problems.is_empty(), "{:?}", seen.problems);
    assert!(seen.set.contains(&"autopilot.open_pull_request".to_string()));
    assert!(!seen.set.contains(&"limits.retries".to_string()));
}

#[test]
fn reordered_checks_take_their_comments_with_them() {
    let (_f, engine) = engine_with(&[]);
    let mut checks = engine.config_outline_of(COMMENTED).values.unwrap().checks;
    checks.reverse();
    let out = engine.edit_config_text(COMMENTED, &change("checks", "", Some(ConfigValue::Checks(checks)))).unwrap();
    let at = |s: &str| out.find(s).unwrap_or_else(|| panic!("{s} missing from\n{out}"));
    assert!(at("# Runs second.") < at("name = \"test\""));
    assert!(at("name = \"test\"") < at("# Runs first."));
    assert!(at("# Runs first.") < at("name = \"build\""));
    assert!(at("name = \"build\"") < at("[limits]"));
}

#[test]
fn the_outline_places_each_problem_in_its_section() {
    let (_f, engine) = engine_with(&[]);
    let seen = engine.config_outline_of("[repo]\nbase_branch = \"\"\n\n[limits]\nconcurrency = 0\n");
    let sections: Vec<_> = seen.problems.iter().map(|p| p.section.as_deref()).collect();
    assert_eq!(sections, vec![Some("repo"), Some("limits")]);
    assert!(seen.values.is_some());
    let broken = engine.config_outline_of("[repo\n");
    assert!(broken.values.is_none() && !broken.problems.is_empty());
    assert!(engine.edit_config_text("[repo\n", &change("limits", "retries", Some(ConfigValue::Int(1)))).is_err());
}

#[test]
fn a_known_dev_script_is_drafted_as_a_screenshot_recipe_on_the_cards_own_port() {
    let recipe = |script: &str, lock: &str| {
        let pkg = format!(r#"{{"scripts":{{"dev":"{script}"}}}}"#);
        let (_f, mut engine) = engine_with(&[("package.json", &pkg), (lock, "")]);
        let draft = drafted(&mut engine);
        engine.dispatch(Command::AcceptSetup { repo: REPO.into(), number: 1 }).unwrap();
        (engine.project_config(REPO).unwrap().proof.screenshot.first().and_then(|r| r.serve.clone()), draft)
    };
    assert_eq!(recipe("vite", "pnpm-lock.yaml").0.as_deref(), Some("pnpm run dev --port {port} --strictPort"));
    assert_eq!(recipe("next dev --turbo", "package-lock.json").0.as_deref(), Some("npm run dev -- --port {port}"));
    for unknown in ["turbo run dev", "vite --port 1420", "vite & node api.js"] {
        let (serve, draft) = recipe(unknown, "bun.lock");
        assert_eq!(serve, None, "{unknown}");
        assert!(draft.text.contains("# [[proof.screenshot]]"), "an example is left to fill in");
    }
}

#[test]
fn a_service_needs_its_three_parts_and_a_name_of_its_own() {
    let with = |services: &str| format!("{VALID}\n{services}");
    let one = "[[services]]\nname = \"pg\"\nready = \"pg_isready\"\nstart = \"docker start pg\"\n";
    let (_f, engine) = engine_with(&[("factory.toml", &with(one))]);
    let service = engine.project_config(REPO).unwrap().services.remove(0);
    assert_eq!((service.name.as_str(), service.ready_timeout_secs), ("pg", 120));
    assert!(load_err(&with(&format!("{one}{one}"))).contains("two services are named"));
    assert!(load_err(&with(&one.replace("docker start pg", ""))).contains("a `start` command"));
}

#[test]
fn the_effort_is_one_of_the_levels_or_left_to_the_agent() {
    let with = |effort: &str| VALID.replace("model = \"sonnet\"", &format!("model = \"sonnet\"\neffort = \"{effort}\""));
    let load = |text: &str| engine_with(&[("factory.toml", text)]).1.project_config(REPO).unwrap().agent.effort;
    assert_eq!(load(VALID), None);
    assert_eq!(load(&with("xhigh")), Some(Effort::Xhigh));
    let err = load_err(&with("huge"));
    assert!(err.contains("line 10") && err.contains("huge") && err.contains("medium") && err.contains("Fix:"), "{err}");
}

#[test]
fn the_form_writes_the_effort_and_takes_it_out_again() {
    let (_f, engine) = engine_with(&[]);
    let set = |text: &str, value| engine.edit_config_text(text, &ConfigChange { section: "agent".into(), key: "effort".into(), value }).unwrap();
    let high = set(VALID, Some(ConfigValue::Text("high".into())));
    assert!(high.contains("effort = \"high\""), "{high}");
    assert_eq!(set(&high, None), VALID);
}
