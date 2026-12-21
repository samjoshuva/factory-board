//! Proving: the project's ordered Checks and the plan's Proof kinds, run in the card's
//! worktree. Results (with logs) are stored per card and per run: the summary in the board state,
//! the originals in the [`ProofFolder`](crate::ports::ProofFolder), never in the project repo.
//!
//! A run has three steps so a client can hold the engine only briefly: [`Engine::prepare_proving`]
//! (checks and marks the card running), [`PreparedProving::execute`] (the long part; touches no
//! engine state) and [`Engine::finish_proving`] (records the result and decides: pass, send back
//! to Building, or stop as Needs you). `Command::RunProving` does all three in one dispatch.
//!
//! Extension point for Proof kinds: implement [`ProofRunner`] for a [`ProofKind`] and add it to
//! [`builtin_runners`] (or call [`Engine::register_proof_runner`]). A runner gets a
//! [`ProofContext`] (the worktree, the project config, the run's [`RunFolder`]) and returns
//! [`ProofOutcome`]: the items it stored and the evidence they give. Which acceptance criteria that
//! evidence settles is the approved plan's call, per Ticket.
//!
//! Before any Check, the card's work must be committed: only commits reach the pull request.

use std::sync::Arc;

use crate::checklist::ChecklistJob;
use crate::judge::{JudgeJob, Kept};
use crate::review::ReviewJob;
use crate::config::ProjectConfig;
use crate::ports::{CommandEnv, ProofFolder, RunFolder, RunRequest, Worktrees};
use crate::runs::{card_env, command_env, database_name, expand};
use crate::placement::Stage;
use crate::{
    BoardState, CardId, CheckResult, CriterionPlan, CriterionProgress, CriterionState, Engine, EngineError, Event, Mover,
    FailureClass, Phase, ProofItem, ProofKind, ProvingRecord, ProvingRun, ResultStatus, Status, TimelineKind,
};

/// Everything a proof runner may use. Runners never touch engine state.
pub struct ProofContext<'a> {
    pub card: CardId,
    /// The Proving run number (from 1).
    pub run: u32,
    /// The card's worktree.
    pub worktree: &'a str,
    pub config: &'a ProjectConfig,
    /// The card's variables, such as its private database name.
    pub env: &'a CommandEnv,
    /// The card's private test database.
    pub database: &'a str,
    /// Files changed on the card's branch since it left the base branch.
    pub changed_files: &'a [String],
    /// How the approved plan shows each criterion; UI proof opens the pages it names.
    pub criteria: &'a [CriterionPlan],
    pub worktrees: &'a dyn Worktrees,
    pub browser: &'a dyn crate::ports::Browser,
    /// This run's slice of the proof folder. Write originals here; keep the returned links.
    pub folder: &'a RunFolder,
}

/// What a proof runner produced.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct ProofOutcome {
    pub items: Vec<ProofItem>,
    /// What this proof can show a criterion with: the recipe's name (UI proof) or `None`, and
    /// the evidence link. Used only when no item failed.
    pub evidence: Vec<(Option<String>, String)>,
}

/// Produces one kind of Proof. A runner returns `Err` only for what it cannot even attempt;
/// the engine records that as a failed item. Add new kinds in their own module.
pub trait ProofRunner: Send + Sync {
    fn kind(&self) -> ProofKind;
    fn prove(&self, ctx: &ProofContext) -> Result<ProofOutcome, EngineError>;
}

/// The runners every engine starts with. Each Proof kind ticket adds its runner here.
pub fn builtin_runners() -> Vec<Arc<dyn ProofRunner>> {
    vec![
        Arc::new(crate::proof_behaviour::BehaviourProof),
        Arc::new(crate::proof_ui::UiProof),
        Arc::new(crate::proof_performance::PerformanceProof),
    ]
}

/// A Proving run that has been checked and marked running, ready to execute.
pub struct PreparedProving {
    pub(crate) card: CardId,
    run: u32,
    /// The checks phase the card is in.
    phase: String,
    /// `BoardState::work_changes` for the card when the run started.
    changes: u64,
    /// The Project's own folder, where its services are started.
    repo: String,
    worktree: String,
    database: String,
    config: ProjectConfig,
    /// The setup commands, for a worktree no run has set up: the one a whole Spec is checked in.
    setup: Vec<String>,
    kinds: Vec<ProofKind>,
    criteria: Vec<CriterionPlan>,
    runners: Vec<Arc<dyn ProofRunner>>,
    worktrees: Arc<dyn Worktrees>,
    browser: Arc<dyn crate::ports::Browser>,
    folder: RunFolder,
    store: Arc<dyn ProofFolder>,
    /// Run the project's `[[checks]]` and the plan's Proof (the phase says so).
    project_checks: bool,
    /// The phase's written checklist, scored by a second agent.
    checklist: Option<ChecklistJob>,
    /// The phase's criteria judge, when `judge_criteria` is set.
    judge: Option<JudgeJob>,
    /// The phase's reviewer, when `review` is set and the project has a diff to read.
    reviewer: Option<ReviewJob>,
    /// Why there is no reviewer.
    no_review: &'static str,
    /// Set when the reviewer is left out only because it used up `[review] max_reviews`: true
    /// when its last look did not pass. The cap bounds what a model costs, never what runs code.
    capped: Option<bool>,
    /// A person's overrides this run keeps, so that it can reach the reviewer. Empty without one.
    kept: Kept,
    /// The phase's own commands, every one already approved by a person. Run after the project's Checks.
    commands: Vec<String>,
}

/// What [`PreparedProving::execute`] found, to be recorded by [`Engine::finish_proving`].
#[derive(Debug, Clone, PartialEq)]
pub struct ProvingReport {
    run: ProvingRun,
    /// Criteria proved by Proof, with evidence links. Empty when the run failed.
    proved: Vec<(u32, String)>,
    /// The Check that failed also fails on the base branch, so a rebuild would not help.
    fails_on_base: Option<String>,
    /// A Check whose command could not start (missing program, no shell). Retrying cannot fix it.
    could_not_start: Option<String>,
    /// A Check or suite that ran past its time limit and was stopped. No retry: it may hang again.
    timed_out: Option<String>,
    nothing_to_run: bool,
    /// The reviewer used up its looks without ever clearing the work, so a person decides.
    held_for_review: bool,
    /// What the guard refused the scoring agent or the criteria judge, and which overrides were kept.
    scorer_notes: Vec<String>,
    /// What the judge and scorer spent: ledger kind, dollars, turns.
    spend: Vec<(crate::LedgerKind, f64, u32)>,
    /// The judge's own earlier-step line when it did not run, or the reason it could not.
    judge_note: Option<String>,
    /// The diff the reviewer was given could not be stored next to the run.
    review_notes: Vec<String>,
    /// The usage limit stopped one of its agents, so the run says nothing about the work.
    limited: Option<crate::ports::UsageLimit>,
}

const LOG_TAIL_CHARS: usize = 4000;

/// How a Proving run's explanation starts when the card's branch holds nothing to deliver.
const NO_COMMITS: &str = "The branch has no commits beyond";

/// Printed once setup has worked in the base checkout, so a failure there is known to be the
/// Check's own and not a missing install.
pub const BASE_SETUP_OK: &str = "factory-base-setup-ok";

fn tail(text: &str, max: usize) -> String {
    let count = text.chars().count();
    if count <= max {
        return text.trim_end().to_string();
    }
    text.chars().skip(count - max).collect::<String>().trim_end().to_string()
}

fn last_lines(text: &str, n: usize) -> String {
    let lines: Vec<&str> = text.lines().filter(|l| !l.trim().is_empty()).collect();
    lines[lines.len().saturating_sub(n)..].join(" | ")
}

/// The lines of a failed Check's output that name what is wrong, each with the file line before it
/// when there is one (a linter prints the file, then its findings). The last lines of a build tool
/// are often its own summary or noise, so the real error is not in them.
fn error_lines(text: &str, max: usize) -> Vec<String> {
    let mut out: Vec<String> = vec![];
    let mut file: Option<&str> = None;
    for line in text.lines() {
        let body = line.split_once(": ").filter(|(p, _)| !p.contains(' ')).map_or(line, |(_, rest)| rest).trim();
        if body.contains('/') && !body.contains(' ') && body.rsplit('.').next().is_some_and(|e| (1..=4).contains(&e.len())) {
            file = Some(body);
            continue;
        }
        let low = body.to_lowercase();
        let noise = low.contains("warning") || low.contains("0 errors") || low.contains("exited (") || low.contains("run failed") || low.contains("exited with code");
        let looks = low.contains("  error  ") || low.starts_with("error:") || low.starts_with("error ") || low.contains("assertionerror") || low.starts_with("fail ") || body.starts_with('\u{2717}') || body.starts_with('\u{00d7}');
        if looks && !noise {
            let short: String = body.chars().take(240).collect();
            let entry = match file {
                Some(f) => format!("{f} {short}"),
                None => short,
            };
            if !out.contains(&entry) {
                out.push(entry);
            }
            if out.len() >= max {
                break;
            }
        }
    }
    out
}

fn slug(name: &str) -> String {
    let s: String = name.to_lowercase().chars().map(|c| if c.is_ascii_alphanumeric() { c } else { '-' }).collect();
    let parts: Vec<&str> = s.split('-').filter(|p| !p.is_empty()).collect();
    if parts.is_empty() { "check".into() } else { parts.join("-") }
}

fn kind_label(kind: ProofKind) -> &'static str {
    match kind {
        ProofKind::Ui => "UI",
        ProofKind::Performance => "performance",
        ProofKind::BehaviourOrData => "behaviour or data",
        ProofKind::None => "none",
    }
}

impl PreparedProving {
    /// Run every Check in order (stopping at the first failure, the rest are skipped), then, if
    /// all passed, each Proof kind of the plan. Never fails: problems are in the report.
    pub fn execute(&self, emit: &mut dyn FnMut(Event)) -> ProvingReport {
        let _ = emit;
        let env = command_env(&self.config, self.card, &self.database);
        let mut run = ProvingRun {
            number: self.run,
            at: 0,
            phase: self.phase.clone(),
            checks: vec![],
            proofs: vec![],
            checklist: vec![],
            verdicts: vec![],
            review: None,
            passed: true,
            explanation: None,
            failure: None,
            superseded: false,
            held_for_review: false,
            commit: self.worktrees.head(&self.worktree).ok(),
            weakened: self.weakened(),
        };
        let mut why: Option<String> = None;
        let mut proved = vec![];
        let mut fails_on_base = None;
        let mut could_not_start = None;
        let mut timed_out = None;
        let mut environment_proof = false;
        let mut proof_notes = vec![];
        let unfinished = self.unfinished_work();
        // Checks and Proof run the project, so what it runs on has to be up first.
        let service_down = if unfinished.is_none() && (self.project_checks || !self.commands.is_empty()) {
            crate::services::bring_up(self.worktrees.as_ref(), &self.config, &self.repo).err().or_else(|| {
                self.setup.iter().find_map(|command| {
                    let command = crate::runs::expand(command, self.card, &self.database);
                    let failed = self.worktrees.run_command(&self.worktree, &command, &env).err()?;
                    Some(format!("Setup step `{command}` failed: {failed}."))
                })
            })
        } else {
            None
        };
        let not_run = if unfinished.is_some() {
            "Not run: the work is not committed."
        } else if service_down.is_some() {
            "Not run: a service this project needs is down."
        } else {
            "Not run: an earlier Check failed."
        };
        let no_service = service_down.is_some();
        why = why.or(unfinished).or(service_down);

        let project: Vec<(&str, &str)> = if self.project_checks {
            self.config.checks.iter().map(|c| (c.name.as_str(), c.command.as_str())).collect()
        } else {
            vec![]
        };
        let own = self.commands.iter().map(|c| (c.as_str(), c.as_str()));
        let checks: Vec<(&str, &str)> = project.into_iter().chain(own).collect();
        for (i, &(check_name, check_command)) in checks.iter().enumerate() {
            let command = expand(check_command, self.card, &self.database);
            if why.is_some() {
                run.checks.push(CheckResult {
                    name: check_name.to_string(),
                    command,
                    status: ResultStatus::Skipped,
                    log: String::new(),
                    log_tail: not_run.into(),
                });
                continue;
            }
            let mut start_error = false;
            let mut ran_out = false;
            let (success, output) = match self.worktrees.run_check(&self.worktree, &command, &env) {
                Ok(o) => (o.success, o.output),
                Err(EngineError::TimedOut(said)) => {
                    ran_out = true;
                    (false, said)
                }
                Err(e) => {
                    start_error = true;
                    (false, format!("The command could not be started: {e}"))
                }
            };
            let name = format!("checks/{:02}-{}.log", i + 1, slug(&check_name));
            let text = format!("$ {command}\n{output}\n[{}]\n", if success { "passed" } else { "failed" });
            let (log, stored) = match self.folder.write(&name, text.as_bytes()) {
                Ok(link) => (link, true),
                Err(e) => (String::new(), {
                    why = Some(format!("The log of Check \"{}\" could not be stored: {e}.", check_name));
                    false
                }),
            };
            let status = if success && stored { ResultStatus::Passed } else { ResultStatus::Failed };
            if !success && why.is_none() {
                if ran_out {
                    timed_out = Some(check_name.to_string());
                } else if start_error {
                    could_not_start = Some(check_name.to_string());
                } else if self.also_fails_on_base(i, &check_name, &command, &env) {
                    fails_on_base = Some(check_name.to_string());
                }
                let errors = error_lines(&output, 6);
                let found = if errors.is_empty() { String::new() } else { format!(" Errors in the output: {}.", errors.join(" | ")) };
                why = Some(format!(
                    "Check \"{}\" (`{command}`) failed. Last output: {}{found}",
                    check_name,
                    last_lines(&output, 5)
                ));
            }
            run.checks.push(CheckResult { name: check_name.to_string(), command, status, log, log_tail: tail(&text, LOG_TAIL_CHARS) });
        }

        if why.is_none() && self.project_checks {
            let (items, claimed, failure, notes) = self.prove_all(&env);
            proof_notes = notes;
            if failure.is_some() && items.iter().any(|i| i.failure == Some(FailureClass::Environment)) {
                // Only the machine's own failure ends the run as one; a wrong result alongside it still counts.
                environment_proof = !items.iter().any(|i| i.failure == Some(FailureClass::Wrong));
            }
            run.proofs = items;
            proved = claimed;
            why = failure;
        }
        let mut scorer_notes = proof_notes;
        let mut spend = vec![];
        let mut limited = None;
        let mut judge_note = None;
        let earlier_failed = why.is_some();
        let mut judge_could_not_run = false;
        if let Some(job) = &self.judge {
            if earlier_failed {
                judge_note = Some("Criteria judge skipped: an earlier step failed.".to_string());
            } else if proved.is_empty() {
                judge_note = Some("Criteria judge skipped: no criterion has evidence from this run.".to_string());
            } else {
                let mut judged = job.run(&proved);
                limited = limited.or(judged.limited);
                scorer_notes.extend(judged.notes);
                spend.push((crate::LedgerKind::Judge, judged.cost_usd, judged.turns));
                if let Some(failure) = judged.failure {
                    judge_could_not_run = true;
                    why = Some(failure);
                } else {
                    scorer_notes.extend(self.kept.on_verdicts(&mut judged.verdicts));
                    why = crate::judge::rejection_text(&judged.verdicts);
                    // The judge can only withhold: only what it says shows the criterion is proved.
                    proved.retain(|(n, _)| judged.verdicts.iter().any(|v| v.number == *n && v.verdict == crate::Verdict::Shows));
                    run.verdicts = judged.verdicts;
                }
            }
        }
        // A rejection is the judge's answer, not a step that failed: the checklist is still scored,
        // so a person's override of the rejections can pass the whole run.
        let checklist_blocked = earlier_failed || judge_could_not_run;
        if let Some(job) = &self.checklist {
            if checklist_blocked {
                run.checklist = crate::checklist::skipped(&job.items, "Not scored: an earlier step failed.");
            } else {
                let mut scored = job.run();
                limited = limited.or(scored.limited);
                scorer_notes.extend(self.kept.on_checklist(&mut scored.results));
                scorer_notes.extend(scored.notes);
                spend.push((crate::LedgerKind::Checklist, scored.cost_usd, scored.turns));
                let scoring = scored.failure.or_else(|| crate::checklist::failure_text(&scored.results));
                why = match (why, scoring) {
                    (Some(a), Some(b)) => Some(format!("{a} {b}")),
                    (a, b) => a.or(b),
                };
                run.checklist = scored.results;
            }
        }
        // A pass has to rest on something: a Check, a Proof or a checklist item that passed.
        let verified = run.checks.iter().map(|c| c.status).chain(run.proofs.iter().map(|p| p.status)).chain(run.checklist.iter().map(|c| c.status));
        // An item a person overrode counts too: they have said it is met.
        let accepted = run.checklist.iter().any(|c| c.overridden.is_some());
        let nothing_to_run = why.is_none() && !accepted && !verified.into_iter().any(|s| s == ResultStatus::Passed);
        if nothing_to_run {
            why = Some("Nothing verified this card: there is no Check, Proof or checklist item to run.".into());
        }
        // Last, and only on work that everything before it let through.
        let mut review_notes = vec![];
        let mut review_could_not_run = false;
        let mut held_for_review = false;
        run.review = Some(match &self.reviewer {
            None if self.capped.is_some() && why.is_none() => {
                let (suite, note) = self.run_suite(&env);
                review_notes.extend(note);
                let mut review = crate::review::not_run(crate::ReviewStatus::Off, self.no_review);
                if suite.result.status == ResultStatus::Failed {
                    if suite.could_not_start {
                        could_not_start = Some("End-to-end suite".to_string());
                    }
                    if suite.timed_out {
                        timed_out = Some("End-to-end suite".to_string());
                    }
                    why = Some(format!(
                        "The end-to-end suite failed: `{}`. Last output: {}",
                        suite.result.command,
                        last_lines(&suite.output, 5)
                    ));
                } else if self.capped == Some(true) {
                    held_for_review = true;
                    why = Some("The reviewer's last look did not pass, and it has used up [review] max_reviews, so nothing has cleared this work. Fix: read its findings on the card, then send the card to review to decide yourself, or raise max_reviews and run Proving again.".to_string());
                }
                review.e2e = Some(suite.result);
                review
            }
            None => crate::review::not_run(crate::ReviewStatus::Off, self.no_review),
            Some(_) if why.is_some() => crate::review::not_run(crate::ReviewStatus::Skipped, "An earlier step failed."),
            Some(job) => {
                let before: f64 = spend.iter().map(|(_, cost, _): &(crate::LedgerKind, f64, u32)| cost.max(0.0)).sum();
                let (suite, note) = self.run_suite(&env);
                review_notes.extend(note);
                // What this run itself stored: its Check logs and Proof. Never an earlier run's.
                let own = crate::ports::proof_link(self.card, self.run, "");
                let links = run.checks.iter().map(|c| &c.log).chain(run.proofs.iter().flat_map(|p| &p.files));
                let evidence: Vec<&str> = links.filter_map(|l| l.strip_prefix(&own)).collect();
                let done = job.run(before, suite, &evidence);
                limited = limited.or(done.limited);
                scorer_notes.extend(done.guard_notes);
                review_notes.extend(done.store_note);
                if let Some((cost, turns)) = done.spent {
                    spend.push((crate::LedgerKind::Review, cost, turns));
                }
                review_could_not_run = done.review.status == crate::ReviewStatus::NoVerdict;
                why = crate::review::failure_text(&done.review);
                let mut review = done.review;
                if review.status == crate::ReviewStatus::Failed {
                    review.held = proved.clone();
                }
                review
            }
        });
        run.held_for_review = held_for_review;
        if let Some(reason) = why {
            run.passed = false;
            run.explanation = Some(reason);
            run.failure = Some(if no_service || could_not_start.is_some() || timed_out.is_some() || environment_proof || nothing_to_run || judge_could_not_run || review_could_not_run { FailureClass::Environment } else { FailureClass::Wrong });
            proved.clear();
        }
        ProvingReport { run, proved, fails_on_base, could_not_start, timed_out, nothing_to_run, held_for_review, scorer_notes, spend, judge_note, review_notes, limited }
    }

    /// The project's end-to-end suite, run fresh for the reviewer. Its exit status alone decides
    /// whether it passed. Also returns a note when the log could not be stored.
    fn run_suite(&self, env: &CommandEnv) -> (crate::review::Suite, Option<String>) {
        let result = |command: String, status, log, log_tail| CheckResult { name: "End-to-end suite".into(), command, status, log, log_tail };
        let Some(command) = &self.config.review.e2e else {
            let why = "No end-to-end command is configured ([review] e2e in the Codebase file).".to_string();
            let result = result(String::new(), ResultStatus::Skipped, String::new(), why);
            return (crate::review::Suite { result, output: String::new(), could_not_start: false, timed_out: false }, None);
        };
        let command = expand(command, self.card, &self.database);
        let (success, output, could_not_start, timed_out) = match self.worktrees.run_check(&self.worktree, &command, env) {
            Ok(o) => (o.success, o.output, false, false),
            Err(EngineError::TimedOut(said)) => (false, said, false, true),
            Err(e) => (false, format!("The command could not be started: {e}"), true, false),
        };
        let text = format!("$ {command}\n{output}\n[{}]\n", if success { "passed" } else { "failed" });
        let (log, note) = match self.folder.write("review/e2e.log", text.as_bytes()) {
            Ok(link) => (link, None),
            Err(e) => (String::new(), Some(format!("The end-to-end suite's log could not be stored: {e}."))),
        };
        let status = if success { ResultStatus::Passed } else { ResultStatus::Failed };
        let result = result(command, status, log, tail(&text, LOG_TAIL_CHARS));
        (crate::review::Suite { result, output, could_not_start, timed_out }, note)
    }

    /// Why the card's work cannot be proved yet: Checks and Proof read the folder, but only
    /// commits are pushed, so everything must be committed.
    /// What the committed change did to its own tests. Without Git there is no patch to read.
    fn weakened(&self) -> Vec<String> {
        let test_paths = self.config.proof.behaviour.as_ref().map(|b| b.test_paths.clone()).unwrap_or_default();
        match self.worktrees.diff(&self.worktree, &self.config.repo.base_branch) {
            Ok(patch) => crate::weakened::weakened(&patch, &test_paths),
            Err(_) if self.worktrees.head(&self.worktree).is_err() => vec![],
            Err(e) => vec![format!("The change could not be read for weakened tests: {e}")],
        }
    }

    fn unfinished_work(&self) -> Option<String> {
        let state = match self.worktrees.branch_state(&self.worktree, &self.config.repo.base_branch) {
            Ok(s) => s,
            Err(e) => return Some(format!("The board could not read the card's branch: {e}.")),
        };
        if !state.uncommitted.is_empty() {
            let shown: Vec<&str> = state.uncommitted.iter().take(10).map(String::as_str).collect();
            let more = state.uncommitted.len() - shown.len();
            let more = if more > 0 { format!(" and {more} more") } else { String::new() };
            return Some(format!(
                "The work is not all committed, so the pull request would not carry it: {}{more}. Commit it, or remove what does not belong.",
                shown.join(", ")
            ));
        }
        (state.commits_ahead == 0).then(|| {
            format!(
                "{NO_COMMITS} {}, so there is nothing to deliver. Make the change and commit it. If the change is already on {0}, close the card.",
                self.config.repo.base_branch
            )
        })
    }

    /// Run the project's setup and then the failed Check on a clean checkout of the base
    /// branch. Only a Check that ran there and failed counts: if setup or the checkout fails,
    /// nothing is known and the card is retried as usual.
    fn also_fails_on_base(&self, index: usize, name: &str, command: &str, env: &CommandEnv) -> bool {
        let mut script: Vec<String> = self
            .config
            .worktree
            .setup
            .iter()
            .map(|c| format!("({})", expand(c, self.card, &self.database)))
            .collect();
        script.push(format!("echo {BASE_SETUP_OK}"));
        script.push(format!("({command})"));
        let base = &self.config.repo.base_branch;
        let Ok(out) = self.worktrees.run_on_clean_base(&self.worktree, base, &script.join(" && "), env) else {
            return false;
        };
        // Best effort: the log explains the verdict, it does not decide it.
        let _ = self.folder.write(&format!("checks/{:02}-{}.base.log", index + 1, slug(name)), out.output.as_bytes());
        !out.success && out.output.contains(BASE_SETUP_OK)
    }

    fn prove_all(&self, env: &CommandEnv) -> (Vec<ProofItem>, Vec<(u32, String)>, Option<String>, Vec<String>) {
        let changed = self
            .worktrees
            .changed_files(&self.worktree, &self.config.repo.base_branch)
            .unwrap_or_default();
        let ctx = ProofContext {
            card: self.card,
            run: self.run,
            worktree: &self.worktree,
            config: &self.config,
            env,
            database: &self.database,
            changed_files: &changed,
            criteria: &self.criteria,
            worktrees: self.worktrees.as_ref(),
            browser: self.browser.as_ref(),
            folder: &self.folder,
        };
        let mut items = vec![];
        let mut proved = vec![];
        let mut failure = None;
        let mut seen: Vec<ProofKind> = vec![];
        let mut unseen: Vec<u32> = vec![];
        for kind in self.kinds.iter().copied().filter(|k| *k != ProofKind::None) {
            if seen.contains(&kind) {
                continue;
            }
            seen.push(kind);
            let Some(runner) = self.runners.iter().find(|r| r.kind() == kind) else {
                items.push(ProofItem {
                    kind,
                    name: kind_label(kind).into(),
                    status: ResultStatus::Skipped,
                    summary: format!("No {} proof runner is installed yet, so nothing was captured.", kind_label(kind)),
                    files: vec![],
                    failure: None,
                });
                continue;
            };
            match runner.prove(&ctx) {
                Ok(outcome) => {
                    let failed = outcome.items.iter().find(|i| i.status == ResultStatus::Failed);
                    if let Some(f) = failed {
                        failure.get_or_insert_with(|| format!("{} proof failed: {}", kind_label(kind), f.summary));
                    } else {
                        for c in self.criteria.iter().filter(|c| c.proof == kind) {
                            // A screenshot shows only the criterion whose page it is of.
                            let shot = crate::proof_ui::shot_of(c, &self.config.proof.screenshot);
                            let hit = match kind {
                                ProofKind::Ui => outcome.evidence.iter().find(|(name, _)| shot.is_some() && *name == shot),
                                _ => outcome.evidence.first(),
                            };
                            if let Some((_, link)) = hit {
                                proved.push((c.number, link.clone()));
                            } else if kind == ProofKind::Ui && shot.is_none() {
                                unseen.push(c.number);
                            }
                        }
                    }
                    items.extend(outcome.items);
                }
                Err(e) => {
                    let class = if e.gave_no_result() { FailureClass::Environment } else { FailureClass::Wrong };
                    let summary = e.to_string();
                    failure.get_or_insert_with(|| format!("{} proof could not run: {summary}", kind_label(kind)));
                    items.push(ProofItem {
                        kind,
                        name: kind_label(kind).into(),
                        status: ResultStatus::Failed,
                        summary,
                        files: vec![],
                        failure: Some(class),
                    });
                }
            }
        }
        let notes = match unseen.is_empty() {
            true => vec![],
            false => vec![format!(
                "The plan names no page for criteria {}, so no screenshot shows them. Judge them yourself, or plan again so each names the page to open.",
                numbers(&unseen)
            )],
        };
        (items, proved, failure, notes)
    }
}

/// What a checks phase switches on.
struct PhaseAsks {
    /// Run the project's `[[checks]]` and the plan's Proof.
    project_checks: bool,
    /// The scoring job for its written checklist, if it has one.
    checklist: Option<ChecklistJob>,
    judges: bool,
    reviews: bool,
}

/// What a read-only Proving agent may see of the environment: never the board's GitHub login.
fn agent_allowed_env(config: &ProjectConfig) -> Vec<String> {
    config.agent.allowed_env.iter().filter(|n| !crate::pr::BOARD_GH_ENV.contains(&n.as_str())).cloned().collect()
}

fn agent_env(card: CardId) -> Vec<(String, String)> {
    let mut env = card_env(card, &database_name(card));
    env.push(("GH_CONFIG_DIR".into(), crate::pr::AGENT_GH_CONFIG_DIR.into()));
    env
}

fn number_of_next_run(state: &BoardState, card: CardId) -> u32 {
    state.proving.get(&card).map(|r| r.runs.len() as u32).unwrap_or(0) + 1
}

/// The card's criteria that are not proved or not applicable (pending or unproved), by number.
pub(crate) fn unproved_criteria(state: &BoardState, card: CardId) -> Vec<u32> {
    let body = state.github.issues.get(&card).map(|m| m.body.as_str()).unwrap_or("");
    let total = crate::engine::parse_criteria(body).len() as u32;
    (1..=total)
        .filter(|n| {
            let s = state.criteria.get(&card).and_then(|c| c.get(n)).map(|p| p.state).unwrap_or_default();
            matches!(s, CriterionState::Pending | CriterionState::Unproved)
        })
        .collect()
}

fn numbers(list: &[u32]) -> String {
    list.iter().map(u32::to_string).collect::<Vec<_>>().join(", ")
}

impl Engine {
    /// Make a Proof kind available. A runner for a kind already registered replaces it.
    pub fn register_proof_runner(&mut self, runner: Arc<dyn ProofRunner>) {
        self.proof_runners.retain(|r| r.kind() != runner.kind());
        self.proof_runners.push(runner);
    }

    /// A stored proof file (a check log, a screenshot, a metrics file) by card, run and name.
    pub fn proof_file(&self, card: CardId, run: u32, name: &str) -> Result<Option<Vec<u8>>, EngineError> {
        self.ports.proof.read(card, run, name)
    }

    /// Check a Proving run can start and mark the card running. Saves state.
    pub(crate) fn prepare_proving(&mut self, card: CardId, repo: &str) -> Result<PreparedProving, EngineError> {
        let repo = &self.card_folder(card, repo);
        if self.state.work_paused(card) {
            return Err(EngineError::Invalid("this card is paused in its Spec, so nothing new starts on it. Fix: let it go on from the Spec page.".into()));
        }
        let invalid = EngineError::Invalid;
        let found = self
            .state
            .cards
            .iter()
            .find(|c| c.id == card)
            .ok_or_else(|| invalid(format!("card #{card} is not on the board")))?;
        if self.state.stage_of(found) != Stage::Prove {
            return Err(invalid(format!(
                "card #{card} must be in a checks phase to run its Checks. Fix: move it there first (the agent does this when the build is done)."
            )));
        }
        if found.status == Status::Running {
            return Err(invalid(format!("card #{card} is already running")));
        }
        let worktree = self
            .state
            .runs
            .get(&card)
            .and_then(|r| r.worktree.clone())
            .ok_or_else(|| {
                invalid(format!("card #{card} has no worktree to prove in. Fix: run the build first; teardown happens after review."))
            })?;
        let phase = found.phase.to_string();
        let config = self.card_config(card, repo)?;
        let PhaseAsks { project_checks, checklist, judges, reviews } = self.phase_asks(card, repo, &config, &worktree)?;
        let next_run = number_of_next_run(&self.state, card);
        let judge = judges.then(|| self.judge_job(card, repo, next_run, &config, &worktree));
        // A folder without Git has no diff, so a reviewer there could only stop every card.
        let no_diff = reviews && self.is_card_folder_project(repo);
        // Each Proving run asks the reviewer again; a card kept on rework would be reviewed for ever.
        let looked = self.state.proving.get(&card).map_or(0, |p| p.runs.iter().filter(|r| r.review.as_ref().is_some_and(|v| v.status != crate::ReviewStatus::Off && v.status != crate::ReviewStatus::Skipped)).count() as u32);
        let used_up = reviews && !no_diff && looked >= config.review.max_reviews();
        let capped = used_up.then(|| {
            let last = self.state.proving.get(&card).and_then(|p| {
                p.runs.iter().rev().filter_map(|r| r.review.as_ref()).find(|v| v.status != crate::ReviewStatus::Off && v.status != crate::ReviewStatus::Skipped)
            });
            last.is_some_and(|v| v.status != crate::ReviewStatus::Passed && v.overridden.is_none())
        });
        let reviewer = (reviews && !no_diff && !used_up).then(|| self.review_job(card, repo, next_run, &config, &worktree));
        let no_review = if no_diff {
            "This project is not a Git repository, so there is no change to read."
        } else if used_up {
            "The reviewer has already looked at this card the most times the project file allows ([review] max_reviews). You review it at the gate."
        } else {
            "Review is off for this phase."
        };
        // Without a reviewer an override passes its run at once, so a later run judges afresh.
        let kept = if reviewer.is_some() { Kept::of(&self.state, card) } else { Kept::default() };
        let commands = self.approved_phase_commands(card, repo)?;
        // Checks and Proof spend nothing at Claude, so only a phase that uses an agent waits.
        if judge.is_some() || checklist.is_some() || reviewer.is_some() {
            self.hold_if_paused(card, repo, crate::HeldKind::Proving)?;
        }
        let plan = self.state.plans.get(&card).filter(|p| p.state == crate::PlanState::Approved);
        let kinds = plan.map(|p| p.proof_kinds.clone()).unwrap_or_default();
        let criteria = plan.map(|p| p.criteria.clone()).unwrap_or_default();

        let mut next = self.state.clone();
        let number = next.proving.entry(card).or_default().runs.len() as u32 + 1;
        {
            let record = next.proving.entry(card).or_default();
            // A rerun on a stopped card is the founder's call to try again: start the count over.
            if record.stopped.take().is_some() {
                record.retries_used = 0;
                next.return_counts.remove(&card);
            }
        }
        if let Some(c) = next.cards.iter_mut().find(|c| c.id == card) {
            c.status = Status::Running;
        }
        // Criteria are proved per run: what an earlier run proved is not carried over.
        // Held from the start: a review that is cut off leaves no run behind to say it failed.
        if reviewer.is_some() {
            next.unchecked.insert(card);
            next.reviews.entry(card).or_default().insert(phase.clone(), false);
        }
        if next.criteria.remove(&card).is_some_and(|c| !c.is_empty()) {
            self.record(&mut next, card, TimelineKind::CriterionUpdated, format!("Criteria reset for Proving run {number}"));
        }
        self.record(&mut next, card, TimelineKind::ProvingStarted, format!("Proving run {number} started"));
        self.commit(next)?;

        let spec = self.state.spec_runs.contains_key(&card) && !self.is_card_folder_project(repo);
        let setup = if spec { config.worktree.setup.clone() } else { vec![] };
        Ok(PreparedProving {
            setup,
            card,
            run: number,
            phase,
            changes: self.state.work_changes.get(&card).copied().unwrap_or(0),
            repo: repo.to_string(),
            worktree,
            database: database_name(card),
            config,
            kinds,
            criteria,
            runners: self.proof_runners.clone(),
            worktrees: self.ports.worktrees.clone(),
            browser: self.ports.browser.clone(),
            folder: RunFolder::new(self.ports.proof.clone(), card, number),
            store: self.ports.proof.clone(),
            project_checks,
            checklist,
            judge,
            reviewer,
            no_review,
            kept,
            capped,
            commands,
        })
    }

    /// What the card's checks phase asks for beyond a pass.
    fn phase_asks(
        &self,
        card: CardId,
        repo: &str,
        config: &ProjectConfig,
        worktree: &str,
    ) -> Result<PhaseAsks, EngineError> {
        let blueprint = self.card_blueprint(card, repo)?;
        let here = self.state.cards.iter().find(|c| c.id == card).and_then(|c| blueprint.phase(c.phase.as_str()));
        let Some(phase) = here.filter(|p| p.step == crate::blueprint::StepType::Checks) else {
            return Ok(PhaseAsks { project_checks: true, checklist: None, judges: false, reviews: false });
        };
        // A Card keeps the version it started with, so the switch comes from its pinned Blueprint.
        let pinned = self
            .state
            .placements
            .get(&card)
            .and_then(|p| p.pinned.as_ref())
            .and_then(|w| w.phase(phase.name.as_str()))
            .unwrap_or(phase);
        let (judges, reviews) = (pinned.judge_criteria, pinned.review);
        let Some(source) = phase.checklist.as_deref() else {
            return Ok(PhaseAsks { project_checks: true, checklist: None, judges, reviews });
        };
        // A single line may name a file in the project; anything else is the checklist itself.
        let named = if source.trim().lines().count() == 1 { self.ports.repo.read(repo, source.trim())? } else { None };
        let items = crate::checklist::parse_items(named.as_deref().unwrap_or(source));
        if items.is_empty() {
            return Ok(PhaseAsks { project_checks: phase.project_checks, checklist: None, judges, reviews });
        }
        let title = self.state.cards.iter().find(|c| c.id == card).map(|c| c.title.as_str()).unwrap_or("");
        let body = self.state.github.issues.get(&card).map(|m| m.body.as_str()).unwrap_or("");
        let gates = self.state.gates.get(&card).cloned().unwrap_or_default();
        let request = RunRequest {
            card,
            prompt: crate::checklist::prompt(card, title, body, &items),
            cwd: worktree.to_string(),
            resume_session: None,
            model: Some(config.review.model().to_string()),
            effort: Some(config.review.effort()),
            max_turns: config.limits.max_turns_per_card,
            max_budget_usd: config.limits.cost_usd_per_card,
            use_api_key: config.agent.api_key_switch,
            allowed_env: agent_allowed_env(config),
            env: agent_env(card),
            gate: crate::gates::GatePolicy { read_only: true, ..crate::runs::gate_policy(card, self.state.branch_of(card), config, &gates) },
            tools: vec![],
            sandbox: false,
            lean: true,
            setup: vec![],
        };
        let checklist = Some(ChecklistJob { items, request, agent: self.ports.agent.clone() });
        Ok(PhaseAsks { project_checks: phase.project_checks, checklist, judges, reviews })
    }

    /// The reviewer's job: a fresh read-only session in the card's worktree that resumes nothing.
    /// It is given what was asked and what was changed, never the build session, the plan's
    /// summary or the builder's report.
    fn review_job(&self, card: CardId, repo: &str, run: u32, config: &ProjectConfig, worktree: &str) -> ReviewJob {
        ReviewJob {
            card,
            run,
            title: self.state.cards.iter().find(|c| c.id == card).map(|c| c.title.clone()).unwrap_or_default(),
            body: self.state.github.issues.get(&card).map(|m| m.body.clone()).unwrap_or_default(),
            plan: crate::review::plan_text(self.state.plans.get(&card), config.proof.behaviour.is_some()),
            earlier: self.earlier_findings(card),
            settled: self.settled_by_founder(card),
            base_branch: config.repo.base_branch.clone(),
            test_paths: config.proof.behaviour.as_ref().map(|b| b.test_paths.clone()).unwrap_or_default(),
            team: self.state.source_context_text(card),
            request: self.read_only_request(card, config, worktree),
            rubric: self.rubric_for(crate::rubrics::RubricKind::Reviewer, Some(card), repo),
            agent: self.ports.agent.clone(),
            worktrees: self.ports.worktrees.clone(),
            store: self.ports.proof.clone(),
        }
    }

    /// What reviews of this card have sent it back for, oldest first, each said once.
    fn earlier_findings(&self, card: CardId) -> Vec<String> {
        let mut out: Vec<String> = vec![];
        let runs = self.state.proving.get(&card).into_iter().flat_map(|p| &p.runs);
        for f in runs.filter_map(|r| r.review.as_ref()).flat_map(|v| &v.findings).filter(|f| !f.note) {
            let line = format!("{}: {}", f.location.trim(), f.happened.trim());
            if !out.contains(&line) {
                out.push(line);
            }
        }
        out
    }

    /// The overrides a person made on this card's runs, with the note they wrote.
    fn settled_by_founder(&self, card: CardId) -> Vec<String> {
        let mut out = vec![];
        for run in self.state.proving.get(&card).into_iter().flat_map(|p| &p.runs) {
            for v in &run.verdicts {
                if let Some(o) = &v.overridden {
                    out.push(format!("Criterion \"{}\": {}", v.criterion, o.note));
                }
            }
            if let Some(o) = run.review.as_ref().and_then(|r| r.overridden.as_ref()) {
                out.push(format!("The review of run {}: {}", run.number, o.note));
            }
        }
        out
    }

    /// The request of a read-only Proving agent: a new session, with what is left of the card's
    /// cost cap and no prompt yet.
    pub(crate) fn read_only_request(&self, card: CardId, config: &ProjectConfig, worktree: &str) -> RunRequest {
        let gates = self.state.gates.get(&card).cloned().unwrap_or_default();
        let spent = self.state.runs.get(&card).map(|r| r.cost_usd + r.side_cost_usd).unwrap_or(0.0);
        RunRequest {
            card,
            prompt: String::new(),
            cwd: worktree.to_string(),
            resume_session: None,
            model: Some(config.review.model().to_string()),
            effort: Some(config.review.effort()),
            max_turns: config.limits.max_turns_per_card,
            max_budget_usd: config.limits.cost_usd_per_card.map(|c| (c - spent).max(0.0)),
            use_api_key: config.agent.api_key_switch,
            allowed_env: agent_allowed_env(config),
            env: agent_env(card),
            gate: crate::gates::GatePolicy {
                read_only: true,
                read_within: Some(worktree.to_string()),
                ..crate::runs::gate_policy(card, self.state.branch_of(card), config, &gates)
            },
            tools: vec![],
            sandbox: false,
            lean: true,
            setup: vec![],
        }
    }

    /// The criteria judge's job: a fresh read-only session in the card's worktree that resumes
    /// nothing. Its prompt is built once Proof has said which criteria it claimed.
    fn judge_job(&self, card: CardId, repo: &str, run: u32, config: &ProjectConfig, worktree: &str) -> JudgeJob {
        let title = self.state.cards.iter().find(|c| c.id == card).map(|c| c.title.clone()).unwrap_or_default();
        let body = self.state.github.issues.get(&card).map(|m| m.body.clone()).unwrap_or_default();
        let request = self.read_only_request(card, config, worktree);
        JudgeJob {
            card,
            run,
            criteria: crate::engine::parse_criteria(&body),
            title,
            body,
            request,
            rubric: self.rubric_for(crate::rubrics::RubricKind::Judge, Some(card), repo),
            agent: self.ports.agent.clone(),
            store: self.ports.proof.clone(),
        }
    }

    /// The usage limit stopped one of the run's agents. Nothing was found wrong, so there is no
    /// result to record and no retry to spend: the whole run goes again after the reset.
    fn proving_interrupted(
        &mut self,
        prepared: &PreparedProving,
        report: ProvingReport,
        limit: crate::ports::UsageLimit,
    ) -> Result<Vec<Event>, EngineError> {
        let card = prepared.card;
        let mut next = self.state.clone();
        for (kind, cost, turns) in &report.spend {
            self.ledger_push(&mut next, card, *kind, *cost, *turns);
            next.runs.entry(card).or_default().side_cost_usd += cost.max(0.0);
        }
        for note in report.scorer_notes.iter().chain(&report.review_notes) {
            self.record(&mut next, card, TimelineKind::ProofRecorded, note.clone());
        }
        let paused = self.pause_for_usage(&mut next, limit);
        self.hold_work(&mut next, card, &prepared.repo, crate::HeldKind::Proving);
        let text = format!(
            "Claude's usage limit stopped Proving run {} before its reviewing agents finished. No retry was spent. It runs again by itself when the limit resets.",
            report.run.number
        );
        self.record(&mut next, card, TimelineKind::UsageLimit, text);
        self.commit(next)?;
        Ok(paused.into_iter().collect())
    }

    /// Record a Proving run. A pass leaves the card in Proving for the founder; a failure sends
    /// it back to Building until the retry limit is used up, then stops it as Needs you.
    pub(crate) fn finish_proving(
        &mut self,
        prepared: &PreparedProving,
        report: ProvingReport,
    ) -> Result<Vec<Event>, EngineError> {
        let card = prepared.card;
        if let Some(limit) = report.limited {
            return self.proving_interrupted(prepared, report, limit);
        }
        let now = self.ports.clock.now_unix();
        let mut run = report.run;
        run.at = now;
        let mut events = vec![];
        let mut next = self.state.clone();
        // Whatever it found was found on something else: it cannot count as a pass.
        let changed = next.work_changes.get(&card).copied().unwrap_or(0) != prepared.changes;
        if changed {
            run.superseded = true;
            if run.passed {
                run.passed = false;
                run.explanation = Some("The card's work changed while Proving ran, so this pass does not count. Fix: run Proving again.".into());
            }
        }
        let back_to = next.cards.iter().find(|c| c.id == card).and_then(|c| next.back_dest(c)).map(|d| d.phase.to_string());
        let back_name = back_to.clone().unwrap_or_else(|| "the build phase".into());

        for c in &run.checks {
            let text = match c.status {
                ResultStatus::Passed => format!("Check \"{}\" passed", c.name),
                ResultStatus::Failed => format!("Check \"{}\" failed", c.name),
                ResultStatus::Skipped => format!("Check \"{}\" was not run", c.name),
            };
            self.record(&mut next, card, TimelineKind::CheckFinished, text);
        }
        for p in &run.proofs {
            self.record(&mut next, card, TimelineKind::ProofRecorded, format!("{}: {}", p.name, p.summary));
        }
        for c in &run.checklist {
            let text = match c.status {
                ResultStatus::Passed => format!("Checklist item {} \"{}\" passed: {}", c.number, c.item, c.reason),
                ResultStatus::Failed => format!("Checklist item {} \"{}\" failed: {}", c.number, c.item, c.reason),
                ResultStatus::Skipped => format!("Checklist item {} \"{}\" was not scored", c.number, c.item),
            };
            self.record(&mut next, card, TimelineKind::CheckFinished, text);
        }
        for v in &run.verdicts {
            let text = match v.verdict {
                crate::Verdict::Shows => format!("Criteria judge: criterion {} is shown: {}", v.number, v.reason),
                crate::Verdict::DoesNotShow => format!("Criteria judge: criterion {} is not shown: {}", v.number, v.reason),
                crate::Verdict::CannotTell => format!("Criteria judge: cannot tell for criterion {}: {}", v.number, v.reason),
            };
            self.record(&mut next, card, TimelineKind::CheckFinished, text);
        }
        if let Some(note) = &report.judge_note {
            self.record(&mut next, card, TimelineKind::CheckFinished, note.clone());
        }
        if let Some(review) = &run.review {
            for line in crate::review::timeline_lines(review) {
                self.record(&mut next, card, TimelineKind::CheckFinished, line);
            }
        }
        for note in report.scorer_notes.iter().chain(&report.review_notes) {
            self.record(&mut next, card, TimelineKind::ProofRecorded, note.clone());
        }
        for (kind, cost, turns) in &report.spend {
            self.ledger_push(&mut next, card, *kind, *cost, *turns);
            next.runs.entry(card).or_default().side_cost_usd += cost.max(0.0);
        }
        let mut proof_note = None;
        if run.passed {
            let body = next.github.issues.get(&card).map(|m| m.body.clone()).unwrap_or_default();
            let total = crate::engine::parse_criteria(&body).len() as u32;
            for (number, link) in &report.proved {
                if *number >= 1 && *number <= total {
                    next.criteria
                        .entry(card)
                        .or_default()
                        .insert(*number, CriterionProgress { state: CriterionState::Proved, evidence: Some(link.clone()) });
                    self.record(&mut next, card, TimelineKind::CriterionUpdated, format!("Criterion {number} marked proved ({link})"));
                } else {
                    proof_note = Some(format!("A proof named criterion {number}, which does not exist on this card."));
                }
            }
        }

        let retries = prepared.config.limits.retries;
        let mut lines: Vec<(TimelineKind, String)> = vec![];
        let mut card_status = Status::Idle;
        let mut sent_back = false;
        let at_limit = next.cards.iter().find(|c| c.id == card).and_then(|c| {
            let back = next.back_dest(c)?;
            self.return_limit_refusal(&next, c, &back, retries)
        });
        {
            let record = next.proving.entry(card).or_default();
            record.runs.push(run.clone());
            if run.passed {
                record.retries_used = 0;
                record.feedback = None;
                record.stopped = None;
                lines.push((
                    TimelineKind::ProvingPassed,
                    format!(
                        "Proving run {} passed: {} Check(s), {} Proof item(s)",
                        run.number,
                        run.checks.len(),
                        run.proofs.len()
                    ),
                ));
            } else {
                let why = run.explanation.clone().unwrap_or_default();
                lines.push((TimelineKind::ProvingFailed, format!("Proving run {} failed: {why}", run.number)));
                if changed {
                    record.feedback = None;
                } else if report.nothing_to_run {
                    card_status = Status::NeedsYou;
                    let stopped = format!(
                        "Stopped without a retry: {why} Fix: add a [[checks]] entry to the Codebase file, then run Proving again."
                    );
                    record.stopped = Some(stopped.clone());
                    record.feedback = None;
                    lines.push((TimelineKind::ProvingFailed, stopped));
                } else if let Some(check) = &report.timed_out {
                    card_status = Status::NeedsYou;
                    let stopped = format!(
                        "Timed out, no retry spent: {check} did not finish, so the work was neither passed nor failed. {why} Then run Proving again."
                    );
                    record.stopped = Some(stopped.clone());
                    record.feedback = None;
                    lines.push((TimelineKind::EnvironmentProblem, stopped));
                } else if let Some(check) = &report.could_not_start {
                    card_status = Status::NeedsYou;
                    let stopped = format!(
                        "Environment problem, no retry spent: Check \"{check}\" could not start, so rebuilding this card cannot fix it. Fix: make sure the program it runs is installed and on the PATH, then run Proving again. Last failure: {why}"
                    );
                    record.stopped = Some(stopped.clone());
                    record.feedback = None;
                    lines.push((TimelineKind::EnvironmentProblem, stopped));
                } else if run.failure == Some(FailureClass::Environment) {
                    card_status = Status::NeedsYou;
                    let stopped = format!(
                        "Environment problem, no retry spent: rebuilding this card cannot fix it, so it waits for you. {why} Then run Proving again."
                    );
                    record.stopped = Some(stopped.clone());
                    record.feedback = None;
                    lines.push((TimelineKind::EnvironmentProblem, stopped));
                } else if let Some(check) = &report.fails_on_base {
                    let base = &prepared.config.repo.base_branch;
                    card_status = Status::NeedsYou;
                    let stopped = format!(
                        "Stopped without a retry: Check \"{check}\" fails on {base} too, so rebuilding this card is unlikely to fix it. Fix: repair it on {base}, merge {base} into this card's branch, then run Proving again. If this card is meant to fix that Check, move it back to {back_name}."
                    );
                    record.stopped = Some(stopped.clone());
                    record.feedback = None;
                    lines.push((TimelineKind::ProvingFailed, stopped));
                } else if why.starts_with(NO_COMMITS) {
                    // The Worker finished and left nothing: another build cannot add what is not
                    // there, and the change may already be on the base branch. A person decides.
                    card_status = Status::NeedsYou;
                    let stopped = format!("Stopped without a retry: {why}");
                    record.stopped = Some(stopped.clone());
                    record.feedback = None;
                    lines.push((TimelineKind::ProvingFailed, stopped));
                } else if let Some(limit) = at_limit.filter(|_| record.retries_used < retries) {
                    card_status = Status::NeedsYou;
                    let stopped = format!("{limit} Last failure: {why}");
                    record.stopped = Some(stopped.clone());
                    record.feedback = None;
                    lines.push((TimelineKind::ProvingFailed, stopped));
                } else if report.held_for_review {
                    card_status = Status::NeedsYou;
                    let stopped = format!("Stopped without a retry: {why}");
                    record.stopped = Some(stopped.clone());
                    record.feedback = None;
                    lines.push((TimelineKind::ProvingFailed, stopped));
                } else if record.retries_used < retries && back_to.is_some() {
                    record.retries_used += 1;
                    record.feedback = Some(format!(
                        "Proving run {} failed, so the card came back to {back_name}. Fix this, then it is proved again: {why}",
                        run.number
                    ));
                    sent_back = true;
                    lines.push((
                        TimelineKind::SentBack,
                        format!("Sent back to {back_name} (retry {} of {retries})", record.retries_used),
                    ));
                } else {
                    card_status = Status::NeedsYou;
                    let stopped = format!(
                        "Stopped: Proving failed {} time(s) and the retry limit is {retries}. Last failure: {why} Fix: read the log on this card, then move it back to {back_name}, raise the retry limit in the Codebase file, or run Proving again.",
                        record.runs.len()
                    );
                    record.stopped = Some(stopped.clone());
                    record.feedback = None;
                    lines.push((TimelineKind::ProvingFailed, stopped));
                }
            }
        }
        for (kind, text) in lines {
            self.record(&mut next, card, kind, text);
        }
        if !run.passed {
            // What Proving found out about the Project holds the next Card that needs the same item.
            let why = run.explanation.clone().unwrap_or_default();
            let service = why.split("service \"").nth(1).and_then(|r| r.split('"').next()).map(|n| format!("Service {n}"));
            let learned = if let Some(check) = &report.could_not_start {
                Some((format!("Check {check}"), FailureClass::Environment))
            } else if run.failure == Some(FailureClass::Environment) {
                service.or_else(|| why.contains("Setup step").then(|| "Setup".to_string())).map(|i| (i, FailureClass::Environment))
            } else {
                report.fails_on_base.as_ref().map(|check| (format!("Check {check}"), FailureClass::Wrong))
            };
            if let Some((item, class)) = learned {
                self.learn_from_proving(&mut next, &prepared.repo, &item, &why, class);
            }
        }
        if let Some(note) = proof_note {
            self.record(&mut next, card, TimelineKind::ProofRecorded, note);
        }
        let from = next.cards.iter().find(|c| c.id == card).map(|c| c.phase.clone()).unwrap_or_else(Phase::inbox);
        let back = if sent_back { next.cards.iter().find(|c| c.id == card).and_then(|c| next.back_dest(c)) } else { None };
        if let Some(back) = &back {
            if let Some(c) = next.cards.iter().find(|c| c.id == card).cloned() {
                next.count_return(&c, back);
            }
            next.put_card(card, back);
        }
        if let Some(c) = next.cards.iter_mut().find(|c| c.id == card) {
            c.status = card_status;
        }
        if let Some(back) = back {
            self.record(
                &mut next,
                card,
                TimelineKind::Moved { from: from.clone(), to: back.phase.clone(), by: Mover::Agent },
                format!("Moved from {from} to {}", back.phase),
            );
            events.push(Event::CardMoved { card, from, to: back.phase, by: Mover::Agent });
        }

        if run.passed {
            next.orchestrator.restarts.remove(&card);
            next.unchecked.remove(&card);
            next.clear_review(card, &run.phase);
        } else if prepared.reviewer.is_some() || prepared.capped.is_some() {
            // A review that failed or never ran leaves the card unchecked, whatever passed before.
            next.unchecked.insert(card);
        }
        let mut sent_on = false;
        if next.runs.get(&card).is_some_and(|r| r.brief.is_some()) {
            // With no GitHub there is no pull request to hold back: reaching Review publishes
            // nothing, and the merge stays the founder's.
            if run.passed && next.orchestrator.enabled {
                if let Some(event) = self.send_proved_local_card(&mut next, card) {
                    events.push(event);
                    sent_on = true;
                }
            }
            // Where the project file does not let the Orchestrator open the pull request, a pass
            // ends here: the card waits as ready to send to review, and that is the founder's call.
            let to_gate = next.cards.iter().find(|c| c.id == card).is_some_and(|c| {
                next.next_dest(c).is_some_and(|to| {
                    to.phase.is_done() || next.flow_of(c).and_then(|f| f.phase(to.phase.as_str())).is_some_and(|p| p.step == crate::blueprint::StepType::Approval)
                })
            });
            // A next phase that is not a gate is the Orchestrator's to move on (take_path).
            let may_open_pr = self.orchestrator_permissions(&prepared.repo).open_pull_request;
            if run.passed && !sent_on && next.orchestrator.enabled && to_gate && !may_open_pr {
                let open = unproved_criteria(&next, card);
                let text = if open.is_empty() {
                    "Proving passed and every criterion is proved: ready to send to review. The project file does not let the Orchestrator open the pull request, so sending it is your call.".to_string()
                } else {
                    format!(
                        "Proving passed, but criteria {} are not proved: ready to send to review with your approval of those. The project file does not let the Orchestrator open the pull request, so sending it is your call.",
                        open.iter().map(u32::to_string).collect::<Vec<_>>().join(", ")
                    )
                };
                if let Some(c) = next.cards.iter_mut().find(|c| c.id == card) {
                    c.status = Status::NeedsYou;
                }
                self.record(&mut next, card, TimelineKind::Decision, text);
            }
            // By the rules a failure is already on its way back to the Worker, and a pass is news
            // only where the Orchestrator may open the pull request.
            if !self.routine_by_rules() || (run.passed && may_open_pr) {
                self.wake_for(&mut next, format!("Card #{card}: Proving finished."), false);
            }
        }
        if run.passed && !sent_on {
            events.extend(self.leave_finished_phase(&mut next, card));
        }
        // The original record of the run, next to its logs. Best effort: the board state is
        // the source for the card page.
        let summary = serde_json::to_vec_pretty(&run).unwrap_or_default();
        if let Err(e) = prepared.store.write(card, run.number, "run.json", &summary) {
            self.record(&mut next, card, TimelineKind::ProofRecorded, format!("The run summary could not be stored: {e}"));
        }
        events.insert(0, Event::ProvingEnded { card, run: run.number, passed: run.passed, explanation: run.explanation.clone() });
        self.commit(next)?;
        events.extend(self.notices());
        Ok(events)
    }

    /// Move a local Card with every criterion proved on to its approval phase, when that is the
    /// only way forward and nothing holds it. Anything else is left to the founder.
    fn send_proved_local_card(&self, next: &mut BoardState, card: CardId) -> Option<Event> {
        let found = next.cards.iter().find(|c| c.id == card)?.clone();
        if next.github.repo.is_some() || !crate::sync::is_local(next, &found) || !unproved_criteria(next, card).is_empty() {
            return None;
        }
        if Self::group_of(next, card).len() > 1 {
            return None;
        }
        let to = next.next_dest(&found)?;
        let approval = next.flow_of(&found)?.phase(to.phase.as_str())?.step == crate::blueprint::StepType::Approval;
        if !approval || next.has_choice(&found) || self.unchecked_refusal(next, &found, &to).is_some() {
            return None;
        }
        if self.hold_for_question(next, card) {
            return None;
        }
        let from = found.phase.clone();
        next.put_card(card, &to);
        if let Some(c) = next.cards.iter_mut().find(|c| c.id == card) {
            c.status = Status::Idle;
        }
        self.record(
            next,
            card,
            TimelineKind::Moved { from: from.clone(), to: to.phase.clone(), by: Mover::Agent },
            format!("Moved from {from} to {}: every criterion is proved and there is no GitHub repo, so merging it is the next step.", to.phase),
        );
        Some(Event::CardMoved { card, from, to: to.phase, by: Mover::Agent })
    }

    /// All three steps in one go, for `Command::RunProving`.
    pub(crate) fn proving_blocking(
        &mut self,
        card: CardId,
        repo: &str,
        emit: &mut dyn FnMut(&Event),
    ) -> Result<Vec<Event>, EngineError> {
        let prepared = self.prepare_proving(card, repo)?;
        self.drive(crate::job::Job::new(prepared, repo), false, emit)
    }

    /// The founder sends a Proving card to Review. Pending or unproved criteria need the
    /// explicit approval, which is recorded for the pull request to list.
    pub(crate) fn send_to_review(
        &self,
        next: &mut BoardState,
        card: CardId,
        approve_unproved: bool,
    ) -> Result<Vec<Event>, EngineError> {
        let found = next.cards.iter().find(|c| c.id == card).cloned();
        let phase = found.as_ref().map(|c| (next.stage_of(c), c.status));
        match phase {
            None => return Err(EngineError::Invalid(format!("card #{card} is not on the board"))),
            Some((p, _)) if !matches!(p, Stage::Prove | Stage::Build) => {
                return Err(EngineError::Invalid(format!("card #{card} is not in a checks or build phase, so there is nothing to send to review")));
            }
            Some((_, Status::Running)) => {
                return Err(EngineError::Invalid(format!("card #{card} is being proved right now. Fix: wait for the run to end.")));
            }
            _ => {}
        }
        let from = found.as_ref().map(|c| c.phase.clone()).unwrap_or_else(Phase::inbox);
        let found = found.expect("the card was found above");
        // With a choice of paths, sending to review is the founder picking the one to the approval.
        let Some(to) = next.review_dest(&found) else {
            return Err(EngineError::Invalid(format!("card #{card} is not in the phase before an approval, so there is nothing to send to review")));
        };
        // A run held only by the reviewer cap is the founder's to decide; nothing else skips this.
        let held = next.proving.get(&card).and_then(|p| p.runs.last()).filter(|r| r.held_for_review && !r.superseded).map(|r| r.phase.clone());
        if let Some(reason) = self.unchecked_refusal(next, &found, &to).filter(|_| held.is_none()) {
            self.record(
                next,
                card,
                TimelineKind::MoveRefused { from: from.clone(), to: to.phase.clone(), by: Mover::Founder, reason: reason.clone() },
                reason.clone(),
            );
            return Ok(vec![Event::MoveRefused { card, from, to: to.phase, reason }]);
        }
        let unproved = unproved_criteria(next, card);
        if !unproved.is_empty() && !approve_unproved {
            let reason = format!(
                "Criteria {} are not proved. Fix: prove them with evidence, mark them not applicable, or send to review again with explicit approval of the unproved criteria.",
                numbers(&unproved)
            );
            self.record(
                next,
                card,
                TimelineKind::MoveRefused { from: from.clone(), to: to.phase.clone(), by: Mover::Founder, reason: reason.clone() },
                reason.clone(),
            );
            return Ok(vec![Event::MoveRefused { card, from, to: to.phase, reason }]);
        }
        if let Some(phase) = held {
            next.unchecked.remove(&card);
            next.clear_review(card, &phase);
            self.record(next, card, TimelineKind::ProofRecorded, "You sent this on although the reviewer's last look did not pass and nothing has reviewed the work since.".to_string());
        }
        if !unproved.is_empty() {
            self.record(
                next,
                card,
                TimelineKind::UnprovedApproved,
                format!("You approved sending this to review with unproved criteria: {}", numbers(&unproved)),
            );
        }
        let record: &mut ProvingRecord = next.proving.entry(card).or_default();
        record.approved_unproved = unproved;
        record.retries_used = 0;
        record.stopped = None;
        next.return_counts.remove(&card);
        next.put_card(card, &to);
        if let Some(c) = next.cards.iter_mut().find(|c| c.id == card) {
            c.status = Status::Idle;
        }
        self.record(
            next,
            card,
            TimelineKind::Moved { from: from.clone(), to: to.phase.clone(), by: Mover::Founder },
            format!("Moved from {from} to {}", to.phase),
        );
        Ok(vec![Event::CardMoved { card, from, to: to.phase, by: Mover::Founder }])
    }
}
