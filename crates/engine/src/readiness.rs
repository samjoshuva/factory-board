//! Readiness: whether a Project can build and prove a Card today, found by trying it on the base
//! branch with no Card and no agent (docs/specs/project-readiness.md).
//!
//! `prepare_readiness` reads what is needed while the engine is held, `PreparedReadiness::execute`
//! runs the commands without it, and `finish_readiness` keeps the result with the board's state.
//! `Command::TryProject` does all three. Nothing here starts an agent, so it costs nothing and
//! works during a usage limit pause.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

use serde::{Deserialize, Serialize};

use crate::config::{ProjectConfig, ScreenshotRecipe};
use crate::ports::{AgentRunner, Clock, Browser, BrowserShot, CardFolders, CommandEnv, LoginRequest, ScreenshotRequest, Worktrees};
use crate::blueprint::StepType;
use crate::{Engine, EngineError, Event};

/// A result stays trusted this long after a merge moved the base branch.
const TRUST_SECS: u64 = 24 * 60 * 60;

/// The port a readiness try uses for `{port}`: outside the range Cards get (42000 to 48999).
const TRY_PORT: u64 = 49_100;
/// The database a readiness try uses for `{db}`: no Card can have this name.
const TRY_DATABASE: &str = "factory_readiness";
/// The most output kept for one item.
const KEEP_OUTPUT: usize = 4_000;
/// Seconds a served app has to answer when the recipe names none.
const DEFAULT_READY_SECS: u64 = 60;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ReadyState {
    /// Tried and it worked.
    Ready,
    /// Tried and it failed, with the output and the fix.
    NotReady,
    /// The project file has no such section.
    NotSetUp,
    /// Nothing to try it with, or something before it failed.
    NotTried,
}

/// One thing the Project needs, tried or not.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReadinessItem {
    pub name: String,
    pub state: ReadyState,
    /// What was run (`not_ready` carries it).
    pub ran: Option<String>,
    /// What it printed.
    pub output: Option<String>,
    /// What to do about it.
    pub fix: Option<String>,
    /// The item a `not_tried` one waits for.
    pub waits_for: Option<String>,
    /// Why it was not tried, or what it found, in a sentence.
    pub note: Option<String>,
}

/// The result of one try, kept with the board's state.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Readiness {
    pub repo: String,
    pub items: Vec<ReadinessItem>,
    /// The base branch's tip when it was tried.
    pub base_commit: Option<String>,
    /// Unix seconds, from the injected clock.
    pub made_at: u64,
    /// What the result depends on: the project file and the checks phases of the Blueprints.
    pub fingerprint: String,
}

impl Readiness {
    /// A Project is ready when no item is `not_ready`.
    pub fn ready(&self) -> bool {
        !self.items.iter().any(|i| i.state == ReadyState::NotReady)
    }
}

/// What [`Engine::readiness`] gives: the items, and whether the result can still be trusted.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReadinessView {
    pub items: Vec<ReadinessItem>,
    pub base_commit: Option<String>,
    pub made_at: u64,
    pub ready: bool,
    /// False once the project file or a checks phase changed, or when the base branch moved and
    /// the result is more than 24 hours old.
    pub trusted: bool,
}

/// What a try found, for [`Engine::finish_readiness`].
pub struct ReadinessReport {
    log: String,
    repo: String,
    items: Vec<ReadinessItem>,
    base_commit: Option<String>,
    made_at: u64,
    fingerprint: String,
}

/// Everything a try needs, read while the engine was held. Execute it with no engine.
pub struct PreparedReadiness {
    repo: String,
    config: Result<ProjectConfig, String>,
    git: bool,
    agent: Arc<dyn AgentRunner>,
    worktrees: Arc<dyn Worktrees>,
    folders: Arc<dyn CardFolders>,
    browser: Arc<dyn Browser>,
    /// The commands of checks phases: (blueprint, phase, command, approved).
    phase_commands: Vec<(String, String, String, bool)>,
    /// Each secret a deliver phase names and whether it is stored. Never a value.
    secrets: Vec<(String, bool)>,
    made_at: u64,
    fingerprint: String,
    /// Set to stop the try between items.
    pub stop: Arc<AtomicBool>,
    progress: Arc<TryProgress>,
    clock: Arc<dyn Clock>,
}

fn fnv(text: &str) -> String {
    let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
    for byte in text.bytes() {
        hash ^= u64::from(byte);
        hash = hash.wrapping_mul(0x0000_0100_0000_01b3);
    }
    format!("{hash:016x}")
}

fn expand(command: &str) -> String {
    command.replace("{db}", TRY_DATABASE).replace("{card}", "readiness").replace("{port}", &TRY_PORT.to_string())
}

/// What a try in progress is at, shared between the job and whoever asks. Read with no engine held.
#[derive(Debug, Default)]
pub struct TryProgress {
    now: Mutex<Option<(String, u64)>>,
}

impl TryProgress {
    fn at(&self, item: &str, since: u64) {
        *self.now.lock().unwrap() = Some((item.to_string(), since));
    }
    fn get(&self) -> Option<(String, u64)> {
        self.now.lock().unwrap().clone()
    }
}

/// A try that is running: when it began, and the item it is at with when that began.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TryingView {
    pub started_at: u64,
    pub item: Option<String>,
    pub item_since: Option<u64>,
}

/// The environment a Card's commands get, with a database and a port no Card can have.
fn try_env(config: &ProjectConfig) -> CommandEnv {
    let mut env = crate::runs::command_env(config, 0, TRY_DATABASE);
    for (name, value) in env.vars.iter_mut() {
        match name.as_str() {
            "FACTORY_CARD" => *value = "readiness".into(),
            "FACTORY_PORT" => *value = TRY_PORT.to_string(),
            _ => {}
        }
    }
    if let Some(sandbox) = env.sandbox.as_mut() {
        sandbox.unsandboxed = config.sandbox.unsandboxed.iter().map(|c| expand(c)).collect();
    }
    env
}

fn kept(output: &str) -> String {
    let text = output.trim_end();
    if text.len() <= KEEP_OUTPUT {
        return text.to_string();
    }
    let mut start = text.len() - KEEP_OUTPUT;
    while !text.is_char_boundary(start) {
        start += 1;
    }
    format!("...{}", &text[start..])
}

/// The card number a try's full log is kept under in the Proof folder, apart from every Card's.
pub const READINESS_RUN: crate::CardId = 999_999_999_998;

struct Builder {
    /// Everything every item printed, in full, for the log kept beside the Proof files.
    log: String,
    items: Vec<ReadinessItem>,
    stop: bool,
    progress: Option<(Arc<TryProgress>, Arc<dyn Clock>)>,
}

impl Builder {
    fn push(&mut self, name: &str, state: ReadyState) -> &mut ReadinessItem {
        self.items.push(ReadinessItem { name: name.into(), state, ran: None, output: None, fix: None, waits_for: None, note: None });
        self.items.last_mut().expect("just pushed")
    }
    fn ready(&mut self, name: &str, note: Option<&str>) {
        self.push(name, ReadyState::Ready).note = note.map(Into::into);
    }
    fn logged(&mut self, name: &str, ran: &str, output: &str) {
        self.log.push_str(&format!("=== {name}\nran: {ran}\n{}\n\n", output.trim_end()));
    }
    fn failed(&mut self, name: &str, ran: &str, output: &str, fix: &str) {
        self.logged(name, ran, output);
        let item = self.push(name, ReadyState::NotReady);
        item.ran = Some(ran.into());
        item.output = Some(kept(output));
        item.fix = Some(fix.into());
    }
    fn not_set_up(&mut self, name: &str, note: &str) {
        self.push(name, ReadyState::NotSetUp).note = Some(note.into());
    }
    fn not_tried(&mut self, name: &str, waits_for: Option<&str>, note: &str) {
        let item = self.push(name, ReadyState::NotTried);
        item.waits_for = waits_for.map(Into::into);
        item.note = Some(note.into());
    }
    /// Not tried because the try was stopped, or because `waits_for` did not work.
    fn held_back(&mut self, name: &str, waits_for: Option<&str>) -> bool {
        if let Some((progress, clock)) = &self.progress {
            progress.at(name, clock.now_unix());
        }
        if self.stop {
            self.not_tried(name, None, "The try was stopped before this.");
            return true;
        }
        if let Some(item) = waits_for {
            self.not_tried(name, Some(item), &format!("It could not be tried because {item} did not work."));
            return true;
        }
        false
    }
}

impl PreparedReadiness {
    /// Try everything, in order, and report all of it. Never fails: problems are in the report.
    /// `stop` is read between items; what is left then is `not_tried`. The checkout is removed
    /// and teardown has run on every path.
    pub fn execute(&self, stop: &AtomicBool) -> ReadinessReport {
        let mut b = Builder { log: String::new(), items: vec![], stop: false, progress: Some((self.progress.clone(), self.clock.clone())) };
        let mut base_commit = None;
        let mut blocker: Option<String> = None;
        let mut checkout: Option<String> = None;

        let config = match &self.config {
            Ok(c) => Some(c),
            Err(e) => {
                b.failed("Project file", "Codebase file", e, "Fix the line it names in the Codebase file, or ask for a fix.");
                blocker = Some("Project file".into());
                None
            }
        };
        let base = config.map(|c| c.repo.base_branch.clone());
        if let (Some(config), Some(base)) = (config, base.as_deref()) {
            if !self.git {
                b.ready("Project file", Some("A folder without Git needs no project file."));
            } else {
                let branches = self.worktrees.branches(&self.repo).unwrap_or_default();
                if !branches.is_empty() && !branches.iter().any(|x| x == base) {
                    b.failed(
                        "Project file",
                        "Codebase file",
                        &format!("The base branch {base} does not exist."),
                        &format!("Set base_branch in the Codebase file to a branch that exists ({}).", branches.join(", ")),
                    );
                    blocker = Some("Project file".into());
                } else {
                    b.ready("Project file", None);
                }
            }
            let _ = config;
        }

        // The agent: installed and signed in. It starts nothing.
        b.stop = stop.load(Ordering::SeqCst);
        if !b.held_back("Agent", None) {
            let status = self.agent.agent_status("claude");
            if !status.installed {
                b.failed("Agent", "claude --version", "The agent is not installed.", "Install the agent, then try again.");
            } else if !status.signed_in {
                b.failed("Agent", "claude auth status", "The agent is not signed in.", "Sign the agent in, then try again.");
            } else {
                b.ready("Agent", None);
            }
        }

        // A throwaway checkout of the base branch, outside every Card's worktree and the Project's folder.
        if self.git && blocker.is_none() {
            if let Some(base) = base.as_deref() {
                match self.worktrees.checkout_base(&self.repo, base) {
                    Ok(path) => {
                        base_commit = self.worktrees.commit_ids(&path, base).ok().map(|(tip, _)| tip);
                        checkout = Some(path);
                    }
                    Err(e) => {
                        b.failed("Project file", &format!("check out {base}"), &e.to_string(), "Make sure the base branch exists and the folder is a Git repository.");
                        blocker = Some("Project file".into());
                    }
                }
            }
        }

        if let Some(config) = config {
            self.try_commands(&mut b, config, checkout.as_deref(), &mut blocker, stop);
        }
        self.try_secrets(&mut b);

        if let Some(path) = checkout {
            if let Some(config) = config {
                self.teardown(config, &path);
            }
            self.worktrees.remove_checkout(&self.repo, &path);
        }
        ReadinessReport { log: b.log, repo: self.repo.clone(), items: b.items, base_commit, made_at: self.made_at, fingerprint: self.fingerprint.clone() }
    }

    fn teardown(&self, config: &ProjectConfig, dir: &str) {
        let env = try_env(config);
        for command in &config.worktree.teardown {
            let _ = self.worktrees.run_command(dir, &expand(command), &env);
        }
    }

    fn try_commands(&self, b: &mut Builder, config: &ProjectConfig, checkout: Option<&str>, blocker: &mut Option<String>, stop: &AtomicBool) {
        let env = try_env(config);
        // Without Git there is no checkout: commands that need the Project's files cannot be tried.
        let dir = checkout.map(str::to_string).or_else(|| (!self.git).then(|| self.repo.clone()));
        let files_needed = |b: &mut Builder, name: &str| -> bool {
            if self.git {
                return false;
            }
            b.not_tried(name, None, "A folder without Git has no base branch to check out, and this needs a Card's files.");
            true
        };

        // Command sandbox.
        b.stop = stop.load(Ordering::SeqCst);
        if !b.held_back("Command sandbox", blocker.as_deref()) {
            match dir.as_deref() {
                Some(dir) => match self.worktrees.run_check(dir, "true", &env) {
                    Ok(out) if out.success => b.ready("Command sandbox", None),
                    Ok(out) => {
                        b.failed("Command sandbox", "true", &out.output, "Commands cannot start in the sandbox. Check [sandbox] in the Codebase file.");
                        blocker.get_or_insert_with(|| "Command sandbox".into());
                    }
                    Err(e) => {
                        b.failed("Command sandbox", "true", &e.to_string(), "Commands cannot start here. Check that a shell is installed and [sandbox] in the Codebase file.");
                        blocker.get_or_insert_with(|| "Command sandbox".into());
                    }
                },
                None => b.not_tried("Command sandbox", None, "There is no checkout to run it in."),
            }
        }

        // Each service, all of them.
        let mut service_blocker: Option<String> = None;
        let service_env = crate::runs::service_env(config);
        for service in &config.services {
            let name = format!("Service {}", service.name);
            b.stop = stop.load(Ordering::SeqCst);
            if b.held_back(&name, None) {
                continue;
            }
            match self.worktrees.ensure_service(&self.repo, service, &service_env) {
                Ok(()) => b.ready(&name, None),
                Err(e) => {
                    b.failed(&name, &service.ready, &e.to_string(), &format!("Start {} yourself with `{}`, or fix what that prints.", service.name, service.start));
                    service_blocker.get_or_insert(name);
                }
            }
        }
        let before_setup = blocker.clone().or(service_blocker);

        // Setup, after teardown has cleared anything a cut-short try left.
        b.stop = stop.load(Ordering::SeqCst);
        if config.worktree.setup.is_empty() {
            b.not_set_up("Setup", "The project file has no [worktree] setup.");
        } else if files_needed(b, "Setup") {
        } else if !b.held_back("Setup", before_setup.as_deref()) {
            let dir = dir.as_deref().expect("a directory when Git or a folder");
            self.teardown(config, dir);
            let mut failed = false;
            for command in &config.worktree.setup {
                let command = expand(command);
                if let Err(e) = self.worktrees.run_command(dir, &command, &env) {
                    b.failed("Setup", &command, &e.to_string(), "Fix this setup command in the Codebase file, or what it needs, then try again.");
                    failed = true;
                    break;
                }
            }
            if failed {
                blocker.get_or_insert_with(|| "Setup".into());
            } else {
                b.ready("Setup", None);
            }
        }
        let blocked = blocker.clone().or_else(|| b.items.iter().find(|i| i.name.starts_with("Service ") && i.state == ReadyState::NotReady).map(|i| i.name.clone()));
        let blocked = blocked.or_else(|| b.items.iter().find(|i| i.name == "Setup" && i.state == ReadyState::NotReady).map(|i| i.name.clone()));

        // Each Check, all of them.
        if config.checks.is_empty() {
            b.not_set_up("Checks", "The project file has no [[checks]].");
        }
        for check in &config.checks {
            let name = format!("Check {}", check.name);
            b.stop = stop.load(Ordering::SeqCst);
            if files_needed(b, &name) || b.held_back(&name, blocked.as_deref()) {
                continue;
            }
            self.run_item(b, &name, dir.as_deref().unwrap_or(""), &expand(&check.command), &env, "This Check already fails on the base branch, so every Card would fail it. Fix it there, or remove it from the Codebase file.");
        }

        // Commands of a checks phase: only the ones a person approved.
        for (blueprint, phase, command, approved) in &self.phase_commands {
            let name = format!("Phase command {blueprint} / {phase}: {command}");
            b.stop = stop.load(Ordering::SeqCst);
            if !approved {
                b.failed(&name, command, "A person has not approved this exact command, so it is not run.", "Read it in the Blueprint view and approve it.");
                continue;
            }
            if files_needed(b, &name) || b.held_back(&name, blocked.as_deref()) {
                continue;
            }
            self.run_item(b, &name, dir.as_deref().unwrap_or(""), &expand(command), &env, "This command fails on the base branch. Fix it, or change the phase.");
        }

        // Each screenshot recipe, once, in its first theme.
        if config.proof.screenshot.is_empty() {
            b.not_set_up("Screenshot recipes", "The project file has no [[proof.screenshot]]. A Card that needs UI proof will wait for one.");
        }
        for recipe in &config.proof.screenshot {
            let name = format!("Screenshot recipe {}", recipe.name);
            b.stop = stop.load(Ordering::SeqCst);
            if files_needed(b, &name) || b.held_back(&name, blocked.as_deref()) {
                continue;
            }
            self.try_recipe(b, &name, recipe, dir.as_deref().unwrap_or(""), &env);
        }

        // Behaviour proof: its test, once, on one existing test file.
        b.stop = stop.load(Ordering::SeqCst);
        match &config.proof.behaviour {
            None => b.not_set_up("Behaviour proof", "The project file has no [proof.behaviour]. A Card that needs it will wait."),
            Some(recipe) => {
                if !(files_needed(b, "Behaviour proof") || b.held_back("Behaviour proof", blocked.as_deref())) {
                    let dir = dir.as_deref().unwrap_or("");
                    let files = self.folders.list_files(dir).unwrap_or_default();
                    match files.iter().find(|f| recipe.test_paths.iter().any(|p| crate::gates::glob_match(p, f))) {
                        None => b.not_tried("Behaviour proof", None, "No file in the repository matches test_paths, so there is no test to try it with."),
                        Some(file) => {
                            let command = if recipe.test.contains("{files}") {
                                recipe.test.replace("{files}", &crate::proof_behaviour::shell_quote(file))
                            } else {
                                recipe.test.clone()
                            };
                            self.run_item(b, "Behaviour proof", dir, &expand(&command), &env, "The test fails on the base branch, so a Card's behaviour proof could not pass. Fix the test or `test` in [proof.behaviour].");
                        }
                    }
                }
            }
        }

        // Performance proof: build, then run once; it must print a number.
        b.stop = stop.load(Ordering::SeqCst);
        match &config.proof.performance {
            None => b.not_set_up("Performance proof", "The project file has no [proof.performance]. A Card that needs it will wait."),
            Some(recipe) => {
                if !(files_needed(b, "Performance proof") || b.held_back("Performance proof", blocked.as_deref())) {
                    let dir = dir.as_deref().unwrap_or("");
                    let build = expand(&recipe.build);
                    let run = expand(&recipe.run);
                    match self.worktrees.run_check(dir, &build, &env) {
                        Err(e) => b.failed("Performance proof", &build, &e.to_string(), "Fix `build` in [proof.performance]."),
                        Ok(out) if !out.success => b.failed("Performance proof", &build, &out.output, "The build fails on the base branch. Fix it, or `build` in [proof.performance]."),
                        Ok(_) => match self.worktrees.run_check(dir, &run, &env) {
                            Err(e) => b.failed("Performance proof", &run, &e.to_string(), "Fix `run` in [proof.performance]."),
                            Ok(out) if !out.success => b.failed("Performance proof", &run, &out.output, "The run fails on the base branch. Fix `run` in [proof.performance]."),
                            Ok(out) if !out.output.split_whitespace().any(|t| t.trim_matches(|c: char| !(c.is_ascii_digit() || c == '.')).parse::<f64>().is_ok()) => {
                                b.failed("Performance proof", &run, &out.output, "`run` has to print a number. Fix it in [proof.performance].")
                            }
                            Ok(_) => b.ready("Performance proof", None),
                        },
                    }
                }
            }
        }

        // Never run: they may use an agent and cost money, or they are a person's.
        if config.sandbox.agent.is_some() {
            b.not_tried(
                "Agent sandbox",
                None,
                "Nothing the board can call says whether a Docker Sandbox can start without starting an agent, so it is not tried.",
            );
        }
        if config.review.e2e.is_some() {
            b.not_tried("End-to-end suite", None, "It may use an agent and cost money, so it is never run here.");
        }
    }

    /// Run one command in `dir`; a failure carries what it printed.
    fn run_item(&self, b: &mut Builder, name: &str, dir: &str, command: &str, env: &CommandEnv, fix: &str) {
        match self.worktrees.run_check(dir, command, env) {
            Ok(out) if out.success => {
                b.logged(name, command, &out.output);
                b.ready(name, None);
            }
            Ok(out) => b.failed(name, command, &out.output, fix),
            Err(e @ EngineError::TimedOut(_)) => b.failed(name, command, &e.to_string(), "Make the command finish, or raise command_minutes under [limits], then try again."),
            Err(e) => b.failed(name, command, &e.to_string(), "The command could not start. Install the program it runs, then try again."),
        }
    }

    fn try_recipe(&self, b: &mut Builder, name: &str, recipe: &ScreenshotRecipe, dir: &str, env: &CommandEnv) {
        let theme = recipe.themes.first().cloned().unwrap_or_else(|| "light".into());
        let fix = "Fix the recipe in the Codebase file, or install the browser from How you work.";
        if let Some(command) = &recipe.capture {
            let request = ScreenshotRequest {
                scenario: recipe.name.clone(),
                url: expand(&recipe.url),
                serve: recipe.serve.as_deref().map(expand),
                seed: recipe.seed.clone(),
                command: command.clone(),
                viewport: recipe.viewport.clone(),
                theme,
                role: recipe.role.clone(),
            };
            match self.worktrees.capture_screenshot(dir, None, &request, env) {
                Ok(png) if png.starts_with(b"\x89PNG\r\n\x1a\n") => b.ready(name, None),
                Ok(_) => b.failed(name, command, "The capture command did not write a PNG.", fix),
                Err(e) => b.failed(name, command, &e.to_string(), fix),
            }
            return;
        }
        let Some(ready_url) = recipe.ready_url.as_deref() else {
            b.failed(name, recipe.serve.as_deref().unwrap_or(""), "The recipe has neither `capture` nor `ready_url`, so the board cannot tell when the app is up.", "Add `ready_url` (and `serve`) to the recipe.");
            return;
        };
        let login: Vec<LoginRequest> = recipe
            .login
            .iter()
            .filter_map(|s| s.request.as_ref().map(|url| LoginRequest { method: s.method.clone().unwrap_or_else(|| "POST".into()), url: expand(url), body: s.body.clone() }))
            .collect();
        let serve = expand(recipe.serve.as_deref().unwrap_or("true"));
        let shot = BrowserShot { url: expand(&recipe.url), viewport: recipe.viewport.clone(), theme, login };
        let served = self.worktrees.with_served_app(dir, None, &serve, &expand(ready_url), recipe.ready_timeout_secs.unwrap_or(DEFAULT_READY_SECS), env, &mut |_| {
            let png = self.browser.capture(&shot)?;
            if png.starts_with(b"\x89PNG\r\n\x1a\n") {
                Ok(())
            } else {
                Err(EngineError::Invalid("the browser did not return a PNG".into()))
            }
        });
        match served {
            Ok(()) => b.ready(name, None),
            Err(e) => b.failed(name, &serve, &e.to_string(), fix),
        }
    }

    fn try_secrets(&self, b: &mut Builder) {
        for (name, stored) in &self.secrets {
            let item = format!("Delivery secret {name}");
            if *stored {
                b.ready(&item, None);
            } else {
                // Only the name is ever looked at, never a value.
                let it = b.push(&item, ReadyState::NotReady);
                it.ran = Some("look for the stored name".into());
                it.output = Some(format!("{name} is not stored."));
                it.fix = Some(format!("Store {name} in the Blueprint view before the first delivery. A person delivers, so no Card waits for it."));
            }
        }
    }
}

impl Engine {
    /// Read what a try needs. Never fails for a project file that is wrong: that is the result.
    pub fn prepare_readiness(&self, repo: &str) -> PreparedReadiness {
        let config = self.project_config(repo).map_err(|e| e.to_string());
        let git = !self.is_card_folder_project(repo);
        let file = self.project_blueprints(repo).ok();
        let phase_commands = file
            .as_ref()
            .map(|f| {
                self.phase_commands_of(f)
                    .into_iter()
                    .filter(|p| p.step == StepType::Checks)
                    .flat_map(|p| p.commands.into_iter().map(move |c| (p.blueprint.clone(), p.phase.clone(), c.command, c.approved)))
                    .collect()
            })
            .unwrap_or_default();
        PreparedReadiness {
            repo: repo.to_string(),
            config,
            git,
            agent: self.ports.agent.clone(),
            worktrees: self.ports.worktrees.clone(),
            folders: self.ports.folders.clone(),
            browser: self.ports.browser.clone(),
            phase_commands,
            secrets: self.secrets(repo).into_iter().map(|s| (s.name, s.stored)).collect(),
            made_at: self.ports.clock.now_unix(),
            fingerprint: self.readiness_fingerprint(repo),
            stop: Arc::new(AtomicBool::new(false)),
            progress: Arc::new(TryProgress::default()),
            clock: self.ports.clock.clone(),
        }
    }

    /// Begin a try as a job, for the shell and the board's own tries. `None` while one runs. A
    /// person's try also lifts a stop, so held Cards are tried again by themselves.
    pub fn start_try(&mut self, repo: &str) -> Option<crate::Job> {
        if self.readiness_running {
            return None;
        }
        let prepared = self.prepare_readiness(repo);
        self.readiness_running = true;
        self.readiness_stopped = false;
        self.trying = Some((prepared.made_at, prepared.stop.clone(), prepared.progress.clone()));
        Some(crate::Job::new(prepared, repo))
    }

    /// Ask the try that is running to stop after the item it is at. What is left is not tried and
    /// the result is not kept, so the last one stands. Held Cards wait for a person to try again.
    pub fn stop_try(&mut self) -> bool {
        let Some((_, stop, _)) = &self.trying else { return false };
        stop.store(true, Ordering::SeqCst);
        self.readiness_stopped = true;
        true
    }

    /// The try that is running, if one is.
    pub fn trying(&self) -> Option<TryingView> {
        let (started_at, _, progress) = self.trying.as_ref()?;
        let at = progress.get();
        Some(TryingView { started_at: *started_at, item: at.as_ref().map(|a| a.0.clone()), item_since: at.map(|a| a.1) })
    }

    /// What a result depends on: the project file's text and the checks phases of the Blueprints.
    fn readiness_fingerprint(&self, repo: &str) -> String {
        let file = crate::config::find(self.ports.repo.as_ref(), repo).ok().flatten().map(|f| f.text).unwrap_or_default();
        let mut checks = String::new();
        if let Ok(flows) = self.project_blueprints(repo) {
            for (name, flow) in &flows.blueprints {
                for phase in flow.phases.iter().filter(|p| p.step == StepType::Checks) {
                    checks.push_str(&format!("{name}/{phase:?};"));
                }
            }
        }
        fnv(&format!("{file}\u{0}{checks}"))
    }

    /// Keep what a try found with the board's state.
    pub fn finish_readiness(&mut self, report: ReadinessReport) -> Result<Vec<Event>, EngineError> {
        self.keep_log(&report.log);
        let stopped = self.trying.as_ref().is_some_and(|(_, stop, _)| stop.load(Ordering::SeqCst));
        self.trying = None;
        if stopped {
            // A try that was stopped is a part of one: the last whole result stands.
            self.readiness_running = false;
            return Ok(vec![]);
        }
        let readiness = Readiness {
            repo: report.repo,
            items: report.items,
            base_commit: report.base_commit,
            made_at: report.made_at,
            fingerprint: report.fingerprint,
        };
        let event = Event::ProjectTried {
            repo: readiness.repo.clone(),
            ready: readiness.ready(),
            not_ready: readiness.items.iter().filter(|i| i.state == ReadyState::NotReady).map(|i| i.name.clone()).collect(),
        };
        let mut next = self.state.clone();
        self.readiness_running = false;
        // The Orchestrator hears once that the Project became ready, since it was refused while it was not.
        // A result that no longer held refused starts too, however ready it had been.
        let was_not_ready = self.readiness_in(&self.state, &readiness.repo).is_none_or(|v| !v.ready || !v.trusted);
        let waiters = self.state.usage.held.values().any(|h| !h.waits.is_empty());
        let now_ready = readiness.ready();
        next.keep_readiness(readiness);
        if now_ready && (was_not_ready || waiters) {
            self.wake_for(&mut next, "The Project is ready: what Cards were waiting for works now.".into(), false);
        }
        self.commit(next)?;
        Ok(vec![event])
    }

    /// Keep the whole of what a try printed beside the Proof files, outside the Project. A log that
    /// cannot be written is not a reason to lose the result.
    fn keep_log(&self, log: &str) {
        if log.is_empty() {
            return;
        }
        let run = self.ports.proof.runs(READINESS_RUN).ok().and_then(|r| r.last().copied()).map_or(1, |n| n + 1);
        let _ = self.ports.proof.write(READINESS_RUN, run, "try.log", log.as_bytes());
    }

    /// `Command::TryProject`: prepare, execute and finish in one dispatch.
    pub(crate) fn try_project(&mut self, repo: &str, emit: &mut dyn FnMut(&Event)) -> Result<Vec<Event>, EngineError> {
        let prepared = self.prepare_readiness(repo);
        let report = prepared.execute(&AtomicBool::new(false));
        let events = self.finish_readiness(report)?;
        for e in &events {
            emit(e);
        }
        Ok(events)
    }

    /// The last result for this Project and whether it can still be trusted. `None` before the
    /// first try, and for a board saved before this existed.
    pub fn readiness(&self, repo: &str) -> Option<ReadinessView> {
        self.readiness_in(&self.state, repo)
    }

    /// [`Engine::readiness`] as of `state`, so a transaction can ask it.
    pub(crate) fn readiness_in(&self, state: &crate::BoardState, repo: &str) -> Option<ReadinessView> {
        let r = state.readiness_of(repo)?;
        let same_files = r.fingerprint == self.readiness_fingerprint(repo);
        let age = self.ports.clock.now_unix().saturating_sub(r.made_at);
        // A merge alone does not ask for another try, but a day-old result is not trusted once the base moved.
        let moved = || match (&r.base_commit, self.project_config(repo).ok()) {
            (Some(was), Some(config)) => self.ports.worktrees.commit_ids(repo, &config.repo.base_branch).map(|(tip, _)| &tip != was).unwrap_or(false),
            _ => false,
        };
        let trusted = same_files && (age < TRUST_SECS || !moved());
        Some(ReadinessView { items: r.items.clone(), base_commit: r.base_commit.clone(), made_at: r.made_at, ready: r.ready(), trusted })
    }
}
