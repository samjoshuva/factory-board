//! Where a card came from, and the number people see for it.
//!
//! A card's [`CardId`] is the board's own key. What the Source calls it (`#12`, `ACME-12`) is kept
//! on the card in [`CardOrigin`], with `L-n` for a card made on the board. Nothing reads a card's
//! id to decide what it is.

use std::collections::BTreeMap;

use crate::{BoardState, Card, CardId, CardOrigin, LOCAL_ID_BASE};

/// The origin of a card made on the board, numbered `L-{n}`.
pub(crate) fn board_origin(n: u64) -> CardOrigin {
    CardOrigin { source: crate::BOARD_SOURCE.into(), key: String::new(), label: format!("L-{n}"), url: None }
}

/// The origin of a pull request's Review card. It is GitHub's thing, not one made on the board.
pub(crate) fn pull_origin(number: CardId, url: &str) -> CardOrigin {
    CardOrigin { source: crate::GITHUB_SOURCE.into(), key: number.to_string(), label: format!("#{number}"), url: Some(url.to_string()) }
}

/// The origin of a GitHub issue's card.
pub(crate) fn issue_origin(number: CardId, repo: Option<&str>) -> CardOrigin {
    CardOrigin {
        source: crate::GITHUB_SOURCE.into(),
        key: number.to_string(),
        label: format!("#{number}"),
        url: repo.map(|r| format!("https://github.com/{r}/issues/{number}")),
    }
}

/// The origin of a card saved before origins were recorded, or added with none, when it can be
/// told. This is the one place that reads a card's number: the rule older boards were written under.
pub(crate) fn legacy_origin(state: &BoardState, card: &Card) -> Option<CardOrigin> {
    let id = card.id;
    if let Some(pr) = state.pull_requests.get(&id) {
        return Some(pull_origin(id, &pr.url));
    }
    if id >= LOCAL_ID_BASE {
        return Some(board_origin(id - LOCAL_ID_BASE));
    }
    let mirrored = state.github.issues.contains_key(&id);
    // Before the reserved space, an Idea with no mirror was captured with no repo connected. It
    // showed as `#n` until the first pull moved it.
    if state.github.local_cards.contains(&id) || (card.kind == crate::CardKind::Idea && !mirrored) {
        return Some(CardOrigin { source: crate::BOARD_SOURCE.into(), key: String::new(), label: format!("#{id}"), url: None });
    }
    mirrored.then(|| issue_origin(id, state.github.repo.as_deref()))
}

impl BoardState {
    /// Give every card with no origin the one it was made with. Runs on every save and load.
    pub(crate) fn settle_origins(&mut self) {
        let found: BTreeMap<CardId, CardOrigin> =
            self.cards.iter().filter(|c| c.origin.source.is_empty()).filter_map(|c| Some((c.id, legacy_origin(self, c)?))).collect();
        if found.is_empty() {
            return;
        }
        for c in &mut self.cards {
            if let Some(origin) = found.get(&c.id) {
                c.origin = origin.clone();
            }
        }
    }

    /// The number people see for a card: `#12`, `ACME-12`, `L-3`.
    pub fn ref_of(&self, card: CardId) -> String {
        match self.cards.iter().find(|c| c.id == card) {
            Some(c) if !c.origin.label.is_empty() => c.origin.label.clone(),
            _ => format!("#{card}"),
        }
    }

    /// The number as part of a branch or folder name: `12`, `ACME-12`, `L-3`.
    pub(crate) fn short_ref(&self, card: CardId) -> String {
        let clean = |label: &str| -> String {
            label.chars().filter(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_')).collect()
        };
        let short = clean(&self.ref_of(card));
        let taken = self.cards.iter().any(|c| c.id != card && clean(&c.origin.label) == short);
        match (short.is_empty(), taken) {
            (true, _) => card.to_string(),
            (false, true) => format!("{short}-{card}"),
            (false, false) => short,
        }
    }

    /// The branch a card's work is on: the one its run recorded, else the one it would get.
    pub(crate) fn branch_of(&self, card: CardId) -> String {
        self.runs
            .get(&card)
            .and_then(|r| r.branch.clone())
            .unwrap_or_else(|| format!("factory/card-{}", self.short_ref(card)))
    }

    /// Text for a person: `#<id>` of a card that people know by another number is written as that.
    pub(crate) fn name_cards(&self, text: &str) -> String {
        let mut named = text.to_string();
        let mut others: Vec<(&Card, String)> = self
            .cards
            .iter()
            .filter(|c| !c.origin.label.is_empty())
            .map(|c| (c, format!("#{}", c.id)))
            .filter(|(c, as_id)| c.origin.label != *as_id)
            .collect();
        // Longest first, so that one id which starts another is not cut in half.
        others.sort_by_key(|(_, as_id)| std::cmp::Reverse(as_id.len()));
        for (card, as_id) in others {
            named = named.replace(&as_id, &card.origin.label);
        }
        named
    }

    /// The next `L-n` and the id that goes with it, for a card made on the board.
    pub(crate) fn next_local(&self) -> (CardId, u64) {
        let used = self.cards.iter().filter_map(|c| c.origin.label.strip_prefix("L-")?.parse::<u64>().ok());
        let ids = self.cards.iter().map(|c| c.id).chain(self.github.local_cards.iter().copied()).filter(|id| *id < crate::KEYED_ID_BASE);
        let n = used.chain(ids.filter_map(|id| id.checked_sub(LOCAL_ID_BASE))).max().unwrap_or(0) + 1;
        (LOCAL_ID_BASE + n, n)
    }
}
