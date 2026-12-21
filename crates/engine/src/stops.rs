//! How often each Card waited on the founder, and what a delivered Card costs and takes.
//! A stop is recorded where the board is saved ([`Engine::commit`]), so every way a Card can
//! come to wait is counted without each one saying so.

use std::collections::{BTreeMap, BTreeSet};

use serde::{Deserialize, Serialize};

use crate::orchestrator::Addressee;
use crate::placement::Stage;
use crate::{BoardState, Card, CardId, CardKind, Engine, FailureClass, Phase, PlanState, Status, TimelineKind};

const DAY: u64 = 86_400;

/// What a Card waited on the founder for.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum StopKind {
    PlanApproval,
    Question,
    /// The guard blocked an action and asks.
    Guard,
    Environment,
    /// The Project is not ready for this Card.
    Readiness,
    /// The work is not cleared to go on: it is sent to review by a person or not at all.
    SendToReview,
    /// Work in an approval phase: to approve and merge.
    Merge,
    /// A person's task or wait step.
    YourTask,
    /// A run or check failed, or a limit was reached.
    Failure,
    Other,
}

/// One stretch of waiting on the founder.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Stop {
    pub kind: StopKind,
    pub phase: Phase,
    pub started: u64,
    /// Unset while the Card still waits.
    #[serde(default)]
    pub ended: Option<u64>,
}

/// A stop as the Card page shows it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CardStop {
    pub kind: StopKind,
    pub phase: Phase,
    pub started: u64,
    pub waited_secs: u64,
    pub open: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct StopKindCount {
    pub kind: StopKind,
    pub count: u32,
    pub waited_secs: u64,
}

/// The figures for one range of days. Costs are the agents' own estimates, not an invoice.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct DeliveryFigures {
    /// Ideas and Tickets that reached Done in the range.
    pub delivered: u32,
    /// Everything spent on Cards in the range, delivered or not.
    pub cost_usd: f64,
    /// `None` when nothing was delivered.
    pub cost_per_delivered_usd: Option<f64>,
    /// Capture to Done, over the delivered Cards.
    pub avg_secs_to_delivered: Option<u64>,
    /// When stops began to be counted; `None` before the board was first saved.
    pub stops_since: Option<u64>,
    /// Stops that began in the range.
    pub stops: u32,
    /// Stops over the Cards delivered since stops were counted; `None` when there is none.
    pub stops_per_delivered: Option<f64>,
    /// The most frequent first.
    pub kinds: Vec<StopKindCount>,
}

/// What `card` waits on the founder for right now, if anything.
fn stop_of(state: &BoardState, card: &Card) -> Option<StopKind> {
    let stage = state.stage_of(card);
    if stage == Stage::Done || matches!(card.status, Status::Later | Status::Blocked) {
        return None;
    }
    if state.orchestrator.questions.iter().any(|q| q.card == card.id && q.to == Addressee::Founder && q.open()) {
        return Some(StopKind::Question);
    }
    if state.gates.get(&card.id).is_some_and(|g| g.pending.is_some()) {
        return Some(StopKind::Guard);
    }
    let carried = state.carries.values().any(|tickets| tickets.contains(&card.id));
    match card.status {
        Status::Running | Status::Later | Status::Blocked => None,
        Status::NeedsYou | Status::Failed => Some(match stage {
            Stage::Plan if state.plans.get(&card.id).is_some_and(|p| p.state == PlanState::Proposed) => StopKind::PlanApproval,
            Stage::Review => StopKind::Merge,
            Stage::Task => StopKind::YourTask,
            Stage::Build if card.status == Status::NeedsYou && waits_for_approval(state, card) => StopKind::PlanApproval,
            _ => match state.proving.get(&card.id).and_then(|p| p.runs.last()).filter(|r| !r.superseded) {
                Some(run) if stage == Stage::Prove && run.failure == Some(FailureClass::Environment) => StopKind::Environment,
                Some(run) if stage == Stage::Prove && run.held_for_review => StopKind::SendToReview,
                Some(run) if stage == Stage::Prove && !run.passed => StopKind::Failure,
                _ if card.status == Status::Failed => StopKind::Failure,
                _ => StopKind::Other,
            },
        }),
        Status::Idle if state.usage.held.get(&card.id).is_some_and(|h| !h.waits.is_empty()) => Some(StopKind::Readiness),
        // The board merges it by itself unless something there needs the founder.
        Status::Idle if state.auto_merge_of(card.id).is_some_and(|a| !a.needs_person) => None,
        Status::Idle => match stage {
            // A Ticket that ships in a pull request waits on that Card's approval, not its own.
            Stage::Review if !carried => Some(StopKind::Merge),
            Stage::Task => Some(StopKind::YourTask),
            _ => None,
        },
    }
}

/// The work in a step you approve is done and only your word is missing.
fn waits_for_approval(state: &BoardState, card: &Card) -> bool {
    state.leaves_waiting(card) && state.runs.get(&card.id).is_some_and(|r| r.state == crate::RunState::Completed && !r.check_due)
}

impl BoardState {
    /// Open a stop for each Card that began to wait, and close those that no longer do.
    pub(crate) fn record_stops(&mut self, now: u64) {
        self.stops_since.get_or_insert(now);
        let waiting: BTreeMap<CardId, (StopKind, Phase)> =
            self.cards.iter().filter_map(|c| Some((c.id, (stop_of(self, c)?, c.phase.clone())))).collect();
        for (card, stops) in &mut self.stops {
            if let Some(open) = stops.last_mut().filter(|s| s.ended.is_none()) {
                if waiting.get(card).is_none_or(|(kind, phase)| *kind != open.kind || *phase != open.phase) {
                    open.ended = Some(now);
                }
            }
        }
        for (card, (kind, phase)) in waiting {
            let stops = self.stops.entry(card).or_default();
            if stops.last().is_none_or(|s| s.ended.is_some()) {
                stops.push(Stop { kind, phase, started: now, ended: None });
            }
        }
    }
}

/// When a Card that is Done got there.
fn delivered_at(state: &BoardState, card: &Card) -> Option<u64> {
    if !card.phase.is_done() {
        return None;
    }
    state.timelines.get(&card.id)?.iter().rev().find_map(|e| match &e.kind {
        TimelineKind::Moved { to, .. } if to.is_done() => Some(e.at),
        _ => None,
    })
}

impl Engine {
    pub(crate) fn card_stops(&self, card: CardId) -> Vec<CardStop> {
        let now = self.ports.clock.now_unix();
        self.state
            .stops
            .get(&card)
            .into_iter()
            .flatten()
            .map(|s| CardStop {
                kind: s.kind,
                phase: s.phase.clone(),
                started: s.started,
                waited_secs: s.ended.unwrap_or(now).saturating_sub(s.started),
                open: s.ended.is_none(),
            })
            .collect()
    }

    /// Cost, time and stops over the last `days` days by the founder's clock, today included;
    /// `None` for everything on record.
    pub fn delivery_figures(&self, days: Option<u32>) -> DeliveryFigures {
        let state = &self.state;
        let now = self.ports.clock.now_unix();
        let offset = self.ports.clock.utc_offset_secs();
        let day_of = |at: u64| (at as i64 + offset).max(0) as u64 / DAY;
        let first = days.map_or(0, |n| day_of(now).saturating_sub(u64::from(n.max(1)) - 1));
        let within = |at: u64| day_of(at) >= first;

        let delivered: Vec<(&Card, u64)> = state
            .cards
            .iter()
            .filter(|c| matches!(c.kind, CardKind::Idea | CardKind::Ticket))
            .filter_map(|c| delivered_at(state, c).filter(|at| within(*at)).map(|at| (c, at)))
            .collect();
        let count = delivered.len() as u32;
        let cost_usd: f64 = state.ledger.iter().filter(|e| within(e.at)).map(|e| e.cost_usd).sum();
        let avg_secs_to_delivered = (count > 0)
            .then(|| delivered.iter().map(|(c, at)| at.saturating_sub(c.created_at)).sum::<u64>() / u64::from(count));

        let mut kinds: BTreeMap<StopKind, (u32, u64)> = BTreeMap::new();
        for stop in state.stops.values().flatten().filter(|s| within(s.started)) {
            let entry = kinds.entry(stop.kind).or_default();
            entry.0 += 1;
            entry.1 += stop.ended.unwrap_or(now).saturating_sub(stop.started);
        }
        let stops: u32 = kinds.values().map(|k| k.0).sum();
        // Cards delivered before counting began would make the figure look better than it is.
        let counted: BTreeSet<CardId> = delivered
            .iter()
            .filter(|(_, at)| state.stops_since.is_some_and(|since| *at >= since))
            .map(|(c, _)| c.id)
            .collect();
        let mut kinds: Vec<StopKindCount> =
            kinds.into_iter().map(|(kind, (count, waited_secs))| StopKindCount { kind, count, waited_secs }).collect();
        kinds.sort_by(|a, b| b.count.cmp(&a.count).then(b.waited_secs.cmp(&a.waited_secs)));

        DeliveryFigures {
            delivered: count,
            cost_usd,
            cost_per_delivered_usd: (count > 0).then(|| cost_usd / f64::from(count)),
            avg_secs_to_delivered,
            stops_since: state.stops_since,
            stops,
            stops_per_delivered: (!counted.is_empty()).then(|| f64::from(stops) / counted.len() as f64),
            kinds,
        }
    }
}
