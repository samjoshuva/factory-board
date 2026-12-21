//! GitHub sync: one pull, what it imports, and how the board can tell it is alive.
//!
//! `Command::Sync` is one pass: fetch the issue list if it changed (ETag), turn the issues the
//! [`ImportFilter`] picks into cards, merge fields on cards that already exist, then send the
//! outbox. Every pass (changed, unchanged or failed) leaves a [`SyncStatus`] in
//! `BoardState.github`, so the UI can show when sync last ran and why it failed.
//!
//! Cards captured before a repo was connected live in a reserved id space (`LOCAL_ID_BASE`
//! and up) so they never share a number with a real issue; a board saved before that rule
//! gets its local Ideas moved there on the first pull.

use std::sync::Arc;

use serde::{Deserialize, Serialize};

use crate::placement::Dest;
use crate::ports::{GitHub, IssueList, RemoteIssue, Source, SourceItem, SourceList};
use crate::{
    BoardState, Card, CardId, CardKind, Engine, EngineError, Event, GithubSync, IssueMirror, IssueState, Mover, Phase, Status,
    TimelineKind, Write,
};

/// The label that marks an issue as a captured thought. Removed from GitHub on import, but
/// only in [`ImportMode::Inbox`].
pub const INBOX_LABEL: &str = "inbox";

/// Cards with ids at or above this are local only (captured before a repo was connected).
/// Real issue numbers are far below it. The UI shows them as `L-n`.
pub const LOCAL_ID_BASE: CardId = 1_000_000_000_000;

/// The origin of a card read from, or made at, a Source.
pub(crate) fn origin_of(kind: &str, item: &SourceItem, repo: Option<&str>) -> crate::CardOrigin {
    let url = item.url.clone().or_else(|| {
        (kind == crate::GITHUB_SOURCE).then(|| repo.map(|r| format!("https://github.com/{r}/issues/{}", item.key)))?
    });
    crate::CardOrigin { source: kind.to_string(), key: item.key.clone(), label: item.label.clone(), url }
}

/// Which issues become cards.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ImportMode {
    /// Issues labelled `inbox`; the label is removed from the issue on import.
    #[default]
    Inbox,
    /// Issues carrying any of these labels. Nothing on GitHub is changed.
    Labels(Vec<String>),
    /// Every open issue. Nothing on GitHub is changed.
    AllOpen,
    /// Open work assigned to the connected person.
    Assigned,
}

#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct ImportFilter {
    pub mode: ImportMode,
    /// Also import closed issues, as Shipped cards.
    #[serde(default)]
    pub include_closed: bool,
}

/// How the last pass ended.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SyncResult {
    /// GitHub had nothing new (304) and nothing was left to send.
    Unchanged,
    /// The pass imported this many new cards (0 when only fields changed).
    Imported(usize),
    /// The pass failed; a plain message that says what to do.
    Error(String),
}

#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct SyncStatus {
    /// The last pull failed because GitHub refused the sign-in: offer to sign in again.
    #[serde(default)]
    pub needs_sign_in: bool,
    pub last_attempt_at: Option<u64>,
    pub last_success_at: Option<u64>,
    pub last_result: Option<SyncResult>,
    /// Issues GitHub listed on the last full pull.
    pub issues_seen: usize,
    /// Cards imported from GitHub since the repo was connected.
    pub imported_total: usize,
    /// Cards already on the board that the last pull changed.
    #[serde(default)]
    pub updated: usize,
    pub pending_writes: usize,
    /// Items the filter matched but another program is already doing, on the last full pull.
    #[serde(default)]
    pub skipped_automated: usize,
}

/// A label on the repo with the number of open issues that carry it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RepoLabel {
    pub name: String,
    pub count: usize,
}

fn sign_in_refused(text: &str) -> bool {
    let lower = text.to_lowercase();
    ["gh auth login", "not signed in", "401", "bad credentials"].iter().any(|m| lower.contains(m))
}

/// Turn a raw failure into a sentence with a next step.
fn plain_error(e: &EngineError) -> String {
    let text = e.to_string();
    let lower = text.to_lowercase();
    if sign_in_refused(&text) {
        "GitHub sign-in is not working. Sign in again, then retry.".to_string()
    } else if lower.contains("rate limit") {
        format!("GitHub is rate limiting the board. Wait a few minutes, then retry. ({text})")
    } else if lower.contains("404") || lower.contains("not found") {
        format!("The repo could not be opened. Check the repo name and your access, then retry. ({text})")
    } else {
        format!("Could not reach GitHub. Check your connection, then retry. ({text})")
    }
}

fn has_label(labels: &[String], wanted: &str) -> bool {
    labels.iter().any(|l| l.eq_ignore_ascii_case(wanted))
}

impl ImportFilter {
    /// What a Project takes from a Source until someone changes it. The `inbox` label that is
    /// removed on import is a GitHub habit; elsewhere work is marked `factory` and left alone.
    pub fn default_for(source: &crate::SourceChoice) -> Self {
        match source {
            crate::SourceChoice::Dpaperwork { .. } => {
                Self { mode: ImportMode::Labels(vec!["factory".into()]), include_closed: false }
            }
            _ => Self::default(),
        }
    }

    /// Would this item become a card? One another program is doing never does.
    pub fn picks_item(&self, labels: &[String], state: IssueState, meta: Option<&crate::ItemMeta>) -> bool {
        if meta.is_some_and(|m| m.automated) {
            return false;
        }
        self.matches(labels, state, meta)
    }

    pub(crate) fn matches(&self, labels: &[String], state: IssueState, meta: Option<&crate::ItemMeta>) -> bool {
        if self.mode == ImportMode::Assigned {
            let open = state != IssueState::Closed;
            return meta.is_some_and(|m| m.mine) && (open || self.include_closed);
        }
        self.picks(labels, state)
    }

    /// Would this issue become a card?
    pub fn picks(&self, labels: &[String], state: IssueState) -> bool {
        let closed = state == IssueState::Closed;
        match &self.mode {
            // The original rule: the label alone decides (a closed one lands in Inbox).
            ImportMode::Inbox => has_label(labels, INBOX_LABEL),
            ImportMode::Labels(wanted) => {
                wanted.iter().any(|w| has_label(labels, w)) && (!closed || self.include_closed)
            }
            ImportMode::AllOpen => !closed || self.include_closed,
            // Only a Source that says who has an item can answer this: see `matches`.
            ImportMode::Assigned => false,
        }
    }
}

/// A pull that is ready to read the Source. Holds no borrow of the engine.
pub struct PreparedSync {
    source: Option<Arc<dyn Source>>,
    /// The code host, read for its pull requests when it is not also the Source.
    host: Option<Arc<dyn GitHub>>,
    /// The mirror and cards as they were, to tell whether the read is still current.
    seen: GithubSync,
    cards: Vec<Card>,
    /// Read everything, whatever the Source says about nothing having changed.
    fresh: bool,
}

/// What the Source and the code host answered, for [`Engine::finish_sync`].
pub struct SyncFetch {
    source: Option<Result<SourceList, EngineError>>,
    pulls: Option<Result<IssueList, EngineError>>,
}

impl PreparedSync {
    /// The reads: conditional, or all of it for a fresh copy. Touches no engine state.
    pub fn execute(&self) -> SyncFetch {
        let cursor = |etag: &Option<String>| etag.clone().filter(|_| !self.fresh);
        SyncFetch {
            source: self.source.as_ref().map(|s| s.list(cursor(&self.seen.etag).as_deref())),
            pulls: self.host.as_ref().map(|h| h.list_issues(cursor(&self.seen.pulls_etag).as_deref())),
        }
    }
}

impl Engine {
    /// When and how the last pulls went.
    pub fn sync_status(&self) -> SyncStatus {
        self.state.github.sync_status.clone()
    }

    /// The repo's labels with the number of open issues carrying each, from the last full pull.
    /// Most used first.
    pub fn repo_labels(&self) -> Vec<RepoLabel> {
        let g = &self.state.github;
        let mut counts: std::collections::BTreeMap<&str, usize> = Default::default();
        for (n, labels) in &g.issue_labels {
            if g.issue_states.get(n) == Some(&IssueState::Closed) {
                continue;
            }
            for l in labels {
                *counts.entry(l).or_default() += 1;
            }
        }
        let mut out: Vec<RepoLabel> =
            counts.into_iter().map(|(name, count)| RepoLabel { name: name.to_string(), count }).collect();
        out.sort_by(|a, b| b.count.cmp(&a.count).then_with(|| a.name.cmp(&b.name)));
        out
    }

    /// How many issues the filter would turn into new cards, from the last full pull.
    /// `None` before the first one.
    pub fn import_preview(&self, filter: &ImportFilter) -> Option<usize> {
        let g = &self.state.github;
        if g.issue_states.is_empty() {
            return None;
        }
        Some(
            g.issue_states
                .iter()
                .filter(|(n, _)| !self.state.cards.iter().any(|c| c.id == **n && !is_local(&self.state, c)))
                .filter(|(n, state)| {
                    filter.picks_item(g.issue_labels.get(n).map(Vec::as_slice).unwrap_or(&[]), **state, g.items.get(n))
                })
                .count(),
        )
    }

    pub(crate) fn set_import_filter(
        &mut self,
        next: &mut BoardState,
        filter: ImportFilter,
    ) -> Result<Vec<Event>, EngineError> {
        let filter = match filter.mode {
            ImportMode::Labels(l) => {
                let labels: Vec<String> =
                    l.into_iter().map(|x| x.trim().to_string()).filter(|x| !x.is_empty()).collect();
                if labels.is_empty() {
                    return Err(EngineError::Invalid("pick at least one label to import".into()));
                }
                ImportFilter { mode: ImportMode::Labels(labels), include_closed: filter.include_closed }
            }
            _ => filter,
        };
        if next.github.import_filter != filter {
            next.github.import_filter = filter;
            // Start from scratch: the same list now yields different cards.
            next.github.etag = None;
        }
        Ok(vec![])
    }

    /// `Command::Sync`: the three steps of a pull in one blocking dispatch.
    pub(crate) fn sync_command(&mut self, emit: &mut dyn FnMut(&Event)) -> Result<Vec<Event>, EngineError> {
        let prepared = self.prepare_sync()?;
        let fetched = prepared.execute();
        let events = self.finish_sync(prepared, fetched)?;
        for e in &events {
            emit(e);
        }
        Ok(events)
    }

    /// First step of a pull a client runs without holding the engine during the slow GitHub
    /// read: this, then [`PreparedSync::execute`], then [`Engine::finish_sync`]. A repo that
    /// cannot be reached is recorded in the sync status, like any failed pull.
    pub fn prepare_sync(&mut self) -> Result<PreparedSync, EngineError> {
        if !self.can_sync() {
            return Err(EngineError::Invalid("connect a GitHub repo first".into()));
        }
        let seen = self.state.github.clone();
        if let Err(e) = self.ensure_connected(&self.state.clone()) {
            return Err(self.sync_failed(e));
        }
        let source = match self.source() {
            Ok(source) => source,
            Err(e) => return Err(self.sync_failed(e)),
        };
        let host = self.host_for_pulls(&seen);
        Ok(PreparedSync { source, host, cards: self.state.cards.clone(), seen, fresh: false })
    }

    /// Whether there is anything to read: a Source, or a code host with pull requests.
    pub fn can_sync(&self) -> bool {
        self.state.source_kind().is_some() || self.state.github.repo.is_some()
    }

    fn host_for_pulls(&self, seen: &GithubSync) -> Option<Arc<dyn GitHub>> {
        let is_source = seen.source == crate::SourceChoice::Github;
        (!is_source && seen.repo.is_some()).then(|| self.ports.github.clone())
    }

    /// The same for a pull the founder asks for: every issue and pull request is read again. The
    /// "nothing changed" answer covers only the newest page, which a renamed label or a changed
    /// blocker does not touch.
    pub fn prepare_fresh_sync(&mut self) -> Result<PreparedSync, EngineError> {
        Ok(PreparedSync { fresh: true, ..self.prepare_sync()? })
    }

    /// Whether the board changed while GitHub was answering. A client may then prepare and read
    /// again without the engine; `finish_sync` would otherwise read again while holding it.
    pub fn overtaken(&self, prepared: &PreparedSync) -> bool {
        prepared.seen != self.state.github || prepared.cards != self.state.cards
    }

    /// Last step: merge what was fetched, send the queued writes and save. If the board's cards
    /// or GitHub mirror changed while GitHub was answering, the fetched list may be out of
    /// date, so it is dropped and read again here.
    pub fn finish_sync(&mut self, prepared: PreparedSync, fetched: SyncFetch) -> Result<Vec<Event>, EngineError> {
        let current = !self.overtaken(&prepared);
        let mut next = self.state.clone();
        if prepared.fresh {
            next.github.etag = None;
            next.github.pulls_etag = None;
        }
        match self.sync(&mut next, current.then_some(fetched)) {
            Ok(mut events) => {
                Self::refresh_derived(&mut next);
                next.github.sync_status.updated = self.changed_cards(&next);
                self.commit(next)?;
                events.extend(self.notices());
                Ok(events)
            }
            Err(e) => Err(self.sync_failed(e)),
        }
    }

    /// Cards already on the board whose card, issue or pull request a pull changed.
    fn changed_cards(&self, next: &BoardState) -> usize {
        let old = &self.state;
        next.cards
            .iter()
            .filter(|c| {
                old.cards.iter().find(|o| o.id == c.id).is_some_and(|o| {
                    o != *c
                        || old.github.issues.get(&c.id) != next.github.issues.get(&c.id)
                        || old.pull_requests.get(&c.id).map(|p| p.on_github) != next.pull_requests.get(&c.id).map(|p| p.on_github)
                })
            })
            .count()
    }

    /// Record why a pull failed, leaving everything else as it was.
    fn sync_failed(&mut self, e: EngineError) -> EngineError {
        let mut kept = self.state.clone();
        let s = &mut kept.github.sync_status;
        s.last_attempt_at = Some(self.ports.clock.now_unix());
        s.needs_sign_in = sign_in_refused(&e.to_string());
        s.last_result = Some(SyncResult::Error(match e {
            // Already a plain sentence about that Source.
            EngineError::Source(ref why) => why.clone(),
            _ => plain_error(&e),
        }));
        s.pending_writes = kept.github.outbox.len();
        match self.ports.store.save(&kept) {
            Ok(()) => {
                self.state = kept;
                e
            }
            Err(save) => save,
        }
    }

    /// One pull: fetch if changed, import what the filter picks, merge field by field, then
    /// send pending writes one at a time. A failed write stops the run and leaves the rest
    /// queued.
    fn sync(
        &mut self,
        next: &mut BoardState,
        prefetched: Option<SyncFetch>,
    ) -> Result<Vec<Event>, EngineError> {
        if next.source_kind().is_none() && next.github.repo.is_none() {
            return Err(EngineError::Invalid("connect a GitHub repo first".into()));
        }
        self.ensure_connected(next)?;
        let now = self.ports.clock.now_unix();
        let source = self.source()?;
        let fetched_now = prefetched.unwrap_or_else(|| {
            PreparedSync {
                source: source.clone(),
                host: self.host_for_pulls(&next.github),
                seen: next.github.clone(),
                cards: vec![],
                fresh: false,
            }
            .execute()
        });
        let info = source.as_ref().map(|s| s.info());
        let kind = info.map_or(crate::GITHUB_SOURCE, |i| i.kind);
        let name = info.map_or("GitHub", |i| i.name);
        let noun = info.map_or("Issue", |i| i.noun);
        let caps = info.map(|i| i.capabilities).unwrap_or_default();
        let list = fetched_now.source.transpose()?.unwrap_or(SourceList::Unchanged);
        let mut events = vec![];
        let mut imported = 0;
        let mut fetched = false;
        let filter = next.github.import_filter.clone();
        let inbox_mode = filter.mode == ImportMode::Inbox;
        let was_closed: Vec<CardId> =
            next.github.issues.iter().filter(|(_, m)| m.state == IssueState::Closed).map(|(n, _)| *n).collect();

        let was_blocked: Vec<CardId> =
            next.cards.iter().map(|c| c.id).filter(|id| crate::plans::has_open_blocker(next, *id)).collect();

        let mut pulls = vec![];
        if let Some(IssueList::Modified { etag, pulls: listed, .. }) = fetched_now.pulls.transpose()? {
            next.github.pulls_etag = etag;
            pulls = listed;
        }
        if let SourceList::Modified { cursor: etag, items, pulls: listed } = list {
            pulls.extend(listed);
            fetched = true;
            // Local Ideas from before the repo was connected must not share a number with a
            // real issue (or be overwritten by one).
            migrate_local_cards(next);
            // The Source's keys become the board's ids, so every rule below reads one mirror.
            let mut found: std::collections::BTreeMap<CardId, SourceItem> = Default::default();
            let mut issues = vec![];
            for item in items {
                let number = next.id_for(kind, &item.key)?;
                let parent = item.parent.as_deref().map(|k| next.id_for(kind, k)).transpose()?;
                let blocked_by =
                    item.blocked_by.iter().map(|k| next.id_for(kind, k)).collect::<Result<Vec<_>, _>>()?;
                // Criteria come from the text, else from the checklist.
                let body = if crate::engine::parse_criteria(&item.body).is_empty() && !item.checklist.is_empty() {
                    let list: Vec<String> =
                        item.checklist.iter().enumerate().map(|(i, c)| format!("{}. {}", i + 1, c.trim())).collect();
                    crate::engine::with_criteria_section(&item.body, &list)
                } else {
                    item.body.clone()
                };
                issues.push(RemoteIssue {
                    number,
                    id: item.reference,
                    parent,
                    blocked_by,
                    title: item.title.clone(),
                    body,
                    labels: item.labels.clone(),
                    state: item.state,
                    not_planned: item.not_planned,
                });
                found.insert(number, item);
            }
            let seen_before = std::mem::take(&mut next.github.items);
            next.github.items = found
                .iter()
                .map(|(id, i)| {
                    let meta = crate::ItemMeta {
                        key: i.key.clone(),
                        label: i.label.clone(),
                        title: i.title.clone(),
                        mine: i.mine,
                        automated: i.automated,
                        project: i.project.clone(),
                        others: i.others,
                        priority: i.priority,
                        order: i.order,
                        status: i.status,
                    };
                    (*id, meta)
                })
                .collect();
            let repo = next.github.repo.clone();
            let origin = |id: CardId| {
                found.get(&id).map(|i| origin_of(kind, i, repo.as_deref())).unwrap_or_default()
            };
            next.github.issue_states = issues.iter().map(|i| (i.number, i.state)).collect();
            next.github.issue_labels =
                issues.iter().filter(|i| !i.labels.is_empty()).map(|i| (i.number, i.labels.clone())).collect();
            let remotes = issues.clone();
            // A parent that is taken brings its children, whether or not they match by themselves.
            let taken: std::collections::BTreeSet<CardId> = issues
                .iter()
                .filter(|r| {
                    filter.picks_item(&r.labels, r.state, next.github.items.get(&r.number))
                        || found.get(&r.number).is_some_and(|i| next.github.exchange.sent.contains(&i.key))
                })
                .map(|r| r.number)
                .chain(next.cards.iter().filter(|c| !c.phase.is_done()).map(|c| c.id))
                .collect();
            for remote in issues {
                let id = remote.number;
                let comes = remote.state != IssueState::Closed && remote.parent.is_some_and(|p| taken.contains(&p));
                // In Inbox mode the label is removed from GitHub, so the board forgets it too.
                let labels: Vec<String> = remote
                    .labels
                    .iter()
                    .filter(|l| !(inbox_mode && l.as_str() == INBOX_LABEL))
                    .cloned()
                    .collect();
                let existing = next.cards.iter().position(|c| c.id == id && crate::source::held_by(c, kind));
                if let Some(pos) = existing {
                    next.cards[pos].title = remote.title.clone();
                    merge_into_card(next, &remote, labels, caps);
                    if let Some(conflict) = body_conflict(next, &remote) {
                        events.push(conflict);
                    }
                } else if comes
                    || taken.contains(&id)
                    || filter.picks_item(&remote.labels, remote.state, next.github.items.get(&id))
                {
                    let closed = remote.state == IssueState::Closed;
                    // A closed issue is Shipped history (an `inbox` one without the switch keeps
                    // the original behaviour: an Idea in Inbox).
                    let shipped = closed && filter.include_closed;
                    let card = Card {
                        id,
                        title: remote.title.clone(),
                        phase: if shipped { Phase::done() } else { Phase::inbox() },
                        waiting: false,
                        status: Status::Idle,
                        kind: CardKind::Idea,
                        created_at: now,
                        origin: origin(id),
                    };
                    next.cards.push(card.clone());
                    next.github.issues.insert(
                        id,
                        IssueMirror {
                            database_id: remote.id,
                            parent: remote.parent,
                            blocked_by: remote.blocked_by.clone(),
                            state: remote.state,
                            not_planned: remote.not_planned,
                            labels,
                            body: remote.body.clone(),
                            synced_body: remote.body.clone(),
                            body_conflict: None,
                        },
                    );
                    if inbox_mode {
                        next.github.outbox.push(Write::RemoveLabel { issue: id, label: INBOX_LABEL.into() });
                    }
                    let text = if shipped {
                        format!("Imported from {name} (already closed)")
                    } else if inbox_mode {
                        format!("Imported from {name} as an idea")
                    } else {
                        format!("Imported from {name} as an idea (not changed on {name})")
                    };
                    self.record(next, id, TimelineKind::Imported, text);
                    events.push(Event::IdeaImported { card });
                    imported += 1;
                    // Work that arrives with criteria written elsewhere is a Ticket already.
                    let criteria = !crate::engine::parse_criteria(&remote.body).is_empty();
                    if !shipped && kind != crate::GITHUB_SOURCE && criteria {
                        self.make_ticket(next, id);
                    } else if !shipped && !(self.routine_by_rules() && next.cards.iter().any(|c| c.id == id && self.as_written_allowed(next, c))) {
                        // The title is GitHub text: it reaches the Orchestrator as information.
                        let what = noun.to_lowercase();
                        self.wake_for(next, format!("A new {what} #{id} arrived in Inbox: {}", remote.title), false);
                    }
                }
            }
            keep_unsent_states(next);
            // A parent of a card that is not a card yet is a Spec: keep it for its rollup.
            let parents: Vec<CardId> = next.github.issues.values().filter_map(|m| m.parent).collect();
            for p in parents {
                if next.cards.iter().any(|c| c.id == p) {
                    continue;
                }
                if let Some(remote) = remotes.iter().find(|r| r.number == p) {
                    next.cards.push(Card {
                        id: p,
                        title: remote.title.clone(),
                        phase: Phase::inbox(),
                        waiting: false,
                        status: Status::Idle,
                        kind: CardKind::Spec,
                        created_at: now,
                        origin: origin(p),
                    });
                    next.github.issues.insert(
                        p,
                        IssueMirror {
                            database_id: remote.id,
                            state: remote.state,
                            not_planned: remote.not_planned,
                            labels: remote
                                .labels
                                .iter()
                                .filter(|l| !(inbox_mode && l.as_str() == INBOX_LABEL))
                                .cloned()
                                .collect(),
                            body: remote.body.clone(),
                            synced_body: remote.body.clone(),
                            ..Default::default()
                        },
                    );
                }
            }
            next.github.etag = etag;
            next.github.sync_status.imported_total += imported;
            next.github.sync_status.skipped_automated = next
                .github
                .items
                .iter()
                .filter(|(id, m)| {
                    let labels = next.github.issue_labels.get(id).map(Vec::as_slice).unwrap_or(&[]);
                    let state = next.github.issue_states.get(id).copied().unwrap_or_default();
                    m.automated && filter.matches(labels, state, Some(m)) && !next.cards.iter().any(|c| c.id == **id)
                })
                .count();
            if kind != crate::GITHUB_SOURCE {
                self.note_lapses(next, kind);
                self.order_as_source(next, kind);
            }
            events.extend(self.follow_statuses(next, &seen_before, name, noun));
        }
        for id in was_blocked {
            if !crate::plans::has_open_blocker(next, id) && !crate::plans::issue_closed(next, id) {
                self.wake_for(next, format!("Card #{id} is no longer blocked: its blockers are closed."), false);
            }
        }
        events.extend(self.follow_issue_states(next, &was_closed, kind, name, noun));
        events.extend(self.follow_pull_requests(next, &pulls));
        let mut error = None;
        while let Some(write) = next.github.outbox.first().cloned() {
            let Some(source) = &source else { break };
            // What the Source cannot take stays on the board only.
            if !crate::source::takes(caps, &write) {
                next.github.outbox.remove(0);
                continue;
            }
            if let Write::Create { issue, even_if_same_name } = write {
                match self.make_item(next, source.as_ref(), issue, even_if_same_name) {
                    Ok(()) => continue,
                    Err(e) => {
                        error = Some(e.to_string());
                        break;
                    }
                }
            }
            match next.source_write(&write).and_then(|w| source.send(&w)) {
                Ok(sent) => {
                    next.github.outbox.remove(0);
                    match (write, sent) {
                        (Write::SetBody { issue, body }, _) => {
                            if let Some(m) = next.github.issues.get_mut(&issue) {
                                m.synced_body = body;
                            }
                        }
                        (Write::SetStatus { issue, status, .. }, crate::ports::Sent::Done) => {
                            if let Some(m) = next.github.items.get_mut(&issue) {
                                m.status = Some(status);
                            }
                        }
                        (Write::SetStatus { issue, .. }, crate::ports::Sent::Kept(theirs)) => {
                            self.keep_their_status(next, issue, theirs, name, noun);
                        }
                        _ => {}
                    }
                }
                Err(e) => {
                    error = Some(e.to_string());
                    break;
                }
            }
        }
        let pending = next.github.outbox.len();
        let s = &mut next.github.sync_status;
        s.needs_sign_in = false;
        s.last_attempt_at = Some(now);
        s.issues_seen = next.github.issue_states.len();
        s.pending_writes = pending;
        match &error {
            Some(msg) => {
                s.last_result = Some(SyncResult::Error(format!(
                    "{pending} change(s) could not be sent to {name} and will be retried. ({msg})"
                )));
            }
            None => {
                s.last_success_at = Some(now);
                s.last_result = Some(if imported > 0 {
                    SyncResult::Imported(imported)
                } else if fetched {
                    SyncResult::Imported(0)
                } else {
                    SyncResult::Unchanged
                });
            }
        }
        self.tell_ready(next);
        events.push(Event::Synced { imported, pending_writes: pending, error });
        Ok(events)
    }
}

impl Engine {
    /// The other direction: a card that reached Done on the board closes its issue, and one that
    /// left Done reopens it. Called on every save, so every way of moving a card is covered. A
    /// move made by a pull already matches the issue and queues nothing.
    pub(crate) fn push_issue_states(&self, next: &mut BoardState) {
        let caps = self.source_capabilities(next);
        if caps.statuses {
            self.push_statuses(next);
        }
        let changed: Vec<(CardId, IssueState, bool)> = next
            .cards
            .iter()
            .filter_map(|c| {
                let before = self.state.cards.iter().find(|b| b.id == c.id)?;
                if before.phase.is_done() == c.phase.is_done() {
                    return None;
                }
                // A card of a Source the Project has left changes nothing there.
                if !is_local(next, c) && !next.source_kind().is_some_and(|k| crate::source::held_by(c, k)) {
                    return None;
                }
                let want = if c.phase.is_done() { IssueState::Closed } else { IssueState::Open };
                (next.github.issues.get(&c.id)?.state != want).then(|| (c.id, want, is_local(next, c)))
            })
            .collect();
        if changed.is_empty() {
            return;
        }
        let was_blocked: Vec<CardId> =
            next.cards.iter().map(|c| c.id).filter(|id| crate::plans::has_open_blocker(next, *id)).collect();
        for (issue, state, local) in changed {
            // A local card's state is only the board's: it unblocks, and nothing is sent.
            if local {
                if let Some(m) = next.github.issues.get_mut(&issue) {
                    m.state = state;
                }
                continue;
            }
            next.github.outbox.retain(|w| {
                !matches!(w, Write::CloseIssue { issue: i } | Write::ReopenIssue { issue: i } if *i == issue)
            });
            // A Source with statuses is told by status instead, in `push_statuses`.
            if caps.statuses {
                continue;
            }
            next.github.outbox.push(match state {
                IssueState::Closed => Write::CloseIssue { issue },
                IssueState::Open => Write::ReopenIssue { issue },
            });
        }
        keep_unsent_states(next);
        Self::refresh_derived(next);
        for id in was_blocked {
            if !crate::plans::has_open_blocker(next, id) && !crate::plans::issue_closed(next, id) {
                self.wake_for(next, format!("Card #{id} is no longer blocked: its blockers are closed."), false);
            }
        }
        next.github.sync_status.pending_writes = next.github.outbox.len();
    }

    /// GitHub says whether work is finished: a card with a closed issue belongs in Done, and a
    /// Done card whose issue was reopened goes back to Inbox. A running card is left until its
    /// run ends. This runs on every pull, a 304 included, so no card stays behind.
    fn follow_issue_states(
        &mut self,
        next: &mut BoardState,
        was_closed: &[CardId],
        kind: &str,
        name: &str,
        noun: &str,
    ) -> Vec<Event> {
        let moves: Vec<(CardId, Phase, Phase)> = next
            .cards
            .iter()
            .filter(|c| c.status != Status::Running && crate::source::held_by(c, kind))
            .filter_map(|c| {
                let state = next.github.issues.get(&c.id)?.state;
                let to = match state {
                    IssueState::Closed if !c.phase.is_done() => Phase::done(),
                    // A close still waiting to be sent is the board's own, not a reopening.
                    IssueState::Open
                        if c.phase.is_done()
                            && was_closed.contains(&c.id)
                            && !next.github.outbox.iter().any(|w| match w {
                                Write::CloseIssue { issue } => *issue == c.id,
                                Write::SetStatus { issue, status, .. } => {
                                    *issue == c.id && *status == crate::WorkStatus::Done
                                }
                                _ => false,
                            }) =>
                    {
                        Phase::inbox()
                    }
                    _ => return None,
                };
                Some((c.id, c.phase.clone(), to))
            })
            .collect();
        let mut events = vec![];
        for (card, from, to) in moves {
            next.put_card(card, &Dest { phase: to.clone(), waiting: false });
            if let Some(c) = next.cards.iter_mut().find(|c| c.id == card) {
                c.status = Status::Idle;
            }
            let why = if to.is_done() { "closed" } else { "reopened" };
            self.record(
                next,
                card,
                TimelineKind::Moved { from: from.clone(), to: to.clone(), by: Mover::Founder },
                format!("{noun} {why} on {name}, so the card moved from {from} to {to}"),
            );
            events.push(Event::CardMoved { card, from, to, by: Mover::Founder });
        }
        events
    }
}

/// Nothing about a local card is ever sent: there is no issue to send it to. Nor about a card
/// of a Source the Project no longer reads.
pub(crate) fn drop_local_writes(next: &mut BoardState) {
    let kind = next.source_kind();
    let elsewhere: Vec<CardId> = next
        .cards
        .iter()
        .filter(|c| !kind.is_some_and(|k| crate::source::held_by(c, k)))
        .map(|c| c.id)
        .collect();
    let crate::GithubSync { outbox, local_cards, .. } = &mut next.github;
    let local = |id: &CardId| local_cards.contains(id) || elsewhere.contains(id);
    let queued = outbox.len();
    outbox.retain(|w| match w {
        Write::SetBody { issue, .. }
        | Write::AddLabel { issue, .. }
        | Write::RemoveLabel { issue, .. }
        | Write::CloseIssue { issue }
        | Write::ReopenIssue { issue }
        | Write::SetStatus { issue, .. }
        | Write::PostResult { issue, .. } => !local(issue),
        // The card is the board's own until the item is made.
        Write::Create { .. } => true,
        Write::AddSubIssue { parent, child } => !local(parent) && !local(child),
        Write::AddBlockedBy { issue, blocker } => !local(issue) && !local(blocker),
    });
    if outbox.len() != queued {
        next.github.sync_status.pending_writes = outbox.len();
    }
}

/// Is this card one that exists only on this board (no GitHub issue behind it)?
pub(crate) fn is_local(state: &BoardState, card: &Card) -> bool {
    if card.origin.source.is_empty() {
        return crate::origin::legacy_origin(state, card).is_some_and(|o| o.source == crate::BOARD_SOURCE);
    }
    card.origin.source == crate::BOARD_SOURCE
}

/// Merge a remote issue into the card it belongs to.
fn merge_into_card(next: &mut BoardState, remote: &RemoteIssue, labels: Vec<String>, caps: crate::Capabilities) {
    let id = remote.number;
    let pending_parent = next.github.outbox.iter().find_map(|w| match w {
        Write::AddSubIssue { parent, child } if *child == id => Some(*parent),
        _ => None,
    });
    let mut blockers = remote.blocked_by.clone();
    for w in &next.github.outbox {
        if let Write::AddBlockedBy { issue, blocker } = w {
            if *issue == id && !blockers.contains(blocker) {
                blockers.push(*blocker);
            }
        }
    }
    let mirror = next.github.issues.entry(id).or_insert_with(|| IssueMirror {
        body: remote.body.clone(),
        synced_body: remote.body.clone(),
        ..Default::default()
    });
    // GitHub wins open or closed.
    mirror.state = remote.state;
    mirror.not_planned = remote.not_planned;
    mirror.database_id = remote.id;
    // A Source that keeps no parents or blockers leaves the board's own.
    if caps.parents {
        mirror.parent = pending_parent.or(remote.parent);
    }
    if caps.blockers {
        mirror.blocked_by = blockers;
    }
    // Labels follow GitHub, so one removed there goes here too; board additions not yet sent stay.
    mirror.labels = labels;
    for w in &next.github.outbox {
        if let Write::AddLabel { issue, label } = w {
            if *issue == id && !mirror.labels.contains(label) {
                mirror.labels.push(label.clone());
            }
        }
    }
}

/// Until a queued close or reopen reaches GitHub, the board's state of the issue stands.
fn keep_unsent_states(next: &mut BoardState) {
    for w in &next.github.outbox {
        let (issue, state) = match w {
            Write::CloseIssue { issue } => (*issue, IssueState::Closed),
            Write::ReopenIssue { issue } => (*issue, IssueState::Open),
            Write::SetStatus { issue, status, .. } => {
                let done = *status == crate::WorkStatus::Done;
                (*issue, if done { IssueState::Closed } else { IssueState::Open })
            }
            _ => continue,
        };
        if let Some(m) = next.github.issues.get_mut(&issue) {
            m.state = state;
        }
        next.github.issue_states.insert(issue, state);
    }
}

/// Body text is never merged. If only one side changed, that side wins; both changed keeps the
/// board's text and holds GitHub's in `body_conflict`.
fn body_conflict(next: &mut BoardState, remote: &RemoteIssue) -> Option<Event> {
    let id = remote.number;
    let mirror = next.github.issues.get_mut(&id)?;
    if remote.body == mirror.synced_body {
        return None;
    }
    let board_changed = mirror.body != mirror.synced_body;
    mirror.synced_body = remote.body.clone();
    let mut flagged = None;
    if !board_changed || mirror.body == remote.body {
        mirror.body = remote.body.clone();
    } else {
        mirror.body_conflict = Some(remote.body.clone());
        flagged = Some(Event::BodyConflictFlagged { card: id });
    }
    next.github.outbox.retain(|w| !matches!(w, Write::SetBody { issue, .. } if *issue == id));
    flagged
}

/// Move Ideas captured before the repo was connected into the local id space.
fn migrate_local_cards(next: &mut BoardState) {
    let legacy: Vec<CardId> = next
        .cards
        .iter()
        .filter(|c| c.id < LOCAL_ID_BASE && is_local(next, c))
        .map(|c| c.id)
        .collect();
    for old in legacy {
        remap_card(next, old, LOCAL_ID_BASE + old);
    }
}

/// Give a card a new id everywhere the board refers to it.
fn remap_card(next: &mut BoardState, old: CardId, new: CardId) {
    fn rekey<V>(m: &mut std::collections::BTreeMap<CardId, V>, old: CardId, new: CardId) {
        if let Some(v) = m.remove(&old) {
            m.insert(new, v);
        }
    }
    let swap = |id: &mut CardId| {
        if *id == old {
            *id = new;
        }
    };
    next.cards.iter_mut().filter(|c| c.id == old).for_each(|c| {
        c.id = new;
        c.origin = crate::origin::board_origin(old);
    });
    rekey(&mut next.timelines, old, new);
    rekey(&mut next.runs, old, new);
    rekey(&mut next.gates, old, new);
    rekey(&mut next.criteria, old, new);
    rekey(&mut next.plans, old, new);
    rekey(&mut next.proving, old, new);
    rekey(&mut next.return_counts, old, new);
    rekey(&mut next.orchestrator.sent_back, old, new);
    rekey(&mut next.merge_approvals, old, new);
    rekey(&mut next.carries, old, new);
    rekey(&mut next.spec_runs, old, new);
    for run in next.spec_runs.values_mut() {
        run.landed.iter_mut().for_each(swap);
        for set in [&mut run.members, &mut run.left_out, &mut run.paused_children] {
            if set.remove(&old) {
                set.insert(new);
            }
        }
    }
    rekey(&mut next.github.issues, old, new);
    next.carries.values_mut().for_each(|v| v.iter_mut().for_each(swap));
    next.waiting_order.iter_mut().for_each(swap);
    next.ledger.iter_mut().filter(|l| l.card == old).for_each(|l| l.card = new);
    next.github.local_cards.retain(|c| *c != old);
    if !next.github.local_cards.contains(&new) {
        next.github.local_cards.push(new);
    }
}
