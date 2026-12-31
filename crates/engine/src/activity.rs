//! The cost and activity ledger: what the agents spent and did, derived from the run ledger,
//! the run records, the Proving runs and the card timelines. `Engine::activity()` is the one
//! read accessor; nothing here changes the board except `Engine::ledger_push`, which the run
//! and plan finishers call once per finished agent run.

use serde::{Deserialize, Serialize};

use crate::{BoardState, CardId, CardKind, Engine, Phase, Status, TimelineKind};

const DAY: u64 = 86_400;
/// What kind of agent run a ledger entry is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LedgerKind {
    /// A build run (start, resume or rebuild after a failed proving).
    Build,
    /// A planning run.
    Plan,
    /// The criteria judge of a Proving run, in ledgers from before the reviewer did its work.
    Judge,
    /// The agent that reads a step's `check` lines.
    Checklist,
    /// The reviewer of a Proving run.
    Review,
    /// A Retro.
    Retro,
}

/// One finished agent run. Cost and turns are what this run added.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct LedgerEntry {
    pub card: CardId,
    /// When the run ended (unix seconds, from the injected clock).
    pub at: u64,
    pub kind: LedgerKind,
    pub cost_usd: f64,
    pub turns: u32,
    /// Wall time from the run's start entry on the timeline to its end.
    pub secs: u64,
}

/// A card that is running right now, and since when.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RunningCard {
    pub card: CardId,
    /// When the current run started, from the timeline.
    pub started_at: Option<u64>,
}

/// Spend in US dollars. Days are the founder's own; this week is the last seven
/// days including today. Spend from before the ledger existed counts in `total` only.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Spend {
    pub today: f64,
    pub this_week: f64,
    pub total: f64,
}

/// What one card cost.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CardActivity {
    pub card: CardId,
    pub title: String,
    pub phase: Phase,
    pub cost_usd: f64,
    pub turns: u32,
    /// Finished agent runs (builds and plans).
    pub agent_runs: u32,
    pub proving_runs: u32,
}

/// Everything the activity screen shows.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Activity {
    pub running: Vec<RunningCard>,
    pub spend: Spend,
    /// Cards that spent or ran anything, most expensive first.
    pub cards: Vec<CardActivity>,
}

impl Engine {
    /// Record one finished agent run in the ledger. `cost_usd` and `turns` are what the run added.
    pub(crate) fn ledger_push(&self, next: &mut BoardState, card: CardId, kind: LedgerKind, cost_usd: f64, turns: u32) {
        let at = self.ports.clock.now_unix();
        let started = next
            .timelines
            .get(&card)
            .and_then(|t| t.iter().rev().find(|e| e.kind == TimelineKind::RunStarted).map(|e| e.at))
            .unwrap_or(at);
        next.ledger.push(LedgerEntry { card, at, kind, cost_usd: cost_usd.max(0.0), turns, secs: at.saturating_sub(started) });
    }

    /// What is running and what the whole board spent, at the clock's now.
    pub fn activity(&self) -> Activity {
        let state = &self.state;
        let now = self.ports.clock.now_unix();
        let offset = self.ports.clock.utc_offset_secs();
        let day_of = |at: u64| (at as i64 + offset).max(0) as u64 / DAY;
        let today = day_of(now);
        let week_start = today.saturating_sub(6);
        let cards = || state.cards.iter().filter(|c| c.kind != CardKind::Spec);

        let running = cards()
            .filter(|c| c.status == Status::Running)
            .map(|c| {
                let started_at = state.timelines.get(&c.id).and_then(|t| {
                    t.iter()
                        .rev()
                        .find(|e| matches!(e.kind, TimelineKind::RunStarted | TimelineKind::ProvingStarted))
                        .map(|e| e.at)
                });
                RunningCard { card: c.id, started_at }
            })
            .collect();

        let mut spend = Spend { today: 0.0, this_week: 0.0, total: 0.0 };
        for e in state.ledger.iter() {
            let day = day_of(e.at);
            if day == today {
                spend.today += e.cost_usd;
            }
            if day >= week_start && day <= today {
                spend.this_week += e.cost_usd;
            }
        }

        let mut per_card = vec![];
        for c in cards() {
            let entries: Vec<&LedgerEntry> = state.ledger.iter().filter(|e| e.card == c.id).collect();
            let record = state.runs.get(&c.id);
            let of = |k: LedgerKind| entries.iter().filter(move |e| e.kind == k);
            let build_cost: f64 = of(LedgerKind::Build).map(|e| e.cost_usd).sum();
            let build_turns: u32 = of(LedgerKind::Build).map(|e| e.turns).sum();
            let plan_cost: f64 = of(LedgerKind::Plan).map(|e| e.cost_usd).sum();
            let plan_turns: u32 = of(LedgerKind::Plan).map(|e| e.turns).sum();
            // Spend from before the ledger existed has a run record but no dated entry.
            let side_cost: f64 = of(LedgerKind::Judge).chain(of(LedgerKind::Checklist)).chain(of(LedgerKind::Review)).chain(of(LedgerKind::Retro)).map(|e| e.cost_usd).sum();
            let older = (record.map(|r| r.cost_usd).unwrap_or(0.0) - build_cost).max(0.0);
            let cost_usd = build_cost + plan_cost + side_cost + older;
            let turns = plan_turns + record.map(|r| r.turns).unwrap_or(0).max(build_turns);
            let proving_runs = state.proving.get(&c.id).map(|p| p.runs.len() as u32).unwrap_or(0);
            if entries.is_empty() && cost_usd == 0.0 && proving_runs == 0 {
                continue;
            }
            per_card.push(CardActivity {
                card: c.id,
                title: c.title.clone(),
                phase: c.phase.clone(),
                cost_usd,
                turns,
                agent_runs: entries.len() as u32,
                proving_runs,
            });
        }
        spend.total = per_card.iter().map(|c| c.cost_usd).sum();
        per_card.sort_by(|a, b| {
            b.cost_usd.partial_cmp(&a.cost_usd).unwrap_or(std::cmp::Ordering::Equal).then(a.card.cmp(&b.card))
        });

        Activity { running, spend, cards: per_card }
    }
}
