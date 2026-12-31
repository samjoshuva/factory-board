//! What went wrong on a board, by cause, read from its records. Each cause has a `key` the board
//! sets from facts (which Check, which guard rule), so the same mistake on two cards is seen as one,
//! and no agent is asked to count. Also the figures a change is measured by.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use crate::faults::slug;
use crate::{BoardState, Card, CardId, CardKind, Cause, Fault, TimelineKind};

/// One time a cause was seen on a card.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct Seen {
    pub key: String,
    /// The cause in plain words.
    pub what: String,
    pub card: CardId,
    pub at: u64,
    pub text: String,
}

/// A cause and every time it was seen.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct Found {
    pub folder: String,
    pub key: String,
    pub what: String,
    pub cards: Vec<CardId>,
    pub seen: Vec<Seen>,
}

/// What a failure's key means to a person.
fn words(f: &Fault) -> String {
    let source = f.source.split(", criterion ").next().unwrap_or_default();
    let (kind, rest) = f.key.split_once(':').unwrap_or((&f.key, ""));
    let end = rest.rsplit(':').next().unwrap_or_default();
    match (kind, end) {
        ("check", "time") => format!("{source} ran out of time"),
        ("check", "start") => format!("{source} could not start"),
        ("check", "base") => format!("{source} fails on the base branch too"),
        ("proof", "setup") => format!("The proof \"{source}\" could not run"),
        ("proof", _) => format!("The proof \"{source}\" failed"),
        ("service", _) => format!("{source} did not start"),
        ("criterion", "wrong") => "The reviewer found that a criterion was not met".into(),
        ("criterion", _) => "The reviewer could not see that a criterion was met".into(),
        ("line", _) => "A line of a step's check did not hold".into(),
        ("review", "test") => "The reviewer found a test that proves nothing".into(),
        ("review", "behaviour") => "The reviewer found wrong behaviour".into(),
        ("review", _) => "The reviewer gave no answer".into(),
        ("commit", _) => "The work was not committed".into(),
        ("checks", _) => "There was no Check to run".into(),
        _ => format!("{source} failed"),
    }
}

/// The guard's own line on the timeline: the rule that refused, and the program or tool.
fn guard(text: &str) -> Option<(String, String)> {
    let rest = text.strip_prefix("Blocked ")?;
    let (rule, action) = match rest.strip_prefix("at ") {
        Some(r) => r.split_once(": ")?,
        None => rest.strip_prefix('(')?.split_once("): ")?,
    };
    let tool = action.split_whitespace().next().unwrap_or_default().rsplit('/').next().unwrap_or_default().trim_end_matches('.');
    Some((format!("guard:{}:{}", slug(rule), slug(tool)), format!("The guard refused {tool} ({rule})")))
}

/// Everything that went wrong on a card, oldest first.
pub(super) fn seen(state: &BoardState, card: &Card) -> Vec<Seen> {
    let mut out = vec![];
    let mut add = |key: String, what: String, at: u64, text: &str| out.push(Seen { key, what, card: card.id, at, text: text.into() });
    for run in state.proving.get(&card.id).into_iter().flat_map(|p| &p.runs) {
        // A fault of the board itself is not one a Project can put right.
        for f in run.faults.iter().filter(|f| !f.key.starts_with("board:")) {
            let gone = f.fixed_by.map(|n| format!(" (Gone in run {n}.)")).unwrap_or_default();
            let kind = if f.cause == Cause::Setup { "Setup" } else { &f.source };
            add(f.key.clone(), words(f), run.at, &format!("{kind}: {}{gone}", f.reason));
        }
    }
    for e in state.timelines.get(&card.id).into_iter().flatten() {
        match e.kind {
            TimelineKind::GateBlocked => {
                if let Some((key, what)) = guard(&e.text) {
                    add(key, what, e.at, &e.text);
                }
            }
            TimelineKind::MergeRefused => {
                let over = if crate::pr::over_conflicts(&e.text) { ("merge:conflict", "over conflicts") } else { ("merge:refused", "for another reason") };
                add(over.0.into(), format!("GitHub refused a merge {}", over.1), e.at, &e.text);
            }
            TimelineKind::PlanDenied => add("sent-back:plan".into(), "You sent a plan back".into(), e.at, &e.text),
            // Conflicts are counted where GitHub refused the merge.
            TimelineKind::ChangesRequested if !crate::pr::over_conflicts(&e.text) => {
                add("sent-back:review".into(), "You sent finished work back".into(), e.at, &e.text)
            }
            _ => {}
        }
    }
    out.sort_by_key(|s| s.at);
    out
}

/// One pull request and the cards it carries record the same refusal: it counts once.
fn counts(card: &Card, key: &str) -> bool {
    match card.kind {
        CardKind::Spec | CardKind::Retro => false,
        CardKind::Review => key.starts_with("merge:"),
        _ => !key.starts_with("merge:"),
    }
}

/// The causes seen after `after(folder, key)`, the one on the most cards first. `None` leaves the
/// cause out. A Codebase's causes are its own.
pub(super) fn find(state: &BoardState, folder: impl Fn(CardId) -> String, after: impl Fn(&str, &str) -> Option<u64>) -> Vec<Found> {
    let mut by: BTreeMap<(String, String), Vec<Seen>> = BTreeMap::new();
    for card in &state.cards {
        let folder = folder(card.id);
        for s in seen(state, card).into_iter().filter(|s| counts(card, &s.key)) {
            if after(&folder, &s.key).is_some_and(|t| s.at > t) {
                by.entry((folder.clone(), s.key.clone())).or_default().push(s);
            }
        }
    }
    let mut out: Vec<Found> = by
        .into_iter()
        .map(|((folder, key), mut seen)| {
            seen.sort_by_key(|s| s.at);
            let mut cards: Vec<CardId> = seen.iter().map(|s| s.card).collect();
            cards.sort_unstable();
            cards.dedup();
            Found { folder, key, what: seen[0].what.clone(), cards, seen }
        })
        .collect();
    out.sort_by(|a, b| (b.cards.len(), b.seen.len()).cmp(&(a.cards.len(), a.seen.len())));
    out
}

/// What the board counts over some delivered cards.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct Figures {
    /// Cards delivered.
    pub cards: u32,
    /// Of these, the ones that could have met the cause: the Check ran, the proof was asked for.
    pub could: u32,
    /// Of these, the ones that did.
    pub met: u32,
    /// Cards that went through the Checks, and those that passed the first time.
    pub checked: u32,
    pub first_time: u32,
    /// Times a card stopped for a person.
    pub stops: u32,
}

/// Whether the mistake could have happened on this card at all.
fn could_meet(state: &BoardState, card: CardId, key: &str) -> bool {
    let runs = state.proving.get(&card).map(|p| p.runs.as_slice()).unwrap_or(&[]);
    let mut parts = key.split(':');
    let (kind, name) = (parts.next().unwrap_or_default(), parts.next().unwrap_or_default());
    match kind {
        "check" => runs.iter().any(|r| r.checks.iter().any(|c| slug(&c.name) == name)),
        "proof" => runs.iter().any(|r| r.proofs.iter().any(|p| slug(p.name.split(", criterion ").next().unwrap_or_default()) == name)),
        "line" => runs.iter().any(|r| r.checklist.iter().any(|l| slug(&l.item) == name)),
        "guard" => state.runs.contains_key(&card),
        "merge" | "sent-back" => true,
        _ => !runs.is_empty(),
    }
}

/// The figures for `key` over these cards.
pub(super) fn figures(state: &BoardState, cards: &[CardId], key: &str) -> Figures {
    let mut out = Figures::default();
    for card in state.cards.iter().filter(|c| cards.contains(&c.id)) {
        let met = seen(state, card).iter().any(|s| s.key == key);
        let first = state.proving.get(&card.id).and_then(|p| p.runs.first());
        out.cards += 1;
        out.met += u32::from(met);
        out.could += u32::from(met || could_meet(state, card.id, key));
        out.checked += u32::from(first.is_some());
        out.first_time += u32::from(first.is_some_and(|r| r.passed));
        out.stops += state.stops.get(&card.id).map_or(0, |s| s.len() as u32);
    }
    out
}

/// The cards delivered, with when, oldest first.
pub(super) fn delivered(state: &BoardState) -> Vec<(CardId, u64)> {
    let work = state.cards.iter().filter(|c| matches!(c.kind, CardKind::Idea | CardKind::Ticket));
    let mut out: Vec<(CardId, u64)> = work.filter_map(|c| Some((c.id, crate::stops::delivered_at(state, c)?))).collect();
    out.sort_by_key(|(_, at)| *at);
    out
}

/// What the figures say about a change.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Verdict {
    /// The mistake happens less, and nothing else is worse.
    Keep,
    /// The mistake happens as often or more, or something else is worse.
    Revert,
    /// No card since could have met the mistake.
    NotEnoughData,
}

pub(super) fn judge(before: &Figures, after: &Figures) -> Verdict {
    if after.could == 0 {
        return Verdict::NotEnoughData;
    }
    let share = |n: u32, of: u32| (of > 0).then(|| f64::from(n) / f64::from(of));
    let grew = |a: Option<f64>, b: Option<f64>| matches!((a, b), (Some(a), Some(b)) if b > a);
    let less = after.met == 0 || grew(share(after.met, after.could), share(before.met, before.could));
    let first_worse = grew(share(after.first_time, after.checked), share(before.first_time, before.checked));
    let stops_worse = grew(share(before.stops, before.cards), share(after.stops, after.cards));
    if less && !first_worse && !stops_worse { Verdict::Keep } else { Verdict::Revert }
}
