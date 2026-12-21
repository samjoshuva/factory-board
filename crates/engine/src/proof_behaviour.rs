//! Behaviour or data proof: a failing-first test plus a query or record count.
//!
//! The recipe is `[proof.behaviour]` in the project file. The test files the card added or
//! changed (matching `test_paths`) are run against the base branch's code and must fail; the
//! same command in the card's worktree must pass. The optional `query` runs on the card's
//! private database and its output is kept as the record count.

use crate::gates::glob_match;
use crate::proving::{ProofContext, ProofOutcome, ProofRunner};
use crate::{EngineError, FailureClass, ProofItem, ProofKind, ResultStatus};

pub struct BehaviourProof;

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
                "failing-first test",
                "The plan asks for behaviour or data proof but the Codebase file has no [proof.behaviour] section. Fix: add one with `test` (use {files} for the changed test files) and `test_paths`.".into(),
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
                "failing-first test",
                format!(
                    "No test file was added or changed on this card under test_paths ({}). A failing-first test is needed. Fix: add the test, or correct test_paths in the Codebase file.",
                    recipe.test_paths.join(", ")
                ),
                vec![],
            ));
        }
        let files = overlay.iter().map(|f| shell_quote(f)).collect::<Vec<_>>().join(" ");
        let command = crate::runs::expand(&recipe.test, ctx.card, ctx.database).replace("{files}", &files);

        let before = match ctx.worktrees.run_on_base(ctx.worktree, &ctx.config.repo.base_branch, &overlay, &command, ctx.env) {
            Ok(o) => o,
            Err(e) => return cannot_start("failing-first test", e, vec![]),
        };
        let before_link = ctx.folder.write(
            "behaviour/test-before.log",
            format!("$ {command}  (base branch + {})\n{}\n[{}]\n", overlay.join(", "), before.output, if before.success { "passed" } else { "failed" }).as_bytes(),
        )?;
        if before.success {
            return Ok(failed(
                "failing-first test",
                "The test passed without the change, so it does not prove the behaviour. Fix: write a test that fails on the base branch.".into(),
                vec![before_link],
            ));
        }

        let after = match ctx.worktrees.run_check(ctx.worktree, &command, ctx.env) {
            Ok(o) => o,
            Err(e) => return cannot_start("failing-first test", e, vec![before_link]),
        };
        let after_link = ctx.folder.write(
            "behaviour/test-after.log",
            format!("$ {command}\n{}\n[{}]\n", after.output, if after.success { "passed" } else { "failed" }).as_bytes(),
        )?;
        // Refused on both sides: the change did not cause it, so a rebuild cannot cure it.
        if !after.success && crate::services::says_unreachable(&before.output) && crate::services::says_unreachable(&after.output) {
            return Ok(failed_as(
                FailureClass::Environment,
                "failing-first test",
                format!(
                    "The test could not reach a service it needs, with or without the change. Last output: {}. {}",
                    last_line(&after.output),
                    crate::services::unreachable_fix(ctx.config)
                ),
                vec![before_link, after_link],
            ));
        }
        if !after.success {
            return Ok(failed(
                "failing-first test",
                format!("The test fails with the change in place. Last output: {}", last_line(&after.output)),
                vec![before_link, after_link],
            ));
        }
        let mut items = vec![ProofItem {
            kind: ProofKind::BehaviourOrData,
            name: "failing-first test".into(),
            status: ResultStatus::Passed,
            summary: format!("Failed on the base branch, passes with the change ({}).", overlay.join(", ")),
            files: vec![before_link, after_link.clone()],
            failure: None,
        }];

        if let Some(query) = &recipe.query {
            let query = crate::runs::expand(query, ctx.card, ctx.database);
            let out = ctx.worktrees.run_check(ctx.worktree, &query, ctx.env)?;
            let link = ctx.folder.write("behaviour/query.txt", format!("$ {query}\n{}\n", out.output).as_bytes())?;
            items.push(ProofItem {
                kind: ProofKind::BehaviourOrData,
                name: "query or record count".into(),
                status: if out.success { ResultStatus::Passed } else { ResultStatus::Failed },
                summary: if out.success {
                    format!("Query result: {}", count_line(&out.output))
                } else {
                    format!("The query failed. Last output: {}", last_line(&out.output))
                },
                files: vec![link],
                failure: if out.success { None } else { Some(FailureClass::Wrong) },
            });
        }
        let evidence = if items.iter().all(|i| i.status == ResultStatus::Passed) {
            vec![(None, after_link)]
        } else {
            vec![]
        };
        Ok(ProofOutcome { items, evidence })
    }
}

fn last_line(text: &str) -> String {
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
