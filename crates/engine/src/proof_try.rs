//! Trying a plan's proof before it is approved (docs/specs/proving.md, "The board tries the proof
//! before you approve"): what the Codebase needs to prove a Card is run once on its base branch,
//! with no Card and no agent, so a missing recipe or a database that is down is found before a
//! build is paid for.
//!
//! The result is one per Codebase and is used again for the next plan, until the Codebase file
//! changes, or a day has passed and the base branch moved. It runs as a Job: `start_try` reads what
//! is needed, `PreparedTry::execute` runs with no engine held, `finish_try` keeps the result.

use std::sync::Arc;

use serde::{Deserialize, Serialize};

use crate::config::ProjectConfig;
use crate::faults::{fault, slug};
use crate::ports::{Browser, CardFolders, CommandEnv, Worktrees};
use crate::{BoardState, CardId, Cause, Engine, EngineError, Event, Fault, Plan, PlanState, ProofKind};

/// A result stays trusted this long after the base branch moved.
const TRUST_SECS: u64 = 24 * 60 * 60;
/// The port a try uses for `{port}`: outside the range Cards get (42000 to 48999).
const TRY_PORT: u64 = 49_100;
/// The database a try uses for `{db}`: no Card can have this name.
const TRY_DATABASE: &str = "factory_readiness";
/// The most output kept for one failure.
const KEEP_OUTPUT: usize = 4_000;
/// How many existing test files are run to find one that passes.
const TEST_FILES: usize = 3;

/// The key of a Codebase file with no screenshot recipe.
const MISSING_RECIPE: &str = "proof:screenshot-recipe:setup";

/// One thing that did not work on the base branch.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TriedFault {
    pub fault: Fault,
    /// The kind of Proof this stops; `None` when nothing can be proved without it.
    pub needs: Option<ProofKind>,
    /// The end of what it printed.
    pub output: String,
}

impl TriedFault {
    /// Whether a plan cannot be approved with this. A Check or a test that ran and failed on the
    /// base branch is only shown: the Card may be the one that repairs it.
    fn stops(&self, plan: &Plan) -> bool {
        !self.fault.key.ends_with(":base") && self.concerns(plan)
    }

    fn concerns(&self, plan: &Plan) -> bool {
        let Some(kind) = self.needs else { return true };
        // One recipe of several matters only to a plan that opens a page with it.
        let all = plan.all_proof();
        let of_kind = || all.iter().map(|(_, c)| c).filter(|c| c.proof == kind);
        let elsewhere = kind == ProofKind::Ui && self.fault.key != MISSING_RECIPE && of_kind().count() > 0 && of_kind().all(|c| c.recipe.as_ref().is_some_and(|r| *r != self.fault.source));
        (plan.proof_kinds.contains(&kind) || of_kind().count() > 0) && !elsewhere
    }
}

/// What a try of one Codebase found, kept with the board's state.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProofTry {
    pub repo: String,
    /// The base branch's tip when it was tried.
    pub base_commit: Option<String>,
    /// Unix seconds, from the injected clock.
    pub made_at: u64,
    /// The Codebase file it was tried with.
    pub fingerprint: String,
    pub faults: Vec<TriedFault>,
}

/// What a waiting plan shows about its proof.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PlanTry {
    /// The proof is being tried now, or is about to be.
    pub trying: bool,
    pub base: String,
    /// What has to be fixed, or left to the person, before the plan can be approved.
    pub stops: Vec<TriedFault>,
    /// What failed on the base branch too and does not stop the plan.
    pub shown: Vec<TriedFault>,
}

/// Everything a try needs, read while the engine was held.
pub struct PreparedTry {
    repo: String,
    config: Result<ProjectConfig, String>,
    git: bool,
    worktrees: Arc<dyn Worktrees>,
    folders: Arc<dyn CardFolders>,
    browser: Arc<dyn Browser>,
    made_at: u64,
    fingerprint: String,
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

fn end_of(output: &str) -> String {
    let text = output.trim_end();
    let mut start = text.len().saturating_sub(KEEP_OUTPUT);
    while !text.is_char_boundary(start) {
        start += 1;
    }
    text[start..].to_string()
}

fn tried(needs: Option<ProofKind>, source: &str, key: impl Into<String>, reason: impl Into<String>, output: &str) -> TriedFault {
    TriedFault { fault: fault(Cause::Setup, source, key, reason), needs, output: end_of(output) }
}

/// Proof the Codebase file has no recipe for, which needs no command to find out.
fn missing_recipes(config: &ProjectConfig) -> Vec<TriedFault> {
    lacking(config)
        .into_iter()
        .map(|(kind, needs)| {
            let (source, key) = if kind == ProofKind::Ui { ("screenshot recipe", MISSING_RECIPE) } else { ("test recipe", "proof:test-recipe:setup") };
            tried(Some(kind), source, key, format!("The Codebase file has no {needs}. Fix: add one in Settings."), "")
        })
        .collect()
}

/// The kinds of Proof a Codebase file has no recipe for, and what each needs.
pub(crate) fn lacking(config: &ProjectConfig) -> Vec<(ProofKind, &'static str)> {
    let mut out = vec![];
    if config.proof.screenshot.is_empty() {
        out.push((ProofKind::Ui, "[[proof.screenshot]] recipe"));
    }
    if config.proof.behaviour.is_none() {
        out.push((ProofKind::BehaviourOrData, "[proof.behaviour] test"));
    }
    out
}

impl PreparedTry {
    /// Try it all. Never fails: what did not work is in the result. The checkout is removed and
    /// teardown has run on every path.
    pub fn execute(&self) -> ProofTry {
        let mut result = ProofTry { repo: self.repo.clone(), base_commit: None, made_at: self.made_at, fingerprint: self.fingerprint.clone(), faults: vec![] };
        let config = match &self.config {
            Ok(c) => c,
            Err(e) => {
                result.faults.push(tried(None, "Codebase file", "setup:file", "The Codebase file cannot be read. Fix: correct the line it names.", e));
                return result;
            }
        };
        result.faults = missing_recipes(config);
        if let Err(why) = crate::services::bring_up(self.worktrees.as_ref(), config, &self.repo) {
            result.faults.push(TriedFault { fault: crate::faults::of_service(&why), needs: None, output: String::new() });
            return result;
        }
        if !self.git {
            // There is no base branch to check out, and commands need a Card's files.
            return result;
        }
        let base = config.repo.base_branch.as_str();
        let dir = match self.worktrees.checkout_base(&self.repo, base) {
            Ok(dir) => dir,
            Err(e) => {
                let reason = format!("The base branch {base} could not be checked out. Fix: set base_branch in the Codebase file to a branch that exists.");
                result.faults.push(tried(None, "Base branch", "setup:branch", reason, &e.to_string()));
                return result;
            }
        };
        result.base_commit = self.worktrees.commit_ids(&dir, base).ok().map(|(tip, _)| tip);
        // Clears anything a try that was cut short left behind.
        self.teardown(config, &dir);
        self.run_all(config, &dir, &mut result.faults);
        self.teardown(config, &dir);
        self.worktrees.remove_checkout(&self.repo, &dir);
        result
    }

    fn teardown(&self, config: &ProjectConfig, dir: &str) {
        let env = try_env(config);
        for command in &config.worktree.teardown {
            let _ = self.worktrees.run_command(dir, &expand(command), &env);
        }
    }

    fn run_all(&self, config: &ProjectConfig, dir: &str, faults: &mut Vec<TriedFault>) {
        let env = try_env(config);
        let base = config.repo.base_branch.as_str();
        // Before setup, so that installed packages and their tests are not among them.
        let files = self.folders.list_files(dir).unwrap_or_default();
        for command in &config.worktree.setup {
            let command = expand(command);
            if let Err(e) = self.worktrees.run_command(dir, &command, &env) {
                let reason = format!("The setup command `{command}` fails on {base}, so no card can be built. Fix: correct it in the Codebase file, or install what it needs.");
                faults.push(tried(None, "Setup", "setup:worktree", reason, &e.to_string()));
                return;
            }
        }
        let place = crate::proof_ui::Place { worktrees: self.worktrees.as_ref(), browser: self.browser.as_ref(), worktree: dir, env: &env, expand: &expand };
        for recipe in &config.proof.screenshot {
            if let Err(why) = crate::proof_ui::try_recipe(&place, recipe) {
                let reason = format!("The screenshot recipe \"{}\" takes no picture on {base}. {why}", recipe.name);
                faults.push(tried(Some(ProofKind::Ui), &recipe.name, format!("proof:{}:setup", slug(&recipe.name)), reason, ""));
            }
        }
        faults.extend(self.try_test(config, dir, &files, &env));
        for check in &config.checks {
            let command = expand(&check.command);
            let source = format!("Check {}", check.name);
            faults.extend(self.try_command(None, dir, &command, &env, &source, &format!("check:{}", slug(&check.name)), base));
        }
    }

    /// Whether the way one test is run works, with a test file the Codebase has already.
    fn try_test(&self, config: &ProjectConfig, dir: &str, files: &[String], env: &CommandEnv) -> Option<TriedFault> {
        let recipe = config.proof.behaviour.as_ref()?;
        let tests = files.iter().filter(|f| recipe.test_paths.iter().any(|p| crate::gates::glob_match(p, f)));
        let mut first = None;
        for file in tests.take(TEST_FILES) {
            let command = expand(&crate::proof_behaviour::test_command(recipe, std::slice::from_ref(file), None));
            let found = self.try_command(Some(ProofKind::BehaviourOrData), dir, &command, env, "failing-first test", "proof:failing-first-test", &config.repo.base_branch)?;
            first.get_or_insert(found);
        }
        first
    }

    #[allow(clippy::too_many_arguments)]
    fn try_command(&self, needs: Option<ProofKind>, dir: &str, command: &str, env: &CommandEnv, source: &str, key: &str, base: &str) -> Option<TriedFault> {
        let (end, reason, output) = match self.worktrees.run_check(dir, command, env) {
            Ok(out) if out.success => return None,
            Ok(out) if crate::services::says_unreachable(&out.output) => {
                (":setup", format!("`{command}` could not reach a service it needs. Fix: start the service, or name it under [[services]] in the Codebase file."), out.output)
            }
            Ok(out) => (":base", format!("`{command}` fails on {base} already, before anything is changed."), out.output),
            Err(EngineError::TimedOut(said)) => (":time", format!("`{command}` did not finish. Fix: make it finish, or raise command_minutes under [limits]."), said),
            Err(e) => (":start", format!("`{command}` could not start. Fix: install the program it runs and put it on the PATH."), e.to_string()),
        };
        Some(tried(needs, source, format!("{key}{end}"), reason, &output))
    }
}

impl Engine {
    /// The Codebase a waiting plan is to be built in, when its proof is one the board tries.
    fn plan_to_try(&self, state: &BoardState, card: CardId) -> Option<String> {
        if !self.ports.try_plans {
            return None;
        }
        state.plans.get(&card).filter(|p| {
            // The Tickets of a split across several Codebases have no one place to be tried in.
            p.state == PlanState::Proposed && (p.split.is_empty() || (p.plans_its_parts() && state.codebases.len() < 2))
        })?;
        state.cards.iter().find(|c| c.id == card).filter(|c| state.is_planning(c))?;
        let repo = match state.plan_codebase.get(&card) {
            // Approving is refused already while the plan does not say where it is built.
            Some(p) => p.folder.clone()?,
            None => self.card_folder(card, &self.home_folder(state)?),
        };
        self.card_blueprint_named(card, &repo).ok().filter(|(_, b)| b.has_checks())?;
        Some(repo)
    }

    fn try_fingerprint(&self, repo: &str) -> String {
        fnv(&crate::config::find(self.ports.repo.as_ref(), repo).ok().flatten().map(|f| f.text).unwrap_or_default())
    }

    /// The last try of this Codebase, while it can still be trusted.
    fn trusted_try<'a>(&self, state: &'a BoardState, repo: &str) -> Option<&'a ProofTry> {
        let t = state.proof_tries.iter().find(|t| t.repo == repo)?;
        let moved = || match (&t.base_commit, self.project_config(repo)) {
            (Some(was), Ok(config)) => self.ports.worktrees.commit_ids(repo, &config.repo.base_branch).is_ok_and(|(tip, _)| &tip != was),
            _ => false,
        };
        let recent = self.ports.clock.now_unix().saturating_sub(t.made_at) < TRUST_SECS;
        (t.fingerprint == self.try_fingerprint(repo) && (recent || !moved())).then_some(t)
    }

    /// What a waiting plan shows about its proof; `None` when there is nothing to try.
    pub(crate) fn plan_try(&self, state: &BoardState, card: CardId) -> Option<PlanTry> {
        let repo = self.plan_to_try(state, card)?;
        let plan = state.plans.get(&card)?;
        let base = self.project_config(&repo).map(|c| c.repo.base_branch).unwrap_or_else(|_| "the base branch".into());
        let trying = self.trying.as_deref() == Some(repo.as_str());
        let Some(done) = self.trusted_try(state, &repo).filter(|_| !trying) else {
            return Some(PlanTry { trying: true, base, stops: vec![], shown: vec![] });
        };
        let (stops, rest): (Vec<TriedFault>, Vec<TriedFault>) = done.faults.iter().cloned().partition(|f| f.stops(plan));
        // A command a plan names is not run before a person has read it, only looked at.
        let refused = plan.all_proof().into_iter().filter_map(|(name, c)| {
            let why = crate::proof_command::refused(c.command.as_deref()?)?;
            Some(tried(Some(ProofKind::Command), &name, "proof:command:setup", if plan.split.is_empty() { format!("Its command {why}") } else { format!("{name}: its command {why}") }, ""))
        });
        let stops = stops.into_iter().chain(refused).collect();
        Some(PlanTry { trying: false, base, stops, shown: rest.into_iter().filter(|f| f.concerns(plan)).collect() })
    }

    /// Refuse the approval of a plan whose proof has not been tried, or cannot run.
    pub(crate) fn proof_can_run(&self, state: &BoardState, card: CardId) -> Result<(), EngineError> {
        let Some(t) = self.plan_try(state, card) else { return Ok(()) };
        if t.trying {
            return Err(EngineError::Invalid(format!("card #{card}'s proof is being tried on {} first. Fix: wait for it to finish, then approve.", t.base)));
        }
        let Some(first) = t.stops.first() else { return Ok(()) };
        Err(EngineError::Invalid(format!("card #{card}'s proof cannot run yet: {} Then try it again, or {}.", first.fault.reason, if state.plans.get(&card).is_some_and(|p| p.split.is_empty()) { "judge that criterion yourself" } else { "send the plan back" })))
    }

    /// A try some waiting plan needs, as a Job. One runs at a time.
    pub(crate) fn start_try(&mut self) -> Option<crate::Job> {
        if self.trying.is_some() {
            return None;
        }
        let waiting = self.state.cards.iter().filter_map(|c| self.plan_to_try(&self.state, c.id));
        let repo = waiting.into_iter().find(|repo| self.trusted_try(&self.state, repo).is_none())?;
        let prepared = PreparedTry {
            config: self.project_config(&repo).map_err(|e| e.to_string()),
            git: !self.is_card_folder_project(&repo),
            worktrees: self.ports.worktrees.clone(),
            folders: self.ports.folders.clone(),
            browser: self.ports.browser.clone(),
            made_at: self.ports.clock.now_unix(),
            fingerprint: self.try_fingerprint(&repo),
            repo: repo.clone(),
        };
        self.trying = Some(repo.clone());
        Some(crate::Job::new(prepared, &repo))
    }

    pub(crate) fn finish_try(&mut self, result: ProofTry) -> Result<Vec<Event>, EngineError> {
        self.trying = None;
        let mut next = self.state.clone();
        let event = Event::ProofTried { repo: result.repo.clone() };
        next.proof_tries.retain(|t| t.repo != result.repo);
        next.proof_tries.push(result);
        self.commit(next)?;
        Ok(vec![event])
    }

    /// `TryProofAgain`: something was fixed that the board cannot see, such as a service.
    pub(crate) fn try_proof_again(&self, next: &mut BoardState, card: CardId) -> Result<Vec<Event>, EngineError> {
        let repo = self.plan_to_try(next, card).ok_or_else(|| EngineError::Invalid(format!("card #{card} has no plan whose proof can be tried")))?;
        next.proof_tries.retain(|t| t.repo != repo);
        Ok(vec![])
    }

    /// `JudgeMyself`: the person looks at this criterion at review, and nothing captures it.
    pub(crate) fn judge_myself(&self, next: &mut BoardState, card: CardId, number: u32) -> Result<Vec<Event>, EngineError> {
        let plan = next.plans.get_mut(&card).filter(|p| p.state == PlanState::Proposed);
        let plan = plan.ok_or_else(|| EngineError::Invalid(format!("card #{card} has no proposed plan to change")))?;
        let Some(c) = plan.criteria.iter_mut().find(|c| c.number == number) else {
            return Err(EngineError::Invalid(format!("the plan of card #{card} says nothing about criterion {number}")));
        };
        *c = crate::CriterionPlan { number, expect: c.expect.take().filter(|_| c.command.is_none()), ..Default::default() };
        plan.proof_kinds = crate::plans::kinds_of(&plan.criteria);
        self.record(next, card, crate::TimelineKind::Decision, format!("You will judge criterion {number} yourself, with no proof captured"));
        Ok(vec![])
    }
}
