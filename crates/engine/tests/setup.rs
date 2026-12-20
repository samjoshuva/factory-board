//! Setting a Project up by saying how you work: the draft, what a person reads, and accepting it.

use factory_board_engine::fakes::{Fakes, ScriptedRun};
use factory_board_engine::ports::RunOutcome;
use factory_board_engine::{parse_setup, Command, Engine, Event, SetupState, SetupView, SETUP_RUN};

const WORDS: &str = "I write a spec, you build it, I look at it on my phone, then it ships.";

const CONFIG: &str = "[repo]\nbase_branch = \"trunk\"\n\n[[checks]]\nname = \"test\"\ncommand = \"pnpm run test\"\n";

fn flow(build: &str) -> String {
    format!(
        "version = 1\ndefault = \"app\"\n\n[blueprints.app]\n\n[[blueprints.app.phases]]\nname = \"Build\"\nstep = \"agent\"\n{build}\n\n\
[[blueprints.app.phases]]\nname = \"Check\"\nstep = \"checks\"\nproject_checks = true\ncommands = [\"./smoke.sh\"]\non_fail = {{ back_to = \"Build\" }}\n\n\
[[blueprints.app.phases]]\nname = \"Look\"\nstep = \"approval\"\n\n[[blueprints.app.phases]]\nname = \"Ship\"\nstep = \"deliver\"\npull_request = true\n"
    )
}

fn answer(files: &[(&str, &str)]) -> String {
    let mut out = String::from("Here is the setup.\n\n=== factory setup ===\n=== file: summary.md ===\nYou look at each change before it ships.\n");
    for (path, text) in files {
        out.push_str(&format!("=== file: {path} ===\n{text}\n"));
    }
    out + "=== end of setup ===\n"
}

const SKILL: &str = "---\nname: build-app\ndescription: Build one screen. Use in Build.\n---\n\n# Build\n\n```bash\npnpm dev\n```\n";

fn good() -> String {
    answer(&[
        ("blueprint.toml", &flow("skills = [\"build-app\"]\ngoal = \"Build it\"")),
        ("project.toml", CONFIG),
        (".claude/skills/build-app/SKILL.md", SKILL),
        (".claude/orchestrator/app.md", "Send it back when the phone layout breaks."),
    ])
}

fn script(fakes: &Fakes, texts: &[&str]) {
    let runs = texts.iter().map(|t| ScriptedRun::setting_up("s1", t, 0.4));
    fakes.agent.scripted.lock().unwrap().extend(runs);
}

fn draft(engine: &mut Engine, words: &str) -> Vec<Event> {
    engine.dispatch(Command::DraftSetup { repo: "/repo".into(), words: words.into() }).unwrap()
}

fn view(engine: &Engine) -> SetupView {
    engine.setup_view("/repo").expect("a draft")
}

fn accept(engine: &mut Engine) -> Result<Vec<Event>, String> {
    let number = view(engine).number;
    engine.dispatch(Command::AcceptSetup { repo: "/repo".into(), number }).map_err(|e| e.to_string())
}

fn drafted(texts: &[&str]) -> (Fakes, Engine) {
    let fakes = Fakes::new();
    script(&fakes, texts);
    let mut engine = Engine::new(fakes.ports(100)).unwrap();
    draft(&mut engine, WORDS);
    (fakes, engine)
}

#[test]
fn saying_how_you_work_drafts_the_files_and_writes_none_of_them() {
    let (fakes, engine) = drafted(&[&good()]);
    let v = view(&engine);
    assert_eq!((v.state, v.words.clone(), v.asked.clone()), (SetupState::Ready, vec![WORDS.to_string()], None));
    assert_eq!(v.problems, Vec::<String>::new());
    assert_eq!(v.summary, "You look at each change before it ships.");
    assert_eq!(v.cost_usd, 0.4);
    let paths: Vec<_> = v.files.iter().map(|f| (f.path.as_str(), f.before.is_some())).collect();
    assert_eq!(
        paths,
        [(".claude/orchestrator/app.md", false), (".claude/skills/build-app/SKILL.md", false), ("blueprint.toml", false), ("project.toml", false)]
    );
    assert_eq!(v.files[1].text, SKILL, "a skill with a code block arrives as written");
    assert!(fakes.repo.list_all().is_empty());
}

#[test]
fn what_a_person_reads_comes_from_the_drafted_files() {
    let (_, engine) = drafted(&[&good()]);
    let way = view(&engine).way.unwrap();
    let phases: Vec<_> = way.outline.blueprints[0].phases.iter().map(|p| p.name.as_str()).collect();
    assert_eq!(phases, ["Build", "Check", "Look", "Ship"]);
    assert_eq!(way.outline.blueprints[0].phases[0].problems, Vec::<String>::new(), "its skill is in the draft");
    assert!(way.outline.blueprints[0].phases[3].pull_request);
    assert_eq!(way.checks[0].command, "pnpm run test");
    assert_eq!(way.base_branch.as_deref(), Some("trunk"));
    assert_eq!((way.commands[0].phase.as_str(), way.commands[0].commands[0].command.as_str()), ("Check", "./smoke.sh"));
    assert!(!way.commands[0].commands[0].approved);
}

#[test]
fn settings_that_reach_further_are_said_in_words() {
    let wide = "[repo]\nbase_branch = \"main\"\n\n[agent]\napi_key_switch = true\nallowed_env = [\"PATH\", \"HOME\", \"STRIPE_MODE\"]\n\n\
[gates]\noutward_allow = [\"api.example.com\"]\n\n[sandbox]\nunsandboxed = [\"make all\"]\n\n[autopilot]\nopen_pull_request = true\n\n[limits]\nretries = 0\ncost_usd_per_card = 3.0\n";
    let (_, engine) = drafted(&[&answer(&[("project.toml", wide)])]);
    let way = view(&engine).way.unwrap();
    let reach = way.reach.join("\n");
    for part in ["api.example.com", "make all", "STRIPE_MODE", "API key"] {
        assert!(reach.contains(part), "{part} is missing from:\n{reach}");
    }
    assert!(!reach.contains("PATH"), "{reach}");
    let alone = way.alone.join("\n");
    assert!(alone.contains("Opens the draft pull request") && alone.contains("as soon as a check fails") && alone.contains("$3.00"), "{alone}");
}

#[test]
fn accepting_writes_the_files_and_approves_the_commands_shown() {
    let (fakes, mut engine) = drafted(&[&good()]);
    let events = accept(&mut engine).unwrap();
    assert!(matches!(&events[0], Event::SetupAccepted { files, .. } if files.len() == 4), "{events:?}");
    assert_eq!(fakes.repo.get(".claude/skills/build-app/SKILL.md").as_deref(), Some(SKILL));
    assert_eq!(fakes.repo.get("project.toml").as_deref(), Some(CONFIG));
    assert!(engine.setup_view("/repo").is_none());
    let way = engine.way_of_working("/repo");
    assert!(way.set_up && way.commands[0].commands[0].approved);
    assert_eq!(engine.state().described["/repo"], [WORDS]);
    assert!(engine.state().blueprints.contains_key("app"), "cards are placed by the new Blueprint at once");
}

#[test]
fn the_agent_only_reads_a_throwaway_checkout_of_the_repos_own_branch() {
    let fakes = Fakes::new();
    fakes.worktrees.set_main_branch("trunk");
    script(&fakes, &[&good()]);
    let mut engine = Engine::new(fakes.ports(100)).unwrap();
    draft(&mut engine, WORDS);
    let requests = fakes.agent.requests.lock().unwrap();
    let r = &requests[0];
    assert_eq!(r.card, SETUP_RUN);
    assert!(r.gate.read_only && r.gate.read_within.as_deref() == Some(r.cwd.as_str()) && r.tools.is_empty());
    assert!(r.cwd.contains("trunk"), "{}", r.cwd);
    assert!(r.prompt.contains(WORDS) && r.prompt.contains("base_branch = \"trunk\""));
    assert!(fakes.worktrees.open_checkouts().is_empty());
}

#[test]
fn a_folder_without_git_is_read_in_place_and_needs_no_project_file() {
    let fakes = Fakes::new();
    fakes.folders.set_folder("/repo", false);
    let seo = "version = 1\ndefault = \"post\"\n\n[blueprints.post]\n\n[[blueprints.post.phases]]\nname = \"Write\"\nstep = \"agent\"\n\n[[blueprints.post.phases]]\nname = \"Read\"\nstep = \"approval\"\n\n[[blueprints.post.phases]]\nname = \"Save\"\nstep = \"deliver\"\nsave_to_folder = true\n";
    script(&fakes, &[&answer(&[("blueprint.toml", seo)])]);
    let mut engine = Engine::new(fakes.ports(100)).unwrap();
    draft(&mut engine, "I write blog posts");
    assert_eq!(view(&engine).problems, Vec::<String>::new());
    assert_eq!(fakes.agent.requests.lock().unwrap()[0].cwd, "/repo");
    accept(&mut engine).unwrap();
    assert_eq!(fakes.repo.list_all(), ["blueprint.toml"]);
}

#[test]
fn a_pull_request_in_a_folder_without_git_is_a_problem() {
    let fakes = Fakes::new();
    fakes.folders.set_folder("/repo", false);
    let text = answer(&[("blueprint.toml", &flow(""))]);
    script(&fakes, &[&text, &text]);
    let mut engine = Engine::new(fakes.ports(100)).unwrap();
    draft(&mut engine, WORDS);
    let problems = view(&engine).problems.join("\n");
    assert!(problems.contains("no Git") && problems.contains("save_to_folder"), "{problems}");
    assert!(accept(&mut engine).unwrap_err().contains("Nothing was written"));
    assert!(fakes.repo.list_all().is_empty());
}

#[test]
fn a_draft_the_board_cannot_use_goes_back_to_the_agent_once() {
    let bad = answer(&[("blueprint.toml", &flow("skills = [\"missing\"]"))]);
    let (fakes, engine) = drafted(&[&bad, &good()]);
    assert_eq!(view(&engine).problems, Vec::<String>::new());
    let requests = fakes.agent.requests.lock().unwrap();
    assert_eq!(requests.len(), 2);
    assert_eq!(requests[1].resume_session.as_deref(), Some("s1"));
    assert!(requests[1].prompt.contains("\"missing\""), "{}", requests[1].prompt);
    assert!(requests[1].gate.read_only);
}

#[test]
fn a_draft_still_wrong_is_shown_with_its_problems_and_cannot_be_accepted() {
    let no_approval = "version = 1\ndefault = \"app\"\n\n[blueprints.app]\n\n[[blueprints.app.phases]]\nname = \"Build\"\nstep = \"agent\"\n\n[[blueprints.app.phases]]\nname = \"Ship\"\nstep = \"deliver\"\npull_request = true\n";
    let bad = answer(&[("blueprint.toml", no_approval)]);
    let (fakes, mut engine) = drafted(&[&bad, &bad]);
    let v = view(&engine);
    assert_eq!(v.state, SetupState::Ready);
    assert!(v.problems.join(" ").contains("skip a person"), "{:?}", v.problems);
    assert!(accept(&mut engine).is_err());
    assert!(fakes.repo.list_all().is_empty());
}

#[test]
fn files_outside_a_setup_are_refused_and_a_credential_is_never_repeated() {
    let token = format!("ghp_{}", "a1".repeat(18));
    let leak = format!("Use {token} to sign in.");
    let bad = answer(&[("src/main.rs", "fn main() {}"), (".claude/settings.json", "{}"), (".claude/orchestrator/software.md", &leak)]);
    let (fakes, mut engine) = drafted(&[&bad, &bad]);
    let problems = view(&engine).problems.join("\n");
    assert!(problems.contains("src/main.rs") && problems.contains(".claude/settings.json") && problems.contains("credential"), "{problems}");
    assert!(!problems.contains(&token));
    assert!(!fakes.agent.requests.lock().unwrap()[1].prompt.contains(&token));
    assert!(accept(&mut engine).is_err());
}

#[test]
fn saying_what_to_change_drafts_again_from_the_draft() {
    let two = flow("skills = [\"build-app\"]\ngoal = \"Build it and test it\"");
    let (fakes, mut engine) = drafted(&[&good(), &answer(&[("blueprint.toml", &two)])]);
    let first = view(&engine).number;
    draft(&mut engine, "Also test it");
    let v = view(&engine);
    assert_eq!(v.words, [WORDS, "Also test it"]);
    assert!(v.number > first);
    assert_eq!(v.files.len(), 4, "files it left out stay as they were");
    assert!(v.files[2].text.contains("test it"));
    let prompt = fakes.agent.requests.lock().unwrap()[1].prompt.clone();
    assert!(prompt.contains(&format!("> {WORDS}")) && prompt.contains("./smoke.sh") && prompt.contains("# Build"), "{prompt}");
    assert!(prompt.contains("has not accepted it"), "{prompt}");
    let old = engine.dispatch(Command::AcceptSetup { repo: "/repo".into(), number: first }).unwrap_err().to_string();
    assert!(old.contains("changed since you opened it"), "{old}");
    assert!(fakes.repo.list_all().is_empty());
}

#[test]
fn a_project_already_set_up_is_changed_in_words_from_its_files() {
    let fakes = Fakes::new();
    fakes.repo.put("blueprint.toml", &flow("goal = \"Build it\""));
    fakes.repo.put("factory.toml", CONFIG);
    script(&fakes, &[&answer(&[("blueprint.toml", &flow("goal = \"Build it well\"")), ("factory.toml", CONFIG)])]);
    let mut engine = Engine::new(fakes.ports(100)).unwrap();
    draft(&mut engine, "Build it well");
    let v = view(&engine);
    assert_eq!(v.files.len(), 1, "a file that did not change is not part of the draft");
    assert!(v.files[0].before.as_deref().unwrap().contains("\"Build it\""));
    accept(&mut engine).unwrap();
    assert!(fakes.repo.get("blueprint.toml").unwrap().contains("Build it well"));
}

#[test]
fn a_file_changed_on_disk_since_the_draft_is_not_overwritten() {
    let (fakes, mut engine) = drafted(&[&good()]);
    fakes.repo.put("project.toml", "# mine\n");
    let refused = accept(&mut engine).unwrap_err();
    assert!(refused.contains("project.toml changed on disk"), "{refused}");
    assert_eq!(fakes.repo.list_all(), ["project.toml"]);
    assert_eq!(fakes.repo.get("project.toml").as_deref(), Some("# mine\n"));
}

#[test]
fn a_failed_run_keeps_the_words_and_the_draft_there_was() {
    let (fakes, mut engine) = drafted(&[&good()]);
    fakes.agent.scripted.lock().unwrap().push(ScriptedRun {
        messages: vec![],
        outcome: RunOutcome::Failed { reason: "not signed in".into() },
        attempts: vec![],
    });
    draft(&mut engine, "Also test it");
    let v = view(&engine);
    assert_eq!((v.state, v.asked.as_deref()), (SetupState::Failed, Some("Also test it")));
    assert!(v.failure.unwrap().contains("not signed in"));
    assert_eq!((v.files.len(), v.words.len()), (4, 1));
    accept(&mut engine).unwrap();
}

#[test]
fn a_first_run_that_fails_leaves_no_files_to_accept() {
    let fakes = Fakes::new();
    fakes.worktrees.fail_checkouts();
    let mut engine = Engine::new(fakes.ports(100)).unwrap();
    draft(&mut engine, WORDS);
    let v = view(&engine);
    assert!(v.failure.unwrap().contains("at least one commit"));
    assert!(v.files.is_empty() && v.way.is_none());
    assert!(accept(&mut engine).is_err());
}

#[test]
fn a_guard_that_does_not_work_stops_the_run() {
    let fakes = Fakes::new();
    fakes.agent.break_canary();
    let mut engine = Engine::new(fakes.ports(100)).unwrap();
    draft(&mut engine, WORDS);
    assert_eq!(view(&engine).state, SetupState::Failed);
    assert!(fakes.agent.requests.lock().unwrap().is_empty());
}

#[test]
fn the_standard_setup_needs_no_agent() {
    let fakes = Fakes::new();
    let mut engine = Engine::new(fakes.ports(100)).unwrap();
    engine.dispatch(Command::StandardSetup { repo: "/repo".into(), template: "software".into() }).unwrap();
    let v = view(&engine);
    assert_eq!((v.state, v.problems.clone()), (SetupState::Ready, vec![]));
    assert!(v.files.iter().any(|f| f.path == ".claude/skills/plan-ticket/SKILL.md"), "its skills come with it");
    assert!(fakes.agent.requests.lock().unwrap().is_empty() && fakes.repo.list_all().is_empty());
    accept(&mut engine).unwrap();
    assert!(fakes.repo.get("blueprint.toml").is_some() && fakes.repo.get("project.toml").is_some());
    assert!(engine.project_blueprints("/repo").is_ok() && engine.project_config("/repo").is_ok());
}

#[test]
fn a_draft_thrown_away_while_the_agent_works_is_dropped() {
    let fakes = Fakes::new();
    script(&fakes, &[&good()]);
    let mut engine = Engine::new(fakes.ports(100)).unwrap();
    let prepared = engine.start_setup("/repo", WORDS).unwrap();
    assert!(engine.start_setup("/repo", WORDS).is_err(), "one at a time");
    let report = prepared.execute(&mut |_| {}, &mut |_| vec![]);
    engine.dispatch(Command::DiscardSetup).unwrap();
    assert!(engine.finish_job_alone(&prepared, report).unwrap().is_empty());
    assert!(engine.setup_view("/repo").is_none());
}

#[test]
fn a_draft_the_app_closed_on_is_failed_and_keeps_the_words() {
    let fakes = Fakes::new();
    let mut engine = Engine::new(fakes.ports(100)).unwrap();
    let _lost = engine.start_setup("/repo", WORDS).unwrap();
    let engine = Engine::new(fakes.ports(200)).unwrap();
    let v = view(&engine);
    assert_eq!((v.state, v.asked.as_deref()), (SetupState::Failed, Some(WORDS)));
}

#[test]
fn nothing_written_or_a_credential_in_the_words_starts_no_run() {
    let fakes = Fakes::new();
    let mut engine = Engine::new(fakes.ports(100)).unwrap();
    for words in ["  ".to_string(), format!("My token is ghp_{}", "a1".repeat(18))] {
        assert!(engine.dispatch(Command::DraftSetup { repo: "/repo".into(), words }).is_err());
    }
    assert!(fakes.agent.requests.lock().unwrap().is_empty());
}

#[test]
fn an_answer_that_was_cut_off_is_no_answer() {
    let whole = good();
    assert!(parse_setup(&whole).is_some());
    assert!(parse_setup(whole.trim_end().trim_end_matches("=== end of setup ===")).is_none());
    let fenced = answer(&[("blueprint.toml", "```toml\nversion = 1\n```")]);
    assert_eq!(parse_setup(&fenced).unwrap().files["blueprint.toml"], "version = 1\n");
}

#[test]
fn a_branch_the_repo_does_not_have_is_a_problem_the_agent_gets_to_fix() {
    let fakes = Fakes::new();
    fakes.worktrees.set_main_branch("master");
    let right = answer(&[("project.toml", &CONFIG.replace("trunk", "master"))]);
    script(&fakes, &[&good(), &right]);
    let mut engine = Engine::new(fakes.ports(100)).unwrap();
    draft(&mut engine, WORDS);
    let asked: Vec<String> = fakes.agent.requests.lock().unwrap().iter().map(|r| r.prompt.clone()).collect();
    assert!(asked[0].contains("checkout of `master`"));
    assert!(asked[1].contains("no branch \"trunk\"") && asked[1].contains("set base_branch to \"master\""), "{}", asked[1]);
    assert_eq!(view(&engine).problems, Vec::<String>::new());
    assert_eq!(view(&engine).way.unwrap().base_branch.as_deref(), Some("master"));
}
