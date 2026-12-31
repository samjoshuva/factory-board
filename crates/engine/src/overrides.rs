//! A person's overrides of what the reviewer said about a Proving run: a criterion it called wrong,
//! a `check` line that does not hold, or its findings. Only a person can, each needs a note, and what
//! the reviewer said is kept beside it. A run whose only faults are overridden passes.

use crate::placement::Stage;
use crate::{
    BoardState, CardId, ChecklistOverride, CriterionProgress, CriterionState, Engine, EngineError, Event, ProvingRun, ResultStatus,
    ReviewStatus, Status, TimelineKind, Verdict,
};

/// Whether a person has overridden every fault of this run that can be overridden, and there is no other.
fn settled(run: &ProvingRun) -> bool {
    run.checks.iter().all(|c| c.status == ResultStatus::Passed)
        && run.proofs.iter().all(|p| p.status != ResultStatus::Failed)
        && run.checklist.iter().all(|c| c.status != ResultStatus::Failed || c.overridden.is_some())
        && run.verdicts.iter().all(|v| v.verdict != Verdict::Wrong || v.overridden.is_some())
        && run.failure != Some(crate::FailureClass::Environment)
        && run.review.as_ref().is_none_or(crate::Review::clears)
}

/// Why a person may not override the review of a run now.
pub(crate) enum OverrideBar {
    Refused(String),
    /// Only where the card is: the checks phase it has to be moved to first.
    MoveTo(String),
}

/// What stands in the way of overriding the failed review of `run`, or `None` when a person may.
/// It takes the latest run only, while its work is still what is there and the card waits in the
/// phase that run was in, so an override always counts or is refused.
pub(crate) fn review_override_bar(state: &BoardState, card: CardId, run: u32) -> Option<OverrideBar> {
    let no = |why: String| Some(OverrideBar::Refused(why));
    let Some(found) = state.cards.iter().find(|c| c.id == card) else { return no(format!("card #{card} is not on the board")) };
    if found.status == Status::Running {
        return no(format!("card #{card} is running. Fix: wait for the run to end."));
    }
    let Some(record) = state.proving.get(&card) else { return no(format!("card #{card} has no Checks run")) };
    let Some(entry) = record.runs.iter().find(|r| r.number == run) else { return no(format!("card #{card} has no Checks run {run}")) };
    let Some(review) = entry.review.as_ref().filter(|r| r.status == ReviewStatus::Failed) else {
        return no(format!("the review of run {run} did not fail, so there is nothing to override"));
    };
    if review.overridden.is_some() {
        return no(format!("the review of run {run} is already overridden"));
    }
    if review.no_answer {
        return no(format!("the reviewer gave no verdict on run {run}, so nobody has read this work. Fix: run the Checks again."));
    }
    if entry.superseded {
        return no(format!("the card's work has changed since run {run}, so its review says nothing about it. Fix: run the Checks again."));
    }
    if record.runs.last().is_none_or(|r| r.number != run) {
        return no(format!("run {run} is not the latest Checks run. Fix: override the latest one, or run the Checks again."));
    }
    // A run saved before its phase was recorded counts wherever the checks are.
    let (there, phase) = if entry.phase.is_empty() {
        (state.stage_of(found) == Stage::Prove, crate::blueprint::CHECKS.to_string())
    } else {
        (found.phase == entry.phase.as_str(), entry.phase.clone())
    };
    (!there).then_some(OverrideBar::MoveTo(phase))
}

/// After a person overrides a failed item or a rejected criterion of `run`: when nothing else
/// failed that run, it now passes. The criteria the reviewer said are shown are proved, and a card the
/// retry limit stopped is released. Shared by both overrides. True when this made the card's
/// checks pass where it stands.
pub(crate) fn settle_override(next: &mut BoardState, card: CardId, run: u32) -> bool {
    let Some(record) = next.proving.get_mut(&card) else { return false };
    let Some(found) = record.runs.iter_mut().find(|r| r.number == run) else { return false };
    if found.passed || !settled(found) {
        return false;
    }
    found.passed = true;
    found.explanation = None;
    found.failure = None;
    // What a person overrode was not a fault of the work.
    found.faults.retain(|f| f.cause == crate::Cause::NotProved);
    let ran_in = found.phase.clone();
    let shown: Vec<(u32, String)> =
        found.verdicts.iter().filter(|v| v.verdict == Verdict::Shown).filter_map(|v| Some((v.number, v.evidence.clone()?))).collect();
    // A run older than the agent's latest work says nothing about that work.
    let latest = record.runs.last().is_some_and(|r| r.number == run && !r.superseded);
    // An override that passes the latest run counts as the checks passing, while the card is
    // still in the phase that run was in (not sent back to an agent, or moved on, since).
    let in_checks = next.cards.iter().find(|c| c.id == card).is_some_and(|c| {
        next.stage_of(c) == Stage::Prove && (ran_in.is_empty() || c.phase == ran_in.as_str())
    });
    if latest && in_checks {
        next.unchecked.remove(&card);
    }
    let Some(record) = next.proving.get_mut(&card) else { return false };
    // The failure the person accepted is not handed to the next build.
    if latest && in_checks {
        record.feedback = None;
    }
    if latest && record.stopped.take().is_some() {
        record.retries_used = 0;
        if let Some(c) = next.cards.iter_mut().find(|c| c.id == card) {
            if c.status == Status::NeedsYou {
                c.status = Status::Idle;
            }
        }
    }
    if latest {
        for (number, link) in shown {
            next.criteria
                .entry(card)
                .or_default()
                .insert(number, CriterionProgress { state: CriterionState::Proved, evidence: Some(link) });
        }
    }
    latest && in_checks
}

impl Engine {
    /// A person overrides a criterion the reviewer called wrong in a Proving run, with a note. The verdict is
    /// kept and the override recorded. When nothing else failed that run, it now passes: the
    /// criteria the reviewer said are shown are proved, and a card the retry limit stopped is released.
    /// The overridden criterion itself stays unproved: sending it on is still the person's call.
    pub(crate) fn override_criterion(
        &self,
        next: &mut BoardState,
        card: CardId,
        run: u32,
        criterion: u32,
        note: &str,
    ) -> Result<Vec<Event>, EngineError> {
        let invalid = |m: String| EngineError::Invalid(m);
        let note = note.trim();
        if note.is_empty() {
            return Err(invalid("an override needs a note saying why. Fix: write one line.".into()));
        }
        let at = self.ports.clock.now_unix();
        let record = next.proving.get_mut(&card).ok_or_else(|| invalid(format!("card #{card} has no Checks run")))?;
        let found = record
            .runs
            .iter_mut()
            .find(|r| r.number == run)
            .ok_or_else(|| invalid(format!("card #{card} has no Checks run {run}")))?;
        let entry = found
            .verdicts
            .iter_mut()
            .find(|v| v.number == criterion)
            .ok_or_else(|| invalid(format!("run {run} has no verdict on criterion {criterion}")))?;
        if entry.verdict != Verdict::Wrong {
            return Err(invalid(format!("the reviewer did not call criterion {criterion} wrong, so there is nothing to override")));
        }
        if entry.overridden.is_some() {
            return Err(invalid(format!("criterion {criterion} is already overridden")));
        }
        entry.overridden = Some(ChecklistOverride { note: note.to_string(), at });

        let text = format!("You overrode the reviewer on criterion {criterion} of run {run}: {note}");
        Ok(self.finish_override(next, card, run, text))
    }

    /// A person overrides the failed review of a Proving run, with a note. The findings are kept.
    /// Refused for whatever [`review_override_bar`] names.
    pub(crate) fn override_review(
        &self,
        next: &mut BoardState,
        card: CardId,
        run: u32,
        note: &str,
    ) -> Result<Vec<Event>, EngineError> {
        let invalid = |m: String| EngineError::Invalid(m);
        let note = note.trim();
        if note.is_empty() {
            return Err(invalid("an override needs a note saying why. Fix: write one line.".into()));
        }
        if let Some(bar) = review_override_bar(next, card, run) {
            return Err(invalid(match bar {
                OverrideBar::Refused(why) => why,
                OverrideBar::MoveTo(phase) => format!("card #{card} is not in {phase}, so the override would not count. Fix: move it to {phase}, then override."),
            }));
        }
        let at = self.ports.clock.now_unix();
        let runs = next.proving.get_mut(&card).into_iter().flat_map(|p| p.runs.iter_mut());
        let review = runs.filter(|r| r.number == run).find_map(|r| r.review.as_mut()).ok_or_else(|| invalid(format!("card #{card} has no Checks run {run}")))?;
        review.overridden = Some(ChecklistOverride { note: note.to_string(), at });

        Ok(self.finish_override(next, card, run, format!("You overrode the failed review of run {run}: {note}")))
    }

    /// What every override ends with: settle the run, record what was done, and, when that made
    /// the card's checks pass, leave the phase as a passing run would.
    pub(crate) fn finish_override(&self, next: &mut BoardState, card: CardId, run: u32, text: String) -> Vec<Event> {
        let passed = settle_override(next, card, run);
        self.record(next, card, TimelineKind::ProofRecorded, text);
        if !passed {
            return vec![];
        }
        next.withdraw_check_question(card);
        self.record(next, card, TimelineKind::ProvingPassed, format!("Checks run {run} passed with your override"));
        self.go_on_after_pass(next, card)
    }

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
        let record = next.proving.get_mut(&card).ok_or_else(|| invalid(format!("card #{card} has no Checks run")))?;
        let found = record
            .runs
            .iter_mut()
            .find(|r| r.number == run)
            .ok_or_else(|| invalid(format!("card #{card} has no Checks run {run}")))?;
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

        Ok(self.finish_override(next, card, run, format!("You overrode checklist item {item} \"{name}\" of run {run}: {note}")))
    }
}
