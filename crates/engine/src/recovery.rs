//! Crash recovery and the needs-you notices.
//!
//! Recovery: a run, planning run or proving run is only ever marked Running while the app is
//! alive, so a card found Running when the engine loads was cut off by a crash or a quit. It
//! becomes Failed with a plain timeline entry. A run stopped at a gate (`NeedsApproval`) with its
//! pending approval still stored is not a crash: it is waiting for the founder and is left alone.
//!
//! Notices: `Event::NeedsYou { card, reason }` is emitted once when a card newly enters
//! Needs you or Failed, whatever caused it (including recovery). The engine remembers which cards
//! it has already told about (in memory only: a restart does not repeat old notices, but the cards
//! recovery just failed are new).

use std::collections::BTreeSet;

use crate::placement::Stage;
use crate::{
    BoardState, Card, CardId, CardKind, Engine, EngineError, Event, PlanState, ResultStatus, RunState, Status,
    TimelineKind,
};

/// The timeline text for a run the app lost.
pub const RECOVERED_TEXT: &str = "The app closed while this ran; resume or retry.";

/// Cards that need the founder's attention: Needs you, or Failed.
pub(crate) fn attention(state: &BoardState) -> BTreeSet<CardId> {
    state
        .cards
        .iter()
        .filter(|c| c.kind != CardKind::Spec && matches!(c.status, Status::NeedsYou | Status::Failed))
        .map(|c| c.id)
        .collect()
}

/// What is said of a card that waits on the founder for no particular reason: nothing has run on it
/// and nothing is asked. It is one they have yet to start.
pub(crate) const NOT_STARTED: &str = "This card needs you.";

/// Why a card needs the founder, in plain words.
pub(crate) fn needs_you_reason(state: &BoardState, card: &Card) -> String {
    let id = card.id;
    if let Some(p) = state.gates.get(&id).and_then(|g| g.pending.as_ref()) {
        return format!("Needs your approval: {}", p.explanation);
    }
    if let Some(e) = state.timelines.get(&id).and_then(|t| t.last()).filter(|e| matches!(e.kind, TimelineKind::Recovered | TimelineKind::EnvironmentProblem)) {
        return e.text.clone();
    }
    if state.stage_of(card) == Stage::Review {
        if let Some(pr) = crate::pr::pull_request_of(state, id).filter(|p| p.followed == crate::ports::PullState::Closed) {
            return format!("Its pull request #{} was closed on GitHub without merging. Reopen it there, or move the card back to a build step.", pr.number);
        }
    }
    let run_reason = state.runs.get(&id).and_then(|r| r.reason.clone());
    match (card.status, state.stage_of(card)) {
        (Status::Failed, _) => run_reason.unwrap_or_else(|| "A run failed. Open the card to see why.".into()),
        (_, Stage::Plan) if state.plans.get(&id).is_some_and(|p| p.state == PlanState::Proposed) => {
            "A plan is ready for you to approve.".into()
        }
        (_, Stage::Prove) => {
            let record = state.proving.get(&id);
            if let Some(stopped) = record.and_then(|p| p.stopped.clone()) {
                return stopped;
            }
            let passed = record.and_then(|p| p.runs.last()).is_some_and(|r| {
                r.passed && !r.superseded && r.checks.iter().all(|c| c.status == ResultStatus::Passed)
            });
            let open = crate::proving::unproved_criteria(state, id);
            if passed && open.is_empty() {
                "Checks passed with every criterion proved: ready to send to review.".into()
            } else if passed {
                format!(
                    "Checks passed but criteria {} are not proved: prove them or send to review with your approval.",
                    open.iter().map(u32::to_string).collect::<Vec<_>>().join(", ")
                )
            } else {
                "The Checks need you.".into()
            }
        }
        (_, _) if card.kind == CardKind::Retro => "A Retro proposes a change for you to approve or reject.".into(),
        _ => run_reason.unwrap_or_else(|| NOT_STARTED.into()),
    }
}

impl Engine {
    /// Put right whatever a crash left Running. Saves only when something changed.
    pub(crate) fn recover(&mut self) -> Result<(), EngineError> {
        let mut next = self.state.clone();
        let lost: Vec<CardId> = next
            .cards
            .iter()
            .filter(|c| c.kind != CardKind::Spec)
            .filter(|c| {
                let run = next.runs.get(&c.id).map(|r| r.state);
                let waiting_at_gate = next.gates.get(&c.id).is_some_and(|g| g.pending.is_some());
                c.status == Status::Running
                    || run == Some(RunState::Running)
                    || (run == Some(RunState::NeedsApproval) && !waiting_at_gate)
            })
            .map(|c| c.id)
            .collect();
        let turn_lost = next.orchestrator.working;
        let setup_lost = next.setup.as_mut().is_some_and(crate::setup::SetupDraft::recover);
        let limited = self.recover_limited(&mut next);
        if lost.is_empty() && !turn_lost && !setup_lost && !limited {
            return Ok(());
        }
        if turn_lost {
            next.orchestrator.return_batch();
            next.orchestrator.working = false;
            // Counted like a failed turn, so it tries again by itself but not for ever.
            next.orchestrator.failures += 1;
            next.orchestrator.last_turn_at = Some(self.ports.clock.now_unix());
            if next.orchestrator.wakes.is_empty() {
                self.wake_for(&mut next, "The app closed during your last turn. Look at the board and carry on.".into(), false);
            }
            next.orchestrator.failure = Some("The app closed while the Orchestrator was working. Fix: write to it again.".into());
        }
        for card in lost {
            if next.runs.get(&card).is_some_and(|r| r.brief.is_some()) {
                let text = format!("Card #{card}: the app closed while its Worker was running, so the session is lost.");
                self.wake_for(&mut next, text, false);
            }
            if let Some(c) = next.cards.iter_mut().find(|c| c.id == card) {
                c.status = Status::Failed;
            }
            if let Some(r) = next.runs.get_mut(&card) {
                if matches!(r.state, RunState::Running | RunState::NeedsApproval) {
                    r.state = RunState::Failed;
                    r.reason = Some(RECOVERED_TEXT.into());
                }
            }
            self.record(&mut next, card, TimelineKind::Recovered, RECOVERED_TEXT);
        }
        self.commit(next)?;
        Ok(())
    }

    /// `NeedsYou` events for cards that entered Needs you or Failed since the last call.
    /// Dispatches and the shell's finishers call this, so a notice is raised once per entry.
    pub(crate) fn notices(&mut self) -> Vec<Event> {
        let now = attention(&self.state);
        let events = now
            .iter()
            .filter(|id| !self.notified.contains(id))
            .filter_map(|id| self.state.cards.iter().find(|c| c.id == *id))
            .map(|c| Event::NeedsYou { card: c.id, reason: needs_you_reason(&self.state, c) })
            .collect();
        self.notified = now;
        events
    }

    /// Notices not yet raised, for a client that polls (the shell's loops call this).
    pub fn needs_you_events(&mut self) -> Vec<Event> {
        self.notices()
    }
}
