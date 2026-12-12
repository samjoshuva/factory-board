//! A checks phase's written checklist: a second agent scores the card's work against each item,
//! and a person may override a failed one with a note.
//!
//! The scoring agent runs read-only (`GatePolicy::read_only`, the same guard planning uses), in the
//! card's worktree, so it can look at the work and cannot change it. It answers with a fenced
//! `factory-scores` JSON block ([`parse_scores`]); an item it does not answer for fails. Scoring
//! is part of a Proving run (see `proving.rs`): a failed item fails the run, so the phase's
//! `on_fail` sends the card back with the reasons.

use std::sync::Arc;

use crate::ports::{AgentMessage, AgentRunner, RunOutcome, RunRequest};
use crate::{
    BoardState, CardId, ChecklistOverride, ChecklistResult, Engine, EngineError, Event, ItemScore, ResultStatus, Status,
    TimelineKind,
};

/// The items of a checklist: one per non-empty line, without bullets, check boxes or numbers.
pub fn parse_items(text: &str) -> Vec<String> {
    text.lines()
        .map(|l| {
            let mut l = l.trim();
            for bullet in ["- [ ] ", "- [x] ", "- ", "* "] {
                if let Some(rest) = l.strip_prefix(bullet) {
                    l = rest.trim();
                    break;
                }
            }
            let digits = l.chars().take_while(char::is_ascii_digit).count();
            if digits > 0 && l[digits..].starts_with(['.', ')']) {
                l = l[digits + 1..].trim();
            }
            l.to_string()
        })
        .filter(|l| !l.is_empty())
        .collect()
}

/// The scores in an agent's text: a fenced block starting with ```factory-scores that holds a JSON
/// list of `{ "number", "pass", "reason" }`.
pub fn parse_scores(text: &str) -> Option<Vec<ItemScore>> {
    let start = text.find("```factory-scores")?;
    let rest = &text[start + "```factory-scores".len()..];
    let end = rest.find("```")?;
    serde_json::from_str(rest[..end].trim()).ok()
}

/// Everything the scoring run needs, decided while the engine is held.
pub(crate) struct ChecklistJob {
    pub items: Vec<String>,
    pub request: RunRequest,
    pub agent: Arc<dyn AgentRunner>,
}

/// What a scoring run found.
pub(crate) struct Scored {
    pub results: Vec<ChecklistResult>,
    /// Set when the scorer could not finish, so no item can be trusted.
    pub failure: Option<String>,
    /// Plain lines about what the guard refused the scorer.
    pub notes: Vec<String>,
    /// What the scorer spent, for the ledger and the card's cap.
    pub cost_usd: f64,
    pub turns: u32,
}

pub(crate) fn prompt(card: CardId, title: &str, body: &str, items: &[String]) -> String {
    let mut list = String::new();
    for (i, item) in items.iter().enumerate() {
        list.push_str(&format!("{}. {item}\n", i + 1));
    }
    format!(
        "Score the work on card #{card}: {title}\n\n{body}\n\nYou are a reviewer, not the author. You can only read: use \
Read, Glob and Grep to look at the work in this folder. Edits and other commands are refused. Judge each checklist \
item below as pass or fail, and give one plain sentence of reason for each, naming what you saw.\n\nChecklist:\n{list}\n\
End with one fenced block exactly like this, one entry per item, with your own values:\n```factory-scores\n\
[{{\"number\": 1, \"pass\": true, \"reason\": \"The title is present.\"}}]\n```\n"
    )
}

impl ChecklistJob {
    /// Run the scorer and turn its answer into one result per item. Never fails: a problem is
    /// in `failure` or in failed items.
    pub(crate) fn run(&self) -> Scored {
        let mut answer: Option<Vec<ItemScore>> = None;
        let mut notes = vec![];
        let outcome = self.agent.run(&self.request, &mut |m| {
            match m {
                AgentMessage::Scores(s) => answer = Some(s),
                AgentMessage::GateBlocked { action, reason, .. } => {
                    notes.push(format!("The scoring agent tried to {action}. The guard refused it: {reason}"));
                }
                _ => {}
            }
            true
        });
        let (mut cost_usd, mut turns) = (0.0, 0);
        let failure = match outcome {
            Err(e) => Some(format!("The scoring agent could not run: {e}.")),
            Ok(r) => {
                (cost_usd, turns) = (r.cost_usd, r.turns);
                match r.outcome {
                    RunOutcome::Completed if answer.is_some() => None,
                    RunOutcome::Completed => Some("The scoring agent finished without scoring the checklist.".to_string()),
                    RunOutcome::Failed { reason } => Some(format!("The scoring agent failed: {reason}")),
                    _ => Some("The scoring agent stopped before it finished.".to_string()),
                }
            }
        };
        let answer = answer.unwrap_or_default();
        let results = self
            .items
            .iter()
            .enumerate()
            .map(|(i, item)| {
                let number = i as u32 + 1;
                let (status, reason) = match answer.iter().find(|s| s.number == number) {
                    Some(s) if s.pass => (ResultStatus::Passed, s.reason.clone()),
                    Some(s) => (ResultStatus::Failed, s.reason.clone()),
                    None => (ResultStatus::Failed, "The scoring agent gave no verdict on this item.".to_string()),
                };
                ChecklistResult { number, item: item.clone(), status, reason, overridden: None }
            })
            .collect();
        Scored { results, failure, notes, cost_usd, turns }
    }
}

/// Items skipped because the run stopped before scoring.
pub(crate) fn skipped(items: &[String], why: &str) -> Vec<ChecklistResult> {
    items
        .iter()
        .enumerate()
        .map(|(i, item)| ChecklistResult {
            number: i as u32 + 1,
            item: item.clone(),
            status: ResultStatus::Skipped,
            reason: why.to_string(),
            overridden: None,
        })
        .collect()
}

/// The reasons for the failed items, in one line for the explanation and the next build prompt.
pub(crate) fn failure_text(results: &[ChecklistResult]) -> Option<String> {
    let failed: Vec<String> = results
        .iter()
        .filter(|r| r.status == ResultStatus::Failed)
        .map(|r| format!("item {} \"{}\": {}", r.number, r.item, r.reason))
        .collect();
    (!failed.is_empty()).then(|| format!("Checklist failed on {}", failed.join("; ")))
}

impl Engine {
    /// A person overrides a failed checklist item of a Proving run. The score is kept and the
    /// note recorded. When nothing else failed that run, it now passes: a card the retry limit
    /// stopped is released.
    pub(crate) fn override_checklist(
        &self,
        next: &mut BoardState,
        card: CardId,
        run: u32,
        item: u32,
        note: &str,
    ) -> Result<Vec<Event>, EngineError> {
        let invalid = |m: String| EngineError::Invalid(m);
        let note = note.trim();
        if note.is_empty() {
            return Err(invalid("an override needs a note saying why. Fix: write one line.".into()));
        }
        let at = self.ports.clock.now_unix();
        let record = next.proving.get_mut(&card).ok_or_else(|| invalid(format!("card #{card} has no Proving run")))?;
        let found = record
            .runs
            .iter_mut()
            .find(|r| r.number == run)
            .ok_or_else(|| invalid(format!("card #{card} has no Proving run {run}")))?;
        let entry = found
            .checklist
            .iter_mut()
            .find(|c| c.number == item)
            .ok_or_else(|| invalid(format!("run {run} has no checklist item {item}")))?;
        if entry.status != ResultStatus::Failed {
            return Err(invalid(format!("checklist item {item} did not fail, so there is nothing to override")));
        }
        if entry.overridden.is_some() {
            return Err(invalid(format!("checklist item {item} is already overridden")));
        }
        entry.overridden = Some(ChecklistOverride { note: note.to_string(), at });
        let name = entry.item.clone();

        let clear = found.checks.iter().all(|c| c.status == ResultStatus::Passed)
            && found.proofs.iter().all(|p| p.status != ResultStatus::Failed)
            && found.checklist.iter().all(|c| c.status == ResultStatus::Passed || c.overridden.is_some());
        let newly_passes = clear && !found.passed;
        if newly_passes {
            found.passed = true;
            found.explanation = None;
        }
        let latest = record.runs.last().is_some_and(|r| r.number == run);
        let released = newly_passes && latest && record.stopped.take().is_some();
        if released {
            record.retries_used = 0;
            if let Some(c) = next.cards.iter_mut().find(|c| c.id == card) {
                if c.status == Status::NeedsYou {
                    c.status = Status::Idle;
                }
            }
        }
        self.record(
            next,
            card,
            TimelineKind::ProofRecorded,
            format!("You overrode checklist item {item} \"{name}\" of run {run}: {note}"),
        );
        Ok(vec![])
    }
}
