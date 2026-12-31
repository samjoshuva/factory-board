//! Test proof: a test that fails without the change and passes with it.
//!
//! The recipe is `[proof.behaviour]` in the project file. The approved plan names a test for each
//! criterion, and each is run alone (`{file}` and `{name}`): on the base branch's code with the
//! card's test files on top, where it must fail, then in the card's worktree, where it must pass.
//! That run is the criterion's own evidence. Criteria that name no test share one run of every test
//! the card changed. The optional `query` runs on the card's private database and is kept as well.

use crate::config::BehaviourRecipe;
use crate::gates::glob_match;
use crate::proving::{ProofContext, ProofOutcome, ProofRunner};
use crate::{CriterionPlan, EngineError, FailureClass, ProofItem, ProofKind, ResultStatus};

pub struct BehaviourProof;

const NAME: &str = "failing-first test";

fn failed(name: &str, summary: String, files: Vec<String>) -> ProofOutcome {
    failed_as(FailureClass::Wrong, name, summary, files)
}

fn failed_as(class: FailureClass, name: &str, summary: String, files: Vec<String>) -> ProofOutcome {
    ProofOutcome {
        items: vec![ProofItem { kind: ProofKind::BehaviourOrData, name: name.into(), status: ResultStatus::Failed, summary, files, failure: Some(class) }],
        evidence: vec![],
    }
}

/// A command that could not start (or a sandbox that could not) is the environment's failure.
fn cannot_start(name: &str, e: EngineError, files: Vec<String>) -> Result<ProofOutcome, EngineError> {
    match e {
        EngineError::Environment(why) => Ok(failed_as(
            FailureClass::Environment,
            name,
            format!("The test command could not be started: {why} Fix: install what `test` runs and put it on the PATH, then run the Checks again."),
            files,
        )),
        EngineError::TimedOut(why) => Ok(failed_as(
            FailureClass::Environment,
            name,
            format!("The test command did not finish: {why}"),
            files,
        )),
        other => Err(other),
    }
}

/// Wrap one file name for the shell: single quotes, with any quote inside closed and escaped.
pub(crate) fn shell_quote(file: &str) -> String {
    format!("'{}'", file.replace('\'', "'\\''"))
}

impl ProofRunner for BehaviourProof {
    fn kind(&self) -> ProofKind {
        ProofKind::BehaviourOrData
    }

    fn prove(&self, ctx: &ProofContext) -> Result<ProofOutcome, EngineError> {
        let Some(recipe) = &ctx.config.proof.behaviour else {
            return Ok(failed_as(
                FailureClass::Environment,
                "test recipe",
                "The plan asks for a test but the Codebase file has no [proof.behaviour] section. Fix: add one with `test` (use {file} and {name} for the one test to run) and `test_paths`.".into(),
                vec![],
            ));
        };
        let overlay: Vec<String> = ctx
            .changed_files
            .iter()
            .filter(|f| recipe.test_paths.iter().any(|p| glob_match(p, f)))
            .cloned()
            .collect();
        if overlay.is_empty() {
            return Ok(failed(
                NAME,
                format!(
                    "No test file was added or changed on this card under test_paths ({}). A failing-first test is needed. Fix: add the test, or correct test_paths in the Codebase file.",
                    recipe.test_paths.join(", ")
                ),
                vec![],
            ));
        }
        let mine: Vec<&CriterionPlan> = ctx.criteria.iter().filter(|c| c.proof == ProofKind::BehaviourOrData).collect();
        let mut out = ProofOutcome::default();
        // Criteria that name no test share one run of every test the card changed.
        let unnamed: Vec<u32> = mine.iter().filter(|c| c.test_file.is_none()).map(|c| c.number).collect();
        if mine.is_empty() || !unnamed.is_empty() {
            let run = One { name: NAME.into(), files: &overlay, test: None, log: "behaviour/test".into(), about: String::new() };
            self.fails_then_passes(ctx, recipe, &overlay, &run, &unnamed, &mut out)?;
        }
        for c in mine {
            let Some(file) = &c.test_file else { continue };
            let name = format!("{NAME}, criterion {}", c.number);
            let test = c.test_name.as_deref();
            let which = test.map_or_else(|| file.clone(), |t| format!("\"{t}\" in {file}"));
            if !overlay.contains(file) {
                let why = format!("Criterion {}: the plan names the test {which}, and that file was not added or changed under test_paths ({}). Fix: put the test there.", c.number, recipe.test_paths.join(", "));
                out.items.extend(failed(&name, why, vec![]).items);
                continue;
            }
            // Say what was really run when the project cannot run one test alone.
            let about = if test.is_some() && recipe.test.contains("{name}") {
                format!("The test {which}, run alone.\n")
            } else if recipe.test.contains("{file}") || recipe.test.contains("{files}") {
                format!("The plan names the test {which}. This project cannot run one test by name, so this is its whole file.\n")
            } else {
                format!("The plan names the test {which}. This project cannot run one file, so this is every test its command runs.\n")
            };
            let run = One { name, files: std::slice::from_ref(file), test, log: format!("behaviour/criterion-{}", c.number), about };
            self.fails_then_passes(ctx, recipe, &overlay, &run, &[c.number], &mut out)?;
        }
        if out.items.iter().any(|i| i.status == ResultStatus::Failed) {
            out.evidence.clear();
            return Ok(out);
        }

        if let Some(query) = &recipe.query {
            let query = crate::runs::expand(query, ctx.card, ctx.database);
            let ran = ctx.worktrees.run_check(ctx.worktree, &query, ctx.env)?;
            let link = ctx.folder.write("behaviour/query.txt", format!("$ {query}\n{}\n", ran.output).as_bytes())?;
            out.items.push(ProofItem {
                kind: ProofKind::BehaviourOrData,
                name: "query or record count".into(),
                status: if ran.success { ResultStatus::Passed } else { ResultStatus::Failed },
                summary: if ran.success {
                    format!("Query result: {}", count_line(&ran.output))
                } else {
                    format!("The query failed. Last output: {}", last_line(&ran.output))
                },
                files: vec![link],
                failure: if ran.success { None } else { Some(FailureClass::Wrong) },
            });
        }
        Ok(out)
    }
}

/// One failing-first run: which files and test, and where its logs go.
struct One<'a> {
    name: String,
    files: &'a [String],
    test: Option<&'a str>,
    log: String,
    /// The first lines of the evidence: which test this is.
    about: String,
}

impl BehaviourProof {
    /// Run a test on the base branch, where it must fail, then with the change, where it must
    /// pass. Its log is then the evidence of `numbers`.
    fn fails_then_passes(&self, ctx: &ProofContext, recipe: &BehaviourRecipe, overlay: &[String], run: &One, numbers: &[u32], out: &mut ProofOutcome) -> Result<(), EngineError> {
        let command = crate::runs::expand(&test_command(recipe, run.files, run.test), ctx.card, ctx.database);
        let fail = |out: &mut ProofOutcome, class, summary: String, files| out.items.extend(failed_as(class, &run.name, summary, files).items);
        let subject = if run.test.is_some() || numbers.len() == 1 { numbers.first().map(|n| format!("Criterion {n}: ")).unwrap_or_default() } else { String::new() };

        let before = match ctx.worktrees.run_on_base(ctx.worktree, &ctx.config.repo.base_branch, overlay, &command, ctx.env) {
            Ok(o) => o,
            Err(e) => return cannot_start(&run.name, e, vec![]).map(|o| out.items.extend(o.items)),
        };
        let ended = |ok: bool| if ok { "passed" } else { "failed" };
        let before_link = ctx.folder.write(
            &format!("{}-before.log", run.log),
            format!("{}$ {command}  (base branch + {})\n{}\n[{}]\n", run.about, overlay.join(", "), before.output, ended(before.success)).as_bytes(),
        )?;
        if before.success {
            let why = format!("{subject}The test passed without the change, so it does not prove the behaviour. Fix: write a test that fails on the base branch{}.", if run.test.is_some() { ", under the name the plan gives" } else { "" });
            fail(out, FailureClass::Wrong, why, vec![before_link]);
            return Ok(());
        }

        let after = match ctx.worktrees.run_check(ctx.worktree, &command, ctx.env) {
            Ok(o) => o,
            Err(e) => return cannot_start(&run.name, e, vec![before_link]).map(|o| out.items.extend(o.items)),
        };
        let loaded = !could_not_load(&before.output);
        let without = if loaded { "it failed." } else { "it could not be loaded there (an import or compile error), which says nothing about the behaviour." };
        let after_link = ctx.folder.write(
            &format!("{}-after.log", run.log),
            format!("{}Without the change: {without}\n$ {command}\n{}\n[{}]\n", run.about, after.output, ended(after.success)).as_bytes(),
        )?;
        // Refused on both sides: the change did not cause it, so a rebuild cannot cure it.
        if !after.success && crate::services::says_unreachable(&before.output) && crate::services::says_unreachable(&after.output) {
            out.items.extend(failed_as(
                FailureClass::Environment,
                "service",
                format!(
                    "The test could not reach a service it needs, with or without the change. Last output: {}. {}",
                    last_line(&after.output),
                    crate::services::unreachable_fix(ctx.config)
                ),
                vec![before_link, after_link],
            ).items);
            return Ok(());
        }
        if !after.success {
            fail(out, FailureClass::Wrong, format!("{subject}The test fails with the change in place. Last output: {}", last_line(&after.output)), vec![before_link, after_link]);
            return Ok(());
        }
        out.evidence.extend(numbers.iter().map(|n| (*n, after_link.clone())));
        let first = if loaded { "Failed on the base branch" } else { "Could not be loaded on the base branch" };
        out.items.push(ProofItem {
            kind: ProofKind::BehaviourOrData,
            name: run.name.clone(),
            status: ResultStatus::Passed,
            summary: format!("{subject}{first}, passes with the change ({}).", run.files.join(", ")),
            files: vec![before_link, after_link],
            failure: None,
        });
        Ok(())
    }
}

/// The project's test command for these files and, where it can select one, this test.
pub(crate) fn test_command(recipe: &BehaviourRecipe, files: &[String], test: Option<&str>) -> String {
    let files = files.iter().map(|f| shell_quote(f)).collect::<Vec<_>>().join(" ");
    recipe.test.replace("{files}", &files).replace("{file}", &files).replace("{name}", &shell_quote(test.unwrap_or("")))
}

/// Whether a test never ran because its file did not load: common for a test of something new.
fn could_not_load(output: &str) -> bool {
    let text = output.to_lowercase();
    [
        "cannot find module", "module not found", "modulenotfounderror", "importerror", "failed to resolve import", "unresolved import", "cannot find name",
        "could not compile", "[build failed]", "cannot find symbol", "syntaxerror", "cannot load such file",
    ]
    .iter()
    .any(|sign| text.contains(sign))
}

pub(crate) fn last_line(text: &str) -> String {
    text.lines().rev().find(|l| !l.trim().is_empty()).unwrap_or("(no output)").trim().to_string()
}

/// The first line that looks like a result (holds a digit), for the summary; else the last line.
fn count_line(text: &str) -> String {
    text.lines()
        .map(str::trim)
        .find(|l| l.chars().any(|c| c.is_ascii_digit()) && !l.starts_with('(') && !l.starts_with('-'))
        .map(String::from)
        .unwrap_or_else(|| last_line(text))
}
