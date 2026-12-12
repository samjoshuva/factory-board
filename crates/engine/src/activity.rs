//! The cost and activity ledger: what the agents spent and did, derived from the run ledger,
//! the run records, the Proving runs and the card timelines. `Engine::activity()` is the one
//! read accessor; nothing here changes the board except `Engine::ledger_push`, which the run
//! and plan finishers call once per finished agent run.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use crate::{BoardState, CardId, CardKind, Engine, Phase, ResultStatus, Status, TimelineKind};

const DAY: u64 = 86_400;
/// Days shown in `runs_per_day`.
pub const DAYS_SHOWN: u64 = 14;
/// Progress lines shown per running card.
const PROGRESS_SHOWN: usize = 3;

/// What kind of agent run a ledger entry is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LedgerKind {
    /// A build run (start, resume or rebuild after a failed proving).
    Build,
    /// A planning run.
    Plan,
    /// The criteria judge of a Proving run.
    Judge,
    /// The checklist scorer of a Proving run.
    Checklist,
    /// The reviewer of a Proving run.
    Review,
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

/// A card that is running right now, with its latest progress lines.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RunningCard {
    pub card: CardId,
    pub title: String,
    pub phase: Phase,
    /// When the current run started, from the timeline.
    pub started_at: Option<u64>,
    /// The last few progress lines, oldest first.
    pub progress: Vec<String>,
}

/// Spend in US dollars. Days are the founder's own; this week is the last seven
/// days including today. Spend from before the ledger existed counts in `total` only.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Spend {
    pub today: f64,
    pub this_week: f64,
    pub total: f64,
}

/// Seconds a card spent in one phase (summed over every visit; the current phase runs to now).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PhaseTime {
    pub phase: Phase,
    pub secs: u64,
}

/// What one card cost and how long it took.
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
    pub phase_secs: Vec<PhaseTime>,
}

/// Runs on one day, by the founder's clock.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DayActivity {
    /// `YYYY-MM-DD`.
    pub day: String,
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
    /// The last 14 days, oldest first, today last.
    pub runs_per_day: Vec<DayActivity>,
    /// Checks passed over checks passed or failed, all Proving runs; `None` before any ran.
    /// Skipped Checks do not count.
    pub check_pass_rate: Option<f64>,
    /// The counts behind the rate.
    #[serde(default)]
    pub checks_passed: u32,
    #[serde(default)]
    pub checks_run: u32,
    /// Average seconds from capture to Shipped over Ideas and Tickets that shipped.
    pub avg_inbox_to_shipped_secs: Option<u64>,
}

/// `YYYY-MM-DD` for a count of days since 1970-01-01 (civil-from-days).
fn day_label(days: u64) -> String {
    let z = days as i64 + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1_460 + doe / 36_524 - doe / 146_096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = if m <= 2 { y + 1 } else { y };
    format!("{y:04}-{m:02}-{d:02}")
}

/// Seconds in each phase of a card, from its timeline, and when it was shipped (if it was).
/// The card starts in the phase it was first moved out of (Inbox for captured cards) at
/// `created_at`.
fn phase_times(state: &BoardState, card: &crate::Card, now: u64) -> (Vec<PhaseTime>, Option<u64>) {
    let moves: Vec<(u64, Phase, Phase)> = state
        .timelines
        .get(&card.id)
        .map(|t| {
            t.iter()
                .filter_map(|e| match &e.kind {
                    TimelineKind::Moved { from, to, .. } => Some((e.at, from.clone(), to.clone())),
                    _ => None,
                })
                .collect()
        })
        .unwrap_or_default();
    let mut secs: BTreeMap<Phase, u64> = BTreeMap::new();
    let mut phases: Vec<Phase> = vec![];
    let mut add = |phase: Phase, from: u64, to: u64| {
        if !phases.contains(&phase) {
            phases.push(phase.clone());
        }
        *secs.entry(phase).or_default() += to.saturating_sub(from);
    };
    let mut at = card.created_at;
    let mut shipped_at = None;
    match moves.first() {
        None => {
            if !card.phase.is_done() {
                add(card.phase.clone(), at, now);
            }
        }
        Some((_, first_from, _)) => {
            let mut current = first_from.clone();
            for (t, _, to) in &moves {
                add(current, at, *t);
                at = *t;
                current = to.clone();
                if to.is_done() {
                    shipped_at = Some(*t);
                }
            }
            if !current.is_done() {
                add(current, at, now);
            }
        }
    }
    let out = phases.into_iter().map(|p| PhaseTime { secs: secs[&p], phase: p }).collect();
    (out, shipped_at)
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

    /// Spend, runs, time per phase and pass rates over the whole board, at the clock's now.
    pub fn activity(&self) -> Activity {
        let state = &self.state;
        let now = self.ports.clock.now_unix();
        let offset = self.ports.clock.utc_offset_secs();
        let day_of = |at: u64| (at as i64 + offset).max(0) as u64 / DAY;
        let today = day_of(now);
        let week_start = today.saturating_sub(6);
        let cards = || state.cards.iter().filter(|c| c.kind != CardKind::Spec && !state.test_cards.contains_key(&c.id));

        let running = cards()
            .filter(|c| c.status == Status::Running)
            .map(|c| {
                let progress = state.runs.get(&c.id).map(|r| r.progress.as_slice()).unwrap_or(&[]);
                let skip = progress.len().saturating_sub(PROGRESS_SHOWN);
                let started_at = state.timelines.get(&c.id).and_then(|t| {
                    t.iter()
                        .rev()
                        .find(|e| matches!(e.kind, TimelineKind::RunStarted | TimelineKind::ProvingStarted))
                        .map(|e| e.at)
                });
                RunningCard {
                    card: c.id,
                    title: c.title.clone(),
                    phase: c.phase.clone(),
                    started_at,
                    progress: progress[skip..].to_vec(),
                }
            })
            .collect();

        let mut spend = Spend { today: 0.0, this_week: 0.0, total: 0.0 };
        for e in state.ledger.iter().filter(|e| !state.test_cards.contains_key(&e.card)) {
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
            let side_cost: f64 = of(LedgerKind::Judge).chain(of(LedgerKind::Checklist)).chain(of(LedgerKind::Review)).map(|e| e.cost_usd).sum();
            let older = (record.map(|r| r.cost_usd).unwrap_or(0.0) - build_cost).max(0.0);
            let cost_usd = build_cost + plan_cost + side_cost + older;
            let turns = plan_turns + record.map(|r| r.turns).unwrap_or(0).max(build_turns);
            let proving_runs = state.proving.get(&c.id).map(|p| p.runs.len() as u32).unwrap_or(0);
            if entries.is_empty() && cost_usd == 0.0 && proving_runs == 0 {
                continue;
            }
            let (phase_secs, _) = phase_times(state, c, now);
            per_card.push(CardActivity {
                card: c.id,
                title: c.title.clone(),
                phase: c.phase.clone(),
                cost_usd,
                turns,
                agent_runs: entries.len() as u32,
                proving_runs,
                phase_secs,
            });
        }
        spend.total = per_card.iter().map(|c| c.cost_usd).sum();
        per_card.sort_by(|a, b| {
            b.cost_usd.partial_cmp(&a.cost_usd).unwrap_or(std::cmp::Ordering::Equal).then(a.card.cmp(&b.card))
        });

        let runs_per_day = (0..DAYS_SHOWN)
            .map(|i| {
                let day = today.saturating_sub(DAYS_SHOWN - 1 - i);
                DayActivity {
                    day: day_label(day),
                    agent_runs: state.ledger.iter().filter(|e| day_of(e.at) == day && !state.test_cards.contains_key(&e.card)).count() as u32,
                    proving_runs: state
                        .proving
                        .iter()
                        .filter(|(id, _)| !state.test_cards.contains_key(id))
                        .flat_map(|(_, p)| p.runs.iter())
                        .filter(|r| day_of(r.at) == day)
                        .count() as u32,
                }
            })
            .collect();

        let (mut passed, mut failed) = (0u32, 0u32);
        for check in state.proving.iter().filter(|(id, _)| !state.test_cards.contains_key(id)).flat_map(|(_, p)| p.runs.iter()).flat_map(|r| r.checks.iter()) {
            match check.status {
                ResultStatus::Passed => passed += 1,
                ResultStatus::Failed => failed += 1,
                ResultStatus::Skipped => {}
            }
        }
        let check_pass_rate = (passed + failed > 0).then(|| passed as f64 / (passed + failed) as f64);

        let durations: Vec<u64> = cards()
            .filter(|c| matches!(c.kind, CardKind::Idea | CardKind::Ticket))
            .filter_map(|c| phase_times(state, c, now).1.map(|s| s.saturating_sub(c.created_at)))
            .collect();
        let avg_inbox_to_shipped_secs =
            (!durations.is_empty()).then(|| durations.iter().sum::<u64>() / durations.len() as u64);

        Activity { running, spend, cards: per_card, runs_per_day, check_pass_rate, checks_passed: passed, checks_run: passed + failed, avg_inbox_to_shipped_secs }
    }
}
