//! Why a Proving run did not pass, recorded the same way whatever found it, and what the board
//! does next. The cause decides: the work goes back to its builder, the setup waits for a person
//! with the fix, and what is only not shown goes on to Review marked not proved.
//!
//! A `key` is set from facts (which Check, which recipe), never from an agent's words, so the same
//! failure on another card has the same key.

use crate::{BoardState, CardId, Cause, Fault, ProofItem, ProvingRun, ResultStatus, TimelineKind, Verdict};

/// A name as part of a key.
pub(crate) fn slug(name: &str) -> String {
    let s: String = name.to_lowercase().chars().map(|c| if c.is_ascii_alphanumeric() { c } else { '-' }).collect();
    let parts: Vec<&str> = s.split('-').filter(|p| !p.is_empty()).collect();
    if parts.is_empty() { "unnamed".into() } else { parts.join("-") }
}

pub(crate) fn fault(cause: Cause, source: &str, key: impl Into<String>, reason: impl Into<String>) -> Fault {
    Fault { cause, source: source.into(), key: key.into(), reason: reason.into(), fixed_by: None }
}

/// A service that is down, from what [`crate::services::bring_up`] says.
pub(crate) fn of_service(why: &str) -> Fault {
    let name = why.split("ervice \"").nth(1).and_then(|r| r.split('"').next()).unwrap_or("a service");
    fault(Cause::Setup, &format!("Service {name}"), format!("service:{}", slug(name)), why)
}

pub(crate) fn of_proof(item: &ProofItem) -> Option<Fault> {
    let setup = item.failure == Some(crate::FailureClass::Environment);
    // "failing-first test, criterion 2" is the same failure whichever criterion it is for.
    let name = item.name.split(", criterion ").next().unwrap_or_default();
    let key = format!("proof:{}{}", slug(name), if setup { ":setup" } else { "" });
    (item.status == ResultStatus::Failed).then(|| fault(if setup { Cause::Setup } else { Cause::Work }, &item.name, key, &item.summary))
}

/// What the reviewer said against the work, and what it could not find shown.
pub(crate) fn of_review(run: &ProvingRun) -> Vec<Fault> {
    let mut out = vec![];
    let Some(review) = &run.review else { return out };
    if review.status == crate::ReviewStatus::NoVerdict {
        return vec![fault(Cause::Setup, "Reviewer", "review:no-answer", &review.reason)];
    }
    for v in run.verdicts.iter().filter(|v| v.verdict != Verdict::Shown) {
        let (cause, key) = if v.verdict == Verdict::Wrong { (Cause::Work, "criterion:wrong") } else { (Cause::NotProved, "criterion:not-shown") };
        out.push(fault(cause, &format!("Criterion {}", v.number), key, &v.reason));
    }
    for l in run.checklist.iter().filter(|l| l.status != ResultStatus::Passed) {
        let (cause, end) = if l.status == ResultStatus::Failed { (Cause::Work, "") } else { (Cause::NotProved, ":not-shown") };
        out.push(fault(cause, &format!("Line {}", l.number), format!("line:{}{end}", slug(&l.item)), &l.reason));
    }
    let suite_failed = review.e2e.as_ref().is_some_and(|e| e.status == ResultStatus::Failed);
    for (i, f) in review.findings.iter().enumerate().filter(|(_, f)| !f.note) {
        let key = if i == 0 && suite_failed { "suite" } else if f.test { "review:test" } else { "review:behaviour" };
        out.push(fault(Cause::Work, &f.location, key, &f.happened));
    }
    out
}

/// The words of a reason without its numbers, which differ from run to run (times, line numbers).
fn plain(reason: &str) -> String {
    reason.chars().filter(|c| !c.is_ascii_digit()).collect()
}

/// Whether the work failed again as it did in the run before, so building it once more is unlikely
/// to help. The reviewer says itself when a finding repeats an earlier one.
pub(crate) fn again(before: Option<&ProvingRun>, run: &ProvingRun) -> bool {
    let same = |f: &Fault, g: &Fault| {
        let kind = f.key.split(':').next().unwrap_or_default();
        f.key == g.key && f.source == g.source && (matches!(kind, "criterion" | "line") || plain(&f.reason) == plain(&g.reason))
    };
    let work = |r: &ProvingRun| r.faults.iter().filter(|f| f.cause == Cause::Work).cloned().collect::<Vec<_>>();
    let repeats = run.review.iter().flat_map(|r| &r.findings).any(|f| !f.note && f.earlier.is_some_and(|n| n >= 1));
    let earlier = before.filter(|r| !r.passed).map(work).unwrap_or_default();
    repeats || work(run).iter().any(|f| earlier.iter().any(|g| same(f, g)))
}

/// A run that passed says in which run each earlier failure of the card was gone.
pub(crate) fn mark_fixed(state: &mut BoardState, card: CardId, run: u32) {
    let runs = state.proving.get_mut(&card).into_iter().flat_map(|p| p.runs.iter_mut()).filter(|r| r.number < run);
    for f in runs.flat_map(|r| r.faults.iter_mut()).filter(|f| f.cause != Cause::NotProved && f.fixed_by.is_none()) {
        f.fixed_by = Some(run);
    }
}

/// What a person reads when the setup, and not the work, stopped the run.
pub(crate) fn setup_words(f: &Fault, base: &str) -> (TimelineKind, String) {
    let Fault { source, key, reason, .. } = f;
    if key == "checks:none" {
        return (TimelineKind::ProvingFailed, format!("Stopped without a retry: {reason} Fix: add a [[checks]] entry to the Codebase file, then run the Checks again."));
    }
    let text = match key.rsplit(':').next().unwrap_or_default() {
        "time" => format!("Timed out, no retry spent: {source} did not finish, so the work was neither passed nor failed. {reason} Then run the Checks again."),
        "start" => format!("Environment problem, no retry spent: {source} could not start, so rebuilding this card cannot fix it. Fix: make sure the program it runs is installed and on the PATH, then run the Checks again. Last failure: {reason}"),
        "base" => format!("Stopped without a retry: {source} fails on {base} too, so rebuilding this card is unlikely to fix it. Fix: repair it on {base}, merge {base} into this card's branch, then run the Checks again. If this card is meant to repair it, move it back to its build step."),
        _ => format!("Environment problem, no retry spent: rebuilding this card cannot fix it, so it waits for you. {reason} Then run the Checks again."),
    };
    (TimelineKind::EnvironmentProblem, text)
}
