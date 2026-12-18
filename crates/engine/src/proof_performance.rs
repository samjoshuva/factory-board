//! Performance proof: a production build measured on the card's private database, before (the
//! base branch) and after (the card's worktree), with a warm-up and several runs.
//!
//! The recipe is `[proof.performance]`: `build`, `run` (prints one number, such as milliseconds,
//! as its last line), `warmup` and `runs`. Each side is built once, then `run` is run
//! `warmup + runs` times; the warm-up numbers are dropped. The spread of a side is its highest
//! number minus its lowest. The proof fails when the median moved by less than the larger spread:
//! the difference cannot be told from noise.

use crate::ports::CommandOutput;
use crate::proving::{ProofContext, ProofOutcome, ProofRunner};
use crate::runs::expand;
use crate::{EngineError, FailureClass, ProofItem, ProofKind, ResultStatus};

pub struct PerformanceProof;

const NAME: &str = "performance";

/// Median and spread of one side's measured runs.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Stats {
    median: f64,
    spread: f64,
    runs: usize,
}

fn stats(values: &[f64]) -> Stats {
    let mut v = values.to_vec();
    v.sort_by(|a, b| a.total_cmp(b));
    let n = v.len();
    let median = if n % 2 == 1 { v[n / 2] } else { (v[n / 2 - 1] + v[n / 2]) / 2.0 };
    Stats { median, spread: v[n - 1] - v[0], runs: n }
}

fn num(x: f64) -> String {
    let r = (x * 100.0).round() / 100.0;
    format!("{r}")
}

/// The number a run printed: the last line that starts with one (a unit after it is fine).
fn parse_number(output: &str) -> Option<f64> {
    output.lines().rev().filter_map(|l| l.split_whitespace().next()).find_map(|t| {
        t.trim_end_matches(|c: char| c.is_ascii_alphabetic() || c == '%').parse::<f64>().ok().filter(|v| v.is_finite())
    })
}

fn failed(summary: String, files: Vec<String>) -> ProofOutcome {
    failed_as(FailureClass::Wrong, summary, files)
}

fn failed_as(class: FailureClass, summary: String, files: Vec<String>) -> ProofOutcome {
    ProofOutcome {
        items: vec![ProofItem { kind: ProofKind::Performance, name: NAME.into(), status: ResultStatus::Failed, summary, files, failure: Some(class) }],
        evidence: vec![],
    }
}

/// Numbers from the runs after the warm-up, or a plain failure naming which side went wrong.
fn numbers(side: &str, runs: &[CommandOutput], warmup: usize, wanted: usize) -> Result<Vec<f64>, String> {
    if let Some(bad) = runs.iter().find(|r| !r.success) {
        return Err(format!(
            "The measuring command failed on the {side} side. Last output: {}",
            last_line(&bad.output)
        ));
    }
    let mut values = vec![];
    for r in runs.iter().skip(warmup) {
        match parse_number(&r.output) {
            Some(v) => values.push(v),
            None => {
                return Err(format!(
                    "The measuring command printed no number on the {side} side. Fix: make `run` print one number, such as milliseconds, as its last line. Last output: {}",
                    last_line(&r.output)
                ))
            }
        }
    }
    if values.len() < wanted {
        return Err(format!("The {side} side produced {} measured runs, not {wanted}.", values.len()));
    }
    Ok(values)
}

fn last_line(text: &str) -> String {
    text.lines().rev().find(|l| !l.trim().is_empty()).unwrap_or("(no output)").trim().to_string()
}

fn lines(values: &[f64]) -> String {
    values.iter().map(|v| format!("{}\n", num(*v))).collect()
}

impl ProofRunner for PerformanceProof {
    fn kind(&self) -> ProofKind {
        ProofKind::Performance
    }

    fn prove(&self, ctx: &ProofContext) -> Result<ProofOutcome, EngineError> {
        let Some(recipe) = &ctx.config.proof.performance else {
            return Ok(failed_as(
                FailureClass::Environment,
                "The plan asks for performance proof but the Codebase file has no [proof.performance] section. Fix: add one with `build` (a production build), `run` (prints one number) and `runs`.".into(),
                vec![],
            ));
        };
        let build = expand(&recipe.build, ctx.card, ctx.database);
        let run = expand(&recipe.run, ctx.card, ctx.database);
        let warmup = recipe.warmup as usize;
        let wanted = recipe.runs as usize;
        let total = (warmup + wanted) as u32;
        let base_branch = &ctx.config.repo.base_branch;
        let (base_commit, head_commit) = ctx.worktrees.commit_ids(ctx.worktree, base_branch)?;

        // Before: the base branch, built and measured in its own checkout.
        let before = ctx.worktrees.run_series_on_base(ctx.worktree, base_branch, &build, &run, total, ctx.env)?;
        if !before.build.success {
            let link = ctx.folder.write("performance/build-before.log", before.build.output.as_bytes())?;
            return Ok(failed(
                format!("The production build failed on the base branch ({base_commit}). Last output: {}", last_line(&before.build.output)),
                vec![link],
            ));
        }
        let before_values = match numbers("before", &before.runs, warmup, wanted) {
            Ok(v) => v,
            Err(e) => return Ok(failed(e, vec![])),
        };
        let before_link = ctx.folder.write("performance/before.txt", lines(&before_values).as_bytes())?;

        // After: the card's worktree.
        let built = ctx.worktrees.run_check(ctx.worktree, &build, ctx.env)?;
        if !built.success {
            let link = ctx.folder.write("performance/build-after.log", built.output.as_bytes())?;
            return Ok(failed(
                format!("The production build failed with the change in place ({head_commit}). Last output: {}", last_line(&built.output)),
                vec![before_link, link],
            ));
        }
        let mut after_runs = vec![];
        for _ in 0..total {
            let out = ctx.worktrees.run_check(ctx.worktree, &run, ctx.env)?;
            let ok = out.success;
            after_runs.push(out);
            if !ok {
                break;
            }
        }
        let after_values = match numbers("after", &after_runs, warmup, wanted) {
            Ok(v) => v,
            Err(e) => return Ok(failed(e, vec![before_link])),
        };
        let after_link = ctx.folder.write("performance/after.txt", lines(&after_values).as_bytes())?;

        let (b, a) = (stats(&before_values), stats(&after_values));
        let diff = a.median - b.median;
        let noise = b.spread.max(a.spread);
        let report = format!(
            "Before ({base_commit}, base branch {base_branch}): median {}, spread {} over {} runs.\nAfter ({head_commit}, card branch): median {}, spread {} over {} runs.\nDifference of medians: {} ({} warm-up run{} dropped per side).\n",
            num(b.median), num(b.spread), b.runs, num(a.median), num(a.spread), a.runs, num(diff), warmup, if warmup == 1 { "" } else { "s" },
        );
        let result_link = ctx.folder.write("performance/result.txt", report.as_bytes())?;
        let files = vec![before_link, after_link, result_link.clone()];
        let facts = format!(
            "Before ({base_commit}): median {}, spread {}, {} runs. After ({head_commit}): median {}, spread {}, {} runs.",
            num(b.median), num(b.spread), b.runs, num(a.median), num(a.spread), a.runs,
        );
        if diff.abs() < noise {
            return Ok(ProofOutcome {
                items: vec![ProofItem {
                    kind: ProofKind::Performance,
                    name: NAME.into(),
                    status: ResultStatus::Failed,
                    summary: format!(
                        "{facts} The medians differ by {}, which is smaller than the spread of {}, so this change cannot be told apart from noise. Fix: make the change larger, or reduce the noise (more runs, a steadier measurement).",
                        num(diff.abs()), num(noise),
                    ),
                    files,
                    failure: Some(FailureClass::Wrong),
                }],
                evidence: vec![],
            });
        }
        let direction = if diff < 0.0 { "lower" } else { "higher" };
        Ok(ProofOutcome {
            items: vec![ProofItem {
                kind: ProofKind::Performance,
                name: NAME.into(),
                status: ResultStatus::Passed,
                summary: format!("{facts} The median is {} {direction}, more than the spread of {}.", num(diff.abs()), num(noise)),
                files,
                failure: None,
            }],
            evidence: vec![(None, result_link)],
        })
    }
}
