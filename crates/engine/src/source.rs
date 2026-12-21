//! Where work comes from. The board reads Cards from one Source and writes back to it; branches,
//! pull requests and merges stay with the code host (the [`GitHub`] port). A Project can have
//! either without the other. No rule here names a particular Source: rules ask what it supports.

use std::sync::Arc;

use serde::{Deserialize, Serialize};

use crate::ports::{Created, GitHub, IssueList, NewItem, Sent, Source, SourceItem, SourceList, SourceWrite};
use crate::{BoardState, Card, CardId, Engine, EngineError, Write, GITHUB_SOURCE, TASKS_SOURCE};

/// Cards read from a Source whose keys are not numbers get their board ids from here up.
/// An id in this range means nothing else: `Card.origin` says where the card came from.
pub const KEYED_ID_BASE: CardId = 2_000_000_000_000;

/// Where a Project's work comes from.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum SourceChoice {
    /// Issues of the connected repo. Nothing until one is connected.
    #[default]
    Github,
    /// Tasks of one dpaperwork Project. The token is in the keychain, never here.
    Dpaperwork {
        address: String,
        project_id: String,
        project_name: String,
        /// Further Projects of the same Workspace. Cards made on the board go to the first.
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        more: Vec<crate::ports::SourceProject>,
    },
    /// No Source: Cards are made on the board.
    None,
}

/// An item's own status, for a Source that keeps one.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum WorkStatus {
    Backlog,
    Todo,
    InProgress,
    Review,
    Done,
}

impl WorkStatus {
    pub const ALL: [WorkStatus; 5] = [Self::Backlog, Self::Todo, Self::InProgress, Self::Review, Self::Done];

    pub fn key(self) -> &'static str {
        match self {
            Self::Backlog => "backlog",
            Self::Todo => "todo",
            Self::InProgress => "in_progress",
            Self::Review => "review",
            Self::Done => "done",
        }
    }

    /// As a person reads it.
    pub fn label(self) -> &'static str {
        match self {
            Self::Backlog => "Backlog",
            Self::Todo => "To do",
            Self::InProgress => "In progress",
            Self::Review => "Review",
            Self::Done => "Done",
        }
    }

    pub fn parse(key: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|s| s.key() == key)
    }
}

/// What the board keeps about an item beyond what an issue has.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct ItemMeta {
    pub key: String,
    pub label: String,
    pub title: String,
    pub mine: bool,
    pub automated: bool,
    /// The project it was read from, for a Source that reads by project.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub project: String,
    /// Assigned to a person other than the one connected.
    #[serde(default)]
    pub others: bool,
    pub priority: u8,
    pub order: i64,
    pub status: Option<WorkStatus>,
}

/// Why a card needs the person to say what happens to it now that its item changed.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Lapse {
    /// The item is in Trash, or the connected person can no longer see it.
    Gone,
    /// The item no longer matches what the Project takes.
    Unmatched,
    /// A card captured offline found an open item of its name when it was sent.
    SameName { key: String, label: String },
}

/// The answer to a [`Lapse`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LapseChoice {
    /// The card stays, on the board only.
    Keep,
    /// Make a new item although one of the name exists.
    MakeAnyway,
    /// The card becomes the card of the item that already exists.
    UseExisting,
    /// The card leaves the board. Its records and anything it built are kept.
    Delete,
}

/// A result posted on a finished card's item.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct SentResult {
    pub text: String,
    pub link: Option<String>,
}

/// What a Source can do. The board works when any of these is missing.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct Capabilities {
    pub parents: bool,
    pub blockers: bool,
    pub labels: bool,
    /// Items have a status of their own that can be written.
    pub statuses: bool,
    /// A finished Card's result can be posted on its item.
    pub results: bool,
    /// The item's text can be written from the board.
    pub text: bool,
    /// New items can be made from the board.
    pub create: bool,
    /// Parents and blockers can be added to items that exist.
    pub links: bool,
    /// An item that is part of another can have parts of its own.
    pub nested: bool,
    /// It can show a card to its owner and take their replies (ADR 0020).
    #[serde(default)]
    pub exchange: bool,
}

/// A Source as the board and its screens name it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SourceInfo {
    /// The value of [`crate::CardOrigin::source`] for its Cards.
    pub kind: &'static str,
    /// "GitHub", "dpaperwork".
    pub name: &'static str,
    /// "Issue", "Task".
    pub noun: &'static str,
    pub capabilities: Capabilities,
}

/// GitHub issues, read and written through the code host's own port.
pub(crate) struct GitHubIssues(pub Arc<dyn GitHub>);

impl GitHubIssues {
    fn number(key: &str) -> Result<CardId, EngineError> {
        key.parse().map_err(|_| EngineError::Invalid(format!("{key} is not an issue number")))
    }
}

/// An issue as an item, linking to its page in `repo`.
fn item_of(number: CardId, repo: Option<&str>) -> SourceItem {
    SourceItem {
        key: number.to_string(),
        label: format!("#{number}"),
        url: repo.map(|r| format!("https://github.com/{r}/issues/{number}")),
        ..Default::default()
    }
}

impl GitHubIssues {
    /// The issue list as items, with the pull requests read in the same call.
    pub(crate) fn items(list: IssueList, repo: Option<&str>) -> SourceList {
        match list {
            IssueList::NotModified => SourceList::Unchanged,
            IssueList::Modified { etag, issues, pulls } => SourceList::Modified {
                cursor: etag,
                items: issues
                    .into_iter()
                    .map(|i| SourceItem {
                        reference: i.id,
                        parent: i.parent.map(|p| p.to_string()),
                        blocked_by: i.blocked_by.iter().map(ToString::to_string).collect(),
                        title: i.title,
                        body: i.body,
                        labels: i.labels,
                        state: i.state,
                        not_planned: i.not_planned,
                        ..item_of(i.number, repo)
                    })
                    .collect(),
                pulls,
            },
        }
    }
}

impl Source for GitHubIssues {
    fn info(&self) -> SourceInfo {
        SourceInfo {
            kind: GITHUB_SOURCE,
            name: "GitHub",
            noun: "Issue",
            capabilities: Capabilities {
                parents: true,
                blockers: true,
                labels: true,
                text: true,
                create: true,
                links: true,
                nested: true,
                ..Default::default()
            },
        }
    }

    fn list(&self, cursor: Option<&str>) -> Result<SourceList, EngineError> {
        Ok(Self::items(self.0.list_issues(cursor)?, None))
    }

    /// An issue is made from its title; text, parent and labels follow as writes.
    fn create(&self, new: &NewItem) -> Result<Created, EngineError> {
        Ok(Created::Made(item_of(self.0.create_issue(&new.title)?, None)))
    }

    fn send(&self, write: &SourceWrite) -> Result<Sent, EngineError> {
        match write {
            // GitHub keeps no statuses and takes no results; neither is ever queued for it.
            SourceWrite::SetStatus { .. } | SourceWrite::PostResult { .. } => Ok(()),
            SourceWrite::AddLabel { key, label } => self.0.add_label(Self::number(key)?, label),
            SourceWrite::RemoveLabel { key, label } => self.0.remove_label(Self::number(key)?, label),
            SourceWrite::SetText { key, text } => self.0.set_body(Self::number(key)?, text),
            SourceWrite::AddChild { parent, child_reference, .. } => {
                self.0.add_sub_issue(Self::number(parent)?, *child_reference)
            }
            SourceWrite::AddBlocker { key, blocker_reference, .. } => {
                self.0.add_blocked_by(Self::number(key)?, *blocker_reference)
            }
            SourceWrite::Close { key } => self.0.close_issue(Self::number(key)?),
            SourceWrite::Reopen { key } => self.0.reopen_issue(Self::number(key)?),
        }
        .map(|()| Sent::Done)
    }
}

/// A repo written `owner/name`.
pub fn check_repo(repo: &str) -> Result<String, EngineError> {
    let repo = repo.trim().trim_matches('/').to_string();
    let mut parts = repo.split('/');
    match (parts.next(), parts.next(), parts.next()) {
        (Some(o), Some(n), None) if !o.is_empty() && !n.is_empty() && !repo.contains(char::is_whitespace) => Ok(repo),
        _ => Err(EngineError::Invalid(format!("\"{repo}\" is not a repo. Fix: write it owner/name, for example me/app."))),
    }
}

/// GitHub issues of several repos at once: every Codebase's repo and an optional repo that holds
/// only issues. An item's key is `owner/name#12`, so the same number in two repos is two items,
/// and a write goes to the repo the issue is in.
pub(crate) struct GitHubRepos(pub Vec<(String, Arc<dyn GitHub>)>);

impl GitHubRepos {
    fn key(repo: &str, number: CardId) -> String {
        format!("{repo}#{number}")
    }

    /// The repo's handle and the issue's number, from a key.
    fn at(&self, key: &str) -> Result<(&Arc<dyn GitHub>, CardId), EngineError> {
        let (repo, number) = key.rsplit_once('#').ok_or_else(|| EngineError::Invalid(format!("{key} is not an issue of a repo")))?;
        let host = self
            .0
            .iter()
            .find(|(r, _)| r == repo)
            .map(|(_, h)| h)
            .ok_or_else(|| EngineError::Invalid(format!("{repo} is not one of this Factory's repos. Fix: add it in the Factory's Source.")))?;
        Ok((host, GitHubIssues::number(number)?))
    }

    fn item(repo: &str, number: CardId) -> SourceItem {
        let name = repo.rsplit('/').next().unwrap_or(repo);
        SourceItem {
            key: Self::key(repo, number),
            label: format!("{name}#{number}"),
            url: Some(format!("https://github.com/{repo}/issues/{number}")),
            ..Default::default()
        }
    }
}

impl Source for GitHubRepos {
    fn info(&self) -> SourceInfo {
        GitHubIssues(self.0[0].1.clone()).info()
    }

    /// The cursor holds each repo's ETag. A repo that changed makes every repo be read in full,
    /// because a list that is `Modified` is every item there is.
    fn list(&self, cursor: Option<&str>) -> Result<SourceList, EngineError> {
        let sent: std::collections::BTreeMap<String, String> = cursor.and_then(|c| serde_json::from_str(c).ok()).unwrap_or_default();
        let mut lists = vec![];
        for (repo, host) in &self.0 {
            lists.push(host.list_issues(sent.get(repo).map(String::as_str))?);
        }
        if lists.iter().all(|l| matches!(l, IssueList::NotModified)) && sent.len() == self.0.len() {
            return Ok(SourceList::Unchanged);
        }
        let mut etags = std::collections::BTreeMap::new();
        let mut items = vec![];
        for ((repo, host), list) in self.0.iter().zip(lists) {
            let list = match list {
                IssueList::NotModified => host.list_issues(None)?,
                modified => modified,
            };
            let IssueList::Modified { etag, issues, .. } = list else { continue };
            etags.extend(etag.map(|e| (repo.clone(), e)));
            for i in issues {
                items.push(SourceItem {
                    reference: i.id,
                    parent: i.parent.map(|p| Self::key(repo, p)),
                    blocked_by: i.blocked_by.iter().map(|b| Self::key(repo, *b)).collect(),
                    title: i.title,
                    body: i.body,
                    labels: i.labels,
                    state: i.state,
                    not_planned: i.not_planned,
                    ..Self::item(repo, i.number)
                });
            }
        }
        let cursor = serde_json::to_string(&etags).ok();
        Ok(SourceList::Modified { cursor, items, pulls: vec![] })
    }

    /// New issues are made in the first repo: the issues-only one when there is one.
    fn create(&self, new: &NewItem) -> Result<Created, EngineError> {
        let (repo, host) = &self.0[0];
        Ok(Created::Made(Self::item(repo, host.create_issue(&new.title)?)))
    }

    fn send(&self, write: &SourceWrite) -> Result<Sent, EngineError> {
        match write {
            SourceWrite::SetStatus { .. } | SourceWrite::PostResult { .. } => Ok(()),
            SourceWrite::AddLabel { key, label } => self.at(key).and_then(|(h, n)| h.add_label(n, label)),
            SourceWrite::RemoveLabel { key, label } => self.at(key).and_then(|(h, n)| h.remove_label(n, label)),
            SourceWrite::SetText { key, text } => self.at(key).and_then(|(h, n)| h.set_body(n, text)),
            SourceWrite::AddChild { parent, child_reference, .. } => {
                self.at(parent).and_then(|(h, n)| h.add_sub_issue(n, *child_reference))
            }
            SourceWrite::AddBlocker { key, blocker_reference, .. } => {
                self.at(key).and_then(|(h, n)| h.add_blocked_by(n, *blocker_reference))
            }
            SourceWrite::Close { key } => self.at(key).and_then(|(h, n)| h.close_issue(n)),
            SourceWrite::Reopen { key } => self.at(key).and_then(|(h, n)| h.reopen_issue(n)),
        }
        .map(|()| Sent::Done)
    }
}

/// An address a token may be sent to: https, or http on this computer only.
pub fn check_address(address: &str) -> Result<String, EngineError> {
    let address = address.trim().trim_end_matches('/');
    let refuse = |why: &str| {
        Err(EngineError::Invalid(format!("{why} Fix: use the address of your dpaperwork, such as https://app.dpaperwork.in.")))
    };
    let Some((scheme, rest)) = address.split_once("://") else { return refuse("That is not a web address.") };
    let host_port = rest.split(['/', '?', '#']).next().unwrap_or_default();
    if host_port.is_empty() || host_port.contains('@') || address.contains(['?', '#']) || address.contains(char::is_whitespace) {
        return refuse("That address cannot be used.");
    }
    let host = match host_port.strip_prefix('[') {
        Some(v6) => v6.split(']').next().unwrap_or_default(),
        None => host_port.split(':').next().unwrap_or_default(),
    };
    let local = host == "localhost" || host == "127.0.0.1" || host == "::1" || host.ends_with(".localhost");
    match scheme.to_ascii_lowercase().as_str() {
        "https" => Ok(address.to_string()),
        "http" if local => Ok(address.to_string()),
        "http" => refuse("The token would cross the network unprotected: only https is allowed, except on this computer."),
        _ => refuse("Only https addresses are used."),
    }
}

/// The secret that holds a Source's token, one per address so it is only ever sent there.
pub(crate) fn token_name(address: &str) -> String {
    format!("source:{address}")
}

/// The token to open an address with: the one given, or, when none is, the one signing in saved.
pub(crate) fn signed_in_token(secrets: &dyn crate::ports::SecretStore, address: &str, given: &str) -> Result<String, EngineError> {
    let given = given.trim();
    if !given.is_empty() {
        return Ok(given.to_string());
    }
    secrets.get(&token_name(address))?.filter(|t| !t.is_empty()).ok_or_else(|| {
        EngineError::Invalid("dpaperwork is not signed in on this computer. Fix: press Sign in with dpaperwork.".into())
    })
}

/// Is this card one the named Source holds?
pub(crate) fn held_by(card: &Card, kind: &str) -> bool {
    // A card saved with no origin and nothing to tell it by was read from GitHub.
    card.origin.source == kind || (card.origin.source.is_empty() && kind == GITHUB_SOURCE)
}

impl BoardState {
    /// The kind of Source the Project reads now, if any.
    pub fn source_kind(&self) -> Option<&'static str> {
        match &self.github.source {
            SourceChoice::Github => (self.github.repo.is_some() || !self.github.issue_repos.is_empty()).then_some(GITHUB_SOURCE),
            SourceChoice::Dpaperwork { .. } => Some(TASKS_SOURCE),
            SourceChoice::None => None,
        }
    }

    /// The board's id for a Source's key, giving out a new one the first time.
    pub(crate) fn id_for(&mut self, kind: &str, key: &str) -> Result<CardId, EngineError> {
        // An issue of one repo is its number; with several repos the key says which repo too.
        if kind == GITHUB_SOURCE && !key.contains('#') {
            return GitHubIssues::number(key);
        }
        let full = format!("{kind}:{key}");
        if let Some(id) = self.github.keys.get(&full) {
            return Ok(*id);
        }
        let id = self.github.keys.values().max().map_or(KEYED_ID_BASE, |m| *m) + 1;
        self.github.keys.insert(full, id);
        Ok(id)
    }

    /// The Source's key for a card of its own.
    pub(crate) fn key_of(&self, id: CardId) -> String {
        self.cards
            .iter()
            .find(|c| c.id == id && !c.origin.key.is_empty())
            .map(|c| c.origin.key.clone())
            .or_else(|| self.github.keys.iter().find(|(_, v)| **v == id).and_then(|(k, _)| Some(k.split_once(':')?.1.to_string())))
            .unwrap_or_else(|| id.to_string())
    }

    /// A queued write in the Source's own terms.
    pub(crate) fn source_write(&self, write: &Write) -> Result<SourceWrite, EngineError> {
        Ok(match write {
            Write::AddLabel { issue, label } => SourceWrite::AddLabel { key: self.key_of(*issue), label: label.clone() },
            Write::RemoveLabel { issue, label } => SourceWrite::RemoveLabel { key: self.key_of(*issue), label: label.clone() },
            Write::SetBody { issue, body } => SourceWrite::SetText { key: self.key_of(*issue), text: body.clone() },
            Write::AddSubIssue { parent, child } => SourceWrite::AddChild {
                parent: self.key_of(*parent),
                child: self.key_of(*child),
                child_reference: self.reference_of(*child)?,
            },
            Write::AddBlockedBy { issue, blocker } => SourceWrite::AddBlocker {
                key: self.key_of(*issue),
                blocker: self.key_of(*blocker),
                blocker_reference: self.reference_of(*blocker)?,
            },
            Write::CloseIssue { issue } => SourceWrite::Close { key: self.key_of(*issue) },
            Write::ReopenIssue { issue } => SourceWrite::Reopen { key: self.key_of(*issue) },
            Write::SetStatus { issue, status, expected } => {
                SourceWrite::SetStatus { key: self.key_of(*issue), status: *status, expected: *expected }
            }
            Write::PostResult { issue, text, link } => SourceWrite::PostResult {
                key: self.key_of(*issue),
                text: text.clone(),
                link: link.clone(),
                once: format!("card-{issue}"),
            },
            // Creating is not a write: see `sync.rs`.
            Write::Create { .. } => return Err(EngineError::Invalid("an item is made, not written".into())),
        })
    }

    /// GitHub's database id for an issue; unknown until a pull has seen it. A Source that links by
    /// key alone has none, and needs none.
    fn reference_of(&self, id: CardId) -> Result<u64, EngineError> {
        if self.source_kind() != Some(GITHUB_SOURCE) {
            return Ok(0);
        }
        Engine::database_id(self, id)
    }
}

/// Whether an item with this status counts as done.
pub(crate) fn state_of(status: WorkStatus) -> crate::IssueState {
    if status == WorkStatus::Done { crate::IssueState::Closed } else { crate::IssueState::Open }
}

/// Can a Source with these capabilities take this write?
pub(crate) fn takes(capabilities: Capabilities, write: &Write) -> bool {
    match write {
        Write::AddLabel { .. } | Write::RemoveLabel { .. } => capabilities.labels,
        Write::SetBody { .. } => capabilities.text,
        Write::AddSubIssue { .. } | Write::AddBlockedBy { .. } => capabilities.links,
        Write::SetStatus { .. } => capabilities.statuses,
        Write::PostResult { .. } => capabilities.results,
        Write::Create { .. } => capabilities.create,
        Write::CloseIssue { .. } | Write::ReopenIssue { .. } => true,
    }
}

impl Engine {
    /// The Project's Source, ready to read. `None` when it has none.
    pub(crate) fn source(&self) -> Result<Option<Arc<dyn Source>>, EngineError> {
        Ok(match &self.state.github.source {
            SourceChoice::Github if !self.state.github.issue_repos.is_empty() => {
                let repos = self
                    .state
                    .github
                    .issue_repos
                    .iter()
                    .map(|r| Ok((r.clone(), self.ports.github.for_repo(r)?)))
                    .collect::<Result<Vec<_>, EngineError>>()?;
                Some(Arc::new(GitHubRepos(repos)) as Arc<dyn Source>)
            }
            SourceChoice::Github => self
                .state
                .github
                .repo
                .as_ref()
                .map(|_| Arc::new(GitHubIssues(self.ports.github.clone())) as Arc<dyn Source>),
            SourceChoice::Dpaperwork { address, project_id, more, .. } => {
                let mut opened = self.opened.lock().unwrap();
                if let Some((_, source)) = opened.as_ref().filter(|(c, _)| *c == self.state.github.source) {
                    return Ok(Some(source.clone()));
                }
                let token = self.ports.secrets.get(&token_name(address))?.ok_or_else(|| {
                    EngineError::Source("the dpaperwork token is not on this computer. Fix: connect dpaperwork again.".into())
                })?;
                let projects: Vec<String> = std::iter::once(project_id.clone()).chain(more.iter().map(|p| p.id.clone())).collect();
                let source = self.ports.sources.open(address, &token, &projects);
                *opened = Some((self.state.github.source.clone(), source.clone()));
                Some(source)
            }
            SourceChoice::None => None,
        })
    }
}
