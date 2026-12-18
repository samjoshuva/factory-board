//! What the board does with a Source beyond closing items: statuses that follow cards, the
//! result of a finished card, cards whose item changed under them, and the Source's order.
//! Nothing here names a Source.

use std::collections::BTreeMap;

use crate::placement::Stage;
use crate::ports::{Created, NewItem, Source};
use crate::{
    BoardState, Capabilities, Card, CardId, CriterionState, Engine, EngineError, Event, ItemMeta, Lapse, LapseChoice,
    SentResult, Status, TimelineKind, WorkStatus, Write,
};

/// Longest result posted on an item.
const RESULT_MAX: usize = 3000;

/// Take out what must not leave this computer: paths on it and anything shaped like a key.
fn clean(text: &str) -> String {
    let word = |w: &str| {
        let bare = w.trim_matches(|c: char| "\"'`()[]{}<>,;:.".contains(c));
        let path = bare.starts_with('/') && bare[1..].contains('/')
            || bare.starts_with("~/")
            || bare.starts_with("file:")
            || bare.get(1..3) == Some(":\\");
        let key = bare.len() >= 24
            && !bare.contains("://")
            && bare.chars().all(|c| c.is_ascii_alphanumeric() || "_-=+".contains(c))
            && bare.chars().any(|c| c.is_ascii_digit())
            && bare.chars().any(|c| c.is_ascii_alphabetic());
        match (path, key) {
            (true, _) => w.replace(bare, "(a local file)"),
            (_, true) => w.replace(bare, "(removed)"),
            _ => w.to_string(),
        }
    };
    text.lines().map(|l| l.split(' ').map(word).collect::<Vec<_>>().join(" ")).collect::<Vec<_>>().join("\n")
}

/// The status a card's item should have where the card now stands, if the board writes one.
fn wanted(state: &BoardState, card: &Card) -> Option<WorkStatus> {
    // A parent is being worked on from the first of its children.
    if let Some(run) = state.spec_runs.get(&card.id).filter(|r| !r.ending) {
        return run.members.iter().any(|m| state.runs.contains_key(m)).then_some(WorkStatus::InProgress);
    }
    let stage = state.stage_of(card);
    if let Some(flow) = state.flow_of(card) {
        let at = flow.index_of(card.phase.as_str());
        let named = at.and_then(|i| flow.phases[i].task_status.as_deref()).or(flow.task_status.as_deref());
        if let Some(named) = named {
            return WorkStatus::parse(named);
        }
    }
    match stage {
        Stage::Inbox | Stage::Lost => None,
        Stage::Queued => Some(WorkStatus::Todo),
        Stage::Plan | Stage::Build | Stage::Prove | Stage::Task | Stage::Wait => Some(WorkStatus::InProgress),
        Stage::Review => Some(WorkStatus::Review),
        Stage::Done => Some(WorkStatus::Done),
    }
}

impl BoardState {
    /// What a Source is told to make for a card.
    pub(crate) fn new_item(&self, title: &str, text: &str, parent: Option<CardId>, even_if_same_name: bool) -> NewItem {
        let label = match &self.github.import_filter.mode {
            crate::ImportMode::Labels(l) => l.first().cloned(),
            _ => Some("factory".to_string()),
        };
        let parent = parent.filter(|p| self.cards.iter().any(|c| c.id == *p && !crate::sync::is_local(self, c)));
        NewItem {
            title: title.to_string(),
            text: text.to_string(),
            label,
            parent: parent.map(|p| self.key_of(p)),
            // The board's own number for the request, so a retry makes one item.
            once: format!("factory-{}-{title}", self.cards.len()),
            even_if_same_name,
        }
    }
}

impl Engine {
    /// What the Project's Source supports; nothing when it has none or it cannot be opened.
    pub(crate) fn source_capabilities(&self, state: &BoardState) -> Capabilities {
        if state.github.source != self.state.github.source {
            return Capabilities::default();
        }
        self.source().ok().flatten().map(|s| s.info().capabilities).unwrap_or_default()
    }

    /// Queue the status of every card whose stage changed. Only the latest one per item waits.
    pub(crate) fn push_statuses(&self, next: &mut BoardState) {
        if next.github.status_writes_off {
            return;
        }
        let Some(kind) = next.source_kind() else { return };
        let changes: Vec<(CardId, WorkStatus)> = next
            .cards
            .iter()
            .filter(|c| !crate::sync::is_local(next, c) && crate::source::held_by(c, kind))
            .filter_map(|c| {
                let told = next.github.told.get(&c.id).copied();
                let mut now = wanted(next, c)?;
                // Sent back to the queue from further on, it is still under way.
                if now == WorkStatus::Todo && matches!(told, Some(WorkStatus::InProgress | WorkStatus::Review)) {
                    now = WorkStatus::InProgress;
                }
                (told != Some(now)).then_some((c.id, now))
            })
            .collect();
        for (card, status) in changes {
            next.github.told.insert(card, status);
            let queued = next.github.outbox.iter().position(|w| matches!(w, Write::SetStatus { issue, .. } if *issue == card));
            let seen = next.github.items.get(&card).and_then(|m| m.status);
            // A move that came from the Source's own status is not written back.
            if queued.is_none() && seen == Some(status) {
                continue;
            }
            let expected = match queued.map(|i| next.github.outbox.remove(i)) {
                Some(Write::SetStatus { expected, .. }) => expected,
                _ => seen,
            };
            next.github.outbox.push(Write::SetStatus { issue: card, status, expected });
            if let Some(m) = next.github.issues.get_mut(&card) {
                m.state = if status == WorkStatus::Done { crate::IssueState::Closed } else { crate::IssueState::Open };
                next.github.issue_states.insert(card, m.state);
            }
        }
        next.github.sync_status.pending_writes = next.github.outbox.len();
    }

    /// A person's change to an item's status since the last pull: theirs stays, and the card
    /// follows it.
    pub(crate) fn follow_statuses(
        &mut self,
        next: &mut BoardState,
        seen_before: &BTreeMap<CardId, ItemMeta>,
        name: &str,
        noun: &str,
    ) -> Vec<Event> {
        let changed: Vec<(CardId, WorkStatus, Option<WorkStatus>)> = next
            .github
            .items
            .iter()
            .filter_map(|(id, m)| {
                let was = seen_before.get(id)?.status;
                let now = m.status?;
                (was != Some(now)).then_some((*id, now, was))
            })
            .collect();
        for (card, now, was) in changed {
            if !next.cards.iter().any(|c| c.id == card) {
                continue;
            }
            let queued = next.github.outbox.iter().position(|w| matches!(w, Write::SetStatus { issue, .. } if *issue == card));
            if let Some(i) = queued {
                let Write::SetStatus { status, .. } = next.github.outbox[i] else { continue };
                next.github.outbox.remove(i);
                if status == now {
                    continue;
                }
                let state = crate::source::state_of(now);
                next.github.issue_states.insert(card, state);
                if let Some(m) = next.github.issues.get_mut(&card) {
                    m.state = state;
                }
            }
            self.record_status(next, card, now, name, noun);
            self.follow_status(next, card, was, now);
        }
        vec![]
    }

    /// The Source refused a status because a person had changed it.
    pub(crate) fn keep_their_status(&mut self, next: &mut BoardState, card: CardId, theirs: WorkStatus, name: &str, noun: &str) {
        let was = next.github.items.get(&card).and_then(|m| m.status);
        if let Some(m) = next.github.items.get_mut(&card) {
            m.status = Some(theirs);
        }
        let state = crate::source::state_of(theirs);
        next.github.issue_states.insert(card, state);
        if let Some(m) = next.github.issues.get_mut(&card) {
            m.state = state;
        }
        self.record_status(next, card, theirs, name, noun);
        self.follow_status(next, card, was, theirs);
    }

    fn record_status(&self, next: &mut BoardState, card: CardId, status: WorkStatus, name: &str, noun: &str) {
        let kind = TimelineKind::Imported;
        self.record(next, card, kind, format!("{noun} set to {} in {name}; it was left that way", status.label()));
    }

    /// Done is handled like a closed issue. Backlog means not now: the card is Later.
    fn follow_status(&mut self, next: &mut BoardState, card: CardId, was: Option<WorkStatus>, now: WorkStatus) {
        let Some(c) = next.cards.iter().find(|c| c.id == card) else { return };
        if c.status == Status::Running {
            return;
        }
        if now == WorkStatus::Backlog {
            let _ = self.set_later(next, card, true);
        } else if was == Some(WorkStatus::Backlog) {
            let _ = self.set_later(next, card, false);
        }
    }

    /// Cards whose item is gone or no longer matches ask what to do. A card that is running
    /// keeps running, and nothing of its work is removed.
    pub(crate) fn note_lapses(&mut self, next: &mut BoardState, kind: &str) {
        let filter = next.github.import_filter.clone();
        let cards: Vec<(CardId, Option<Lapse>)> = next
            .cards
            .iter()
            .filter(|c| !c.phase.is_done() && !crate::sync::is_local(next, c) && crate::source::held_by(c, kind))
            .map(|c| {
                let lapse = match next.github.items.get(&c.id) {
                    None => Some(Lapse::Gone),
                    Some(m) => {
                        let labels = next.github.issue_labels.get(&c.id).map(Vec::as_slice).unwrap_or(&[]);
                        let state = next.github.issue_states.get(&c.id).copied().unwrap_or_default();
                        let kept = next.github.made_here.contains(&c.id)
                            || state == crate::IssueState::Closed
                            || filter.matches(labels, state, Some(m))
                            || self.comes_with_parent(next, c.id);
                        (!kept).then_some(Lapse::Unmatched)
                    }
                };
                (c.id, lapse)
            })
            .collect();
        for (card, lapse) in cards {
            match lapse {
                Some(lapse) if next.github.lapsed.get(&card) != Some(&lapse) => {
                    let text = match lapse {
                        Lapse::Gone => "Its item is gone at the Source. Keep the card here, or delete it.",
                        _ => "Its item no longer matches what this Project takes. Keep the card here, or delete it.",
                    };
                    next.github.lapsed.insert(card, lapse);
                    self.ask_about_lapse(next, card);
                    self.record(next, card, TimelineKind::Imported, text);
                }
                Some(_) => self.ask_about_lapse(next, card),
                None if matches!(next.github.lapsed.get(&card), Some(Lapse::Gone | Lapse::Unmatched)) => {
                    next.github.lapsed.remove(&card);
                    set_status(next, card, Status::NeedsYou, Status::Idle);
                }
                None => {}
            }
        }
    }

    /// Nothing starts a card that is waiting for this answer. A running one finishes first.
    fn ask_about_lapse(&self, next: &mut BoardState, card: CardId) {
        set_status(next, card, Status::Idle, Status::NeedsYou);
    }

    pub(crate) fn answer_lapse(&mut self, next: &mut BoardState, card: CardId, choice: LapseChoice) -> Result<Vec<Event>, EngineError> {
        let Some(lapse) = next.github.lapsed.get(&card).cloned() else {
            return Err(EngineError::Invalid("that card is not waiting to be told what to do.".into()));
        };
        if choice == LapseChoice::Delete && matches!(lapse, Lapse::Gone | Lapse::Unmatched) {
            return self.delete_lapsed(next, card);
        }
        next.github.lapsed.remove(&card);
        set_status(next, card, Status::NeedsYou, Status::Idle);
        match (choice, lapse) {
            (LapseChoice::Keep, _) => {
                if let Some(c) = next.cards.iter_mut().find(|c| c.id == card) {
                    c.origin.source = crate::BOARD_SOURCE.into();
                    c.origin.url = None;
                }
                if !next.github.local_cards.contains(&card) {
                    next.github.local_cards.push(card);
                }
                self.record(next, card, TimelineKind::Imported, "Kept on the board only");
            }
            (LapseChoice::MakeAnyway, Lapse::SameName { .. }) => {
                next.github.outbox.push(Write::Create { issue: card, even_if_same_name: true });
            }
            (LapseChoice::UseExisting, Lapse::SameName { key, label }) => {
                let Some(kind) = next.source_kind() else {
                    return Err(EngineError::Invalid("this Project has no Source now.".into()));
                };
                if next.github.keys.contains_key(&format!("{kind}:{key}"))
                    && next.cards.iter().any(|c| c.origin.source == kind && c.origin.key == key)
                {
                    return Err(EngineError::Invalid(format!("{label} already has a card. Fix: keep this one here.")));
                }
                adopt(next, card, kind, &key, &label, None);
                self.record(next, card, TimelineKind::Imported, format!("This card is now {label}"));
            }
            _ => return Err(EngineError::Invalid("that answer does not fit the question.".into())),
        }
        Ok(vec![])
    }

    /// Take a card whose item is gone off the board, with its parts that are gone too. Only
    /// what drives the board is dropped: timelines, gate decisions, runs and proof stay as
    /// records, and no worktree, branch or folder is touched.
    fn delete_lapsed(&mut self, next: &mut BoardState, card: CardId) -> Result<Vec<Event>, EngineError> {
        let mut going = vec![card];
        let mut i = 0;
        while i < going.len() {
            let parent = going[i];
            let parts: Vec<CardId> = next
                .cards
                .iter()
                .map(|c| c.id)
                .filter(|id| {
                    matches!(next.github.lapsed.get(id), Some(Lapse::Gone | Lapse::Unmatched))
                        && next.github.issues.get(id).and_then(|m| m.parent) == Some(parent)
                        && !going.contains(id)
                })
                .collect();
            going.extend(parts);
            i += 1;
        }
        if let Some(running) = next.cards.iter().find(|c| going.contains(&c.id) && c.status == Status::Running) {
            return Err(EngineError::Invalid(format!("{} is running. Fix: stop it first, then delete.", next.ref_of(running.id))));
        }
        for &id in &going {
            self.record(next, id, TimelineKind::Imported, "You deleted this card from the board");
            next.cards.retain(|c| c.id != id);
            next.placements.remove(&id);
            next.since.remove(&id);
            next.waiting_order.retain(|c| *c != id);
            next.phase_questions.remove(&id);
            next.carries.remove(&id);
            next.carries.values_mut().for_each(|t| t.retain(|c| *c != id));
            next.spec_runs.remove(&id);
            for run in next.spec_runs.values_mut() {
                run.members.remove(&id);
                run.left_out.remove(&id);
                run.paused_children.remove(&id);
                run.landed.retain(|c| *c != id);
            }
            next.github.lapsed.remove(&id);
            next.github.issues.remove(&id);
            next.github.issue_states.remove(&id);
            next.github.issue_labels.remove(&id);
            next.github.made_here.remove(&id);
            next.github.told.remove(&id);
            next.github.local_cards.retain(|c| *c != id);
            for mirror in next.github.issues.values_mut() {
                mirror.blocked_by.retain(|c| *c != id);
                if mirror.parent == Some(id) {
                    mirror.parent = None;
                }
            }
            next.github.outbox.retain(|w| !w.concerns(id));
        }
        Ok(vec![])
    }

    /// Send the creation of a card captured while the Source could not be reached.
    pub(crate) fn make_item(
        &mut self,
        next: &mut BoardState,
        source: &dyn Source,
        card: CardId,
        even_if_same_name: bool,
    ) -> Result<(), EngineError> {
        let Some(c) = next.cards.iter().find(|c| c.id == card).cloned() else {
            next.github.outbox.remove(0);
            return Ok(());
        };
        let mirror = next.github.issues.get(&card);
        let text = mirror.map(|m| m.body.clone()).unwrap_or_default();
        let parent = mirror.and_then(|m| m.parent);
        let mut new = next.new_item(&c.title, &text, parent, even_if_same_name);
        new.once = format!("factory-{card}-{}", c.created_at);
        match source.create(&new)? {
            Created::Made(item) => {
                next.github.outbox.remove(0);
                let kind = source.info().kind;
                adopt(next, card, kind, &item.key, &item.label, item.url.clone());
                next.github.made_here.insert(card);
                if let Some(m) = next.github.issues.get_mut(&card) {
                    m.synced_body = text;
                }
                if c.phase.is_done() {
                    next.github.outbox.push(Write::CloseIssue { issue: card });
                }
                self.record(next, card, TimelineKind::Imported, format!("Sent: this card is now {}", item.label));
            }
            Created::SameName(item) => {
                next.github.outbox.remove(0);
                next.github.lapsed.insert(card, Lapse::SameName { key: item.key, label: item.label.clone() });
                self.ask_about_lapse(next, card);
                self.record(next, card, TimelineKind::Imported, format!("{} has the same name. Choose what to do.", item.label));
            }
        }
        Ok(())
    }

    /// Cards of the Source stand in its order: higher priority first, then its own order.
    pub(crate) fn order_as_source(&self, next: &mut BoardState, kind: &str) {
        let places: Vec<usize> = next
            .cards
            .iter()
            .enumerate()
            .filter(|(_, c)| crate::source::held_by(c, kind) && next.github.items.contains_key(&c.id))
            .map(|(i, _)| i)
            .collect();
        let mut held: Vec<Card> = places.iter().map(|&i| next.cards[i].clone()).collect();
        held.sort_by_key(|c| {
            let m = &next.github.items[&c.id];
            (std::cmp::Reverse(m.priority), m.order, c.id)
        });
        for (i, card) in places.into_iter().zip(held) {
            next.cards[i] = card;
        }
    }

    /// Refuse a parent or blocker the Source would not take and would undo.
    pub(crate) fn links_are_the_boards(&self, next: &BoardState, card: CardId) -> Result<(), EngineError> {
        let held = next.cards.iter().any(|c| {
            c.id == card && !crate::sync::is_local(next, c) && next.source_kind().is_some_and(|k| crate::source::held_by(c, k))
        });
        let caps = self.source_capabilities(next);
        if held && !caps.links && (caps.parents || caps.blockers) {
            return Err(EngineError::Invalid(
                "parents and blockers of this card are set at its Source. Fix: set them there and sync.".into(),
            ));
        }
        Ok(())
    }

    /// A card that is already part of another cannot be split where parts have no parts.
    pub(crate) fn can_be_split(&self, next: &BoardState, card: CardId) -> Result<(), EngineError> {
        let held = next.cards.iter().any(|c| c.id == card && !crate::sync::is_local(next, c));
        let part = next.github.issues.get(&card).is_some_and(|m| m.parent.is_some());
        let caps = self.source_capabilities(next);
        if held && part && caps.parents && !caps.nested {
            return Err(EngineError::Invalid(format!(
                "{} is already part of another item, and its Source goes only one level deep. Fix: build it as one card.",
                next.ref_of(card)
            )));
        }
        Ok(())
    }

    /// A part of an item the board took comes with it, whatever the filter says of the part.
    fn comes_with_parent(&self, next: &BoardState, card: CardId) -> bool {
        let parent = next.github.issues.get(&card).and_then(|m| m.parent);
        parent.is_some_and(|p| next.cards.iter().any(|c| c.id == p) && !next.github.lapsed.contains_key(&p))
    }

    /// Write the result of every card that has just been finished, once.
    pub(crate) fn write_results(&self, next: &mut BoardState) {
        if !self.source_capabilities(next).results {
            return;
        }
        let Some(kind) = next.source_kind() else { return };
        let finished: Vec<CardId> = next
            .cards
            .iter()
            .filter(|c| {
                c.phase.is_done()
                    && self.state.cards.iter().any(|b| b.id == c.id && !b.phase.is_done())
                    && !next.github.results.contains_key(&c.id)
                    && !crate::sync::is_local(next, c)
                    && crate::source::held_by(c, kind)
            })
            .map(|c| c.id)
            .collect();
        for card in finished {
            // Finished at the Source itself: there is nothing the board did to report.
            if next.github.items.get(&card).and_then(|m| m.status) == Some(WorkStatus::Done) {
                continue;
            }
            let result = self.result_of(next, card);
            next.github.results.insert(card, result.clone());
            if !next.github.results_off {
                next.github.outbox.push(Write::PostResult { issue: card, text: result.text, link: result.link });
                next.github.sync_status.pending_writes = next.github.outbox.len();
            }
        }
    }

    /// Built from the board's records only: no transcript, no path, no secret.
    fn result_of(&self, next: &BoardState, card: CardId) -> SentResult {
        let title = next.cards.iter().find(|c| c.id == card).map(|c| c.title.as_str()).unwrap_or_default();
        let link = next.pull_requests.values().find(|p| p.tickets.contains(&card)).map(|p| p.url.clone());
        let mut out = vec![format!("\"{title}\" is done.")];
        if let Some(plan) = next.plans.get(&card).filter(|p| !p.summary.trim().is_empty()) {
            let summary: String = plan.summary.trim().chars().take(600).collect();
            out.push(format!("\nWhat was done (the plan, written by an agent):\n{summary}"));
        }
        let body = next.github.issues.get(&card).map(|m| m.body.as_str()).unwrap_or_default();
        let criteria = crate::engine::parse_criteria(body);
        if !criteria.is_empty() {
            out.push("\nCriteria:".into());
            let progress = next.criteria.get(&card);
            for (i, text) in criteria.iter().enumerate() {
                let p = progress.and_then(|p| p.get(&(i as u32 + 1)));
                let how = match p.map(|p| p.state).unwrap_or_default() {
                    CriterionState::Proved => {
                        let kind = next.plans.get(&card).and_then(|p| p.criteria.iter().find(|c| c.number as usize == i + 1));
                        match kind {
                            Some(c) => format!("Proved ({})", format!("{:?}", c.proof).to_lowercase()),
                            None => "Proved".into(),
                        }
                    }
                    CriterionState::NotApplicable => "Not applicable".into(),
                    CriterionState::Pending | CriterionState::Unproved => "APPROVED WITHOUT PROOF".into(),
                };
                out.push(format!("- {how}: {text}"));
            }
        }
        if let Some(parts) = next.carries.get(&card).filter(|c| !c.is_empty()) {
            out.push("\nParts:".into());
            for part in parts {
                let title = next.cards.iter().find(|c| c.id == *part).map(|c| c.title.as_str()).unwrap_or_default();
                out.push(format!("- {} {title}", next.ref_of(*part)));
            }
        }
        out.push("\nApproved on the board by the person running it.".into());
        let text: String = clean(&out.join("\n")).chars().take(RESULT_MAX).collect();
        SentResult { text, link }
    }
}

/// Move a card from one status to another, only if it is in the first.
fn set_status(next: &mut BoardState, card: CardId, from: Status, to: Status) {
    if let Some(c) = next.cards.iter_mut().find(|c| c.id == card && c.status == from) {
        c.status = to;
    }
}

/// Make `card` the card of an item of the Source.
fn adopt(next: &mut BoardState, card: CardId, kind: &str, key: &str, label: &str, url: Option<String>) {
    next.github.keys.insert(format!("{kind}:{key}"), card);
    next.github.local_cards.retain(|c| *c != card);
    if let Some(c) = next.cards.iter_mut().find(|c| c.id == card) {
        c.origin = crate::CardOrigin { source: kind.into(), key: key.into(), label: label.into(), url };
    }
}
