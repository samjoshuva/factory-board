//! The new-factory flow, behind `Factories`: a draft that is kept until Create, and nothing
//! written anywhere before it. This is the local path: start from scratch, a home on this
//! machine, a name and Codebases, a Template, no Source, review, create (`docs/adr/0016`).
//!
//! - The draft lives in the saved index. Every command but [`FactoryCommand::CreateFactory`]
//!   only changes it.
//! - Review is read by the board from the drafted files, never from what was typed: every file
//!   in full ([`DraftFile`]) and every command ([`DraftView::way`]), as Setup shows them.
//! - Reviewing notes what each file holds on disk. Create is refused when any changed since, or
//!   when the files the draft would write are no longer the ones that were read.

use serde::{Deserialize, Serialize};

use super::{Codebase, Factories, FactoryEvent, FactorySummary, HomeRepo};
use crate::factory_file::{self, FactoryCodebase, FactoryFile};
use crate::ports::{PrSpec, RepoSummary};
use crate::setup::{SetupDraft, SetupFiles, SetupState, WayOfWorking};
use crate::{config, connect, skills, blueprint, Command, Engine, EngineError, SourceChoice};

/// How a draft was started. Linking a home that holds a Factory comes later.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum DraftStart {
    Scratch,
    /// A folder or repo checkout that already holds `.factory/`: the draft fills in from its
    /// Factory file, and Create writes nothing the home already has.
    Link { folder: String },
    /// A Bundle file's text: a whole Factory, or only a Blueprint.
    Bundle { text: String },
    /// One folder to build in, and nothing else asked: the draft fills itself from it and opens
    /// at the review. A folder that already holds a Factory is linked instead.
    Folder { folder: String },
}

/// Where the Factory's own files live. Whatever the home, the Factory runs from a folder on this
/// machine; a GitHub repo is where those files are published at Create, never before.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum DraftHome {
    /// A folder on this machine.
    Local { folder: String },
    /// A repo that exists, with its local copy. Create opens a pull request; the default
    /// branch is never pushed.
    ExistingRepo { repo: String, folder: String },
    /// A repo made at Create, with a first commit. `folder` is the folder on this machine that
    /// becomes its local copy. `name` is the repo's name; empty means named after the Factory.
    NewRepo {
        folder: String,
        private: bool,
        #[serde(default)]
        name: String,
    },
}

impl DraftHome {
    pub(super) fn folder(&self) -> &str {
        match self {
            DraftHome::Local { folder } | DraftHome::ExistingRepo { folder, .. } | DraftHome::NewRepo { folder, .. } => folder,
        }
    }

    pub(super) fn folder_str(&self) -> &str {
        self.folder()
    }

    fn with_folder(&self, folder: String) -> DraftHome {
        match self {
            DraftHome::Local { .. } => DraftHome::Local { folder },
            DraftHome::ExistingRepo { repo, .. } => DraftHome::ExistingRepo { repo: repo.clone(), folder },
            DraftHome::NewRepo { private, name, .. } => DraftHome::NewRepo { folder, private: *private, name: name.clone() },
        }
    }
}

/// A repo's name as a Factory's name makes it: lower case, words joined by dashes.
fn repo_slug(name: &str) -> String {
    let mut out = String::new();
    for c in name.chars() {
        if c.is_ascii_alphanumeric() {
            out.push(c.to_ascii_lowercase());
        } else if !out.ends_with('-') {
            out.push('-');
        }
    }
    out.trim_matches('-').to_string()
}

/// The name the new repo gets: the one typed, else the Factory's.
fn new_repo_slug(home: &DraftHome, factory_name: &str) -> String {
    match home {
        DraftHome::NewRepo { name, .. } if !repo_slug(name).is_empty() => repo_slug(name),
        _ => repo_slug(factory_name),
    }
}

/// The GitHub repos the Source reads issues from: each Codebase's own and an optional repo that
/// holds only issues. Kept with the draft; it matters only when the Source is GitHub issues, and
/// the Factory file records each Codebase's repo whichever Source is chosen.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct DraftGithub {
    /// By Codebase name, as `owner/name`.
    #[serde(default)]
    pub codebase_repos: std::collections::BTreeMap<String, String>,
    #[serde(default)]
    pub issues_repo: Option<String>,
}

impl DraftGithub {
    /// Every repo issues are read from, the issues-only one first (new issues are made there).
    pub fn repos(&self, codebases: &[DraftCodebase]) -> Vec<String> {
        let mut out: Vec<String> = self.issues_repo.iter().cloned().collect();
        for c in codebases {
            if let Some(r) = self.codebase_repos.get(&c.name) {
                if !out.contains(r) {
                    out.push(r.clone());
                }
            }
        }
        out
    }
}

/// The steps of the flow, in order. The rail shows them.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DraftStep {
    Start,
    Home,
    Factory,
    #[serde(alias = "workflow")]
    Blueprint,
    Source,
    Review,
}

const STEPS: [DraftStep; 6] = [DraftStep::Start, DraftStep::Home, DraftStep::Factory, DraftStep::Blueprint, DraftStep::Source, DraftStep::Review];

/// One Codebase as typed into the draft.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DraftCodebase {
    pub name: String,
    pub folder: String,
    /// `owner/name` on GitHub, when the Codebase is a copy of a repo.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub repo: Option<String>,
    /// One sentence on what it owns.
    #[serde(default)]
    pub owns: String,
}

/// One file Create writes, and what it holds now. `folder` is where it goes: the home, or a Codebase.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DraftFile {
    pub folder: String,
    pub path: String,
    pub text: String,
    /// What the file holds on disk; none when it is new. At review time, once reviewed.
    pub before: Option<String>,
}

/// The new Factory being worked out. One at a time.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct FactoryDraft {
    pub start: DraftStart,
    pub step: DraftStep,
    /// The furthest step the person has been to. An answer filled in for them past it has not
    /// been read yet, so the rail does not call it done. A draft kept before this was is not held back.
    #[serde(default = "last_step")]
    pub furthest: DraftStep,
    pub home: Option<DraftHome>,
    pub name: String,
    pub description: String,
    pub codebases: Vec<DraftCodebase>,
    pub template: Option<String>,
    /// The Blueprint said in words instead of taken from a Template: the drafting agent's files
    /// for the whole Factory, kept in the paths a Setup uses. Set or `template`, never both.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub setup: Option<SetupDraft>,
    pub source: Option<SourceChoice>,
    #[serde(default)]
    pub github: DraftGithub,
    /// The Bundle imported at Start, as text. Its Blueprint stands in for a Template.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub bundle: Option<String>,
    /// The files as they were read in review, with what each held on disk then. Any change to
    /// the draft clears it.
    #[serde(default)]
    pub reviewed: Option<Vec<DraftFile>>,
    /// The Codebases whose "owns" sentence an agent is drafting now.
    #[serde(default)]
    pub drafting_owns: Vec<String>,
    /// A linked home's Codebases are the folders its file lists, which are not this machine's
    /// until the person finds, clones or picks each. False until they have.
    #[serde(default = "yes")]
    pub codebases_confirmed: bool,
    /// A linked home already holds its Blueprints file, so no Template is needed.
    #[serde(default)]
    #[serde(alias = "workflow_in_home")]
    pub blueprint_in_home: bool,
}

fn yes() -> bool {
    true
}

fn last_step() -> DraftStep {
    DraftStep::Review
}

/// The words-and-agent draft of the Blueprint, as a person reads it; the files themselves are
/// [`DraftView::files`].
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct DraftSetupView {
    pub number: u32,
    pub state: SetupState,
    /// What was said that the files answer: how they work, then each change asked for.
    pub words: Vec<String>,
    /// What was said last, until a draft answers it.
    pub asked: Option<String>,
    pub failure: Option<String>,
    /// The agent's own account. Shown as that, never as what the files do.
    pub summary: String,
    pub cost_usd: f64,
}

/// The draft as a person reads it.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct DraftView {
    pub draft: FactoryDraft,
    /// The Blueprint said in words, when it was.
    pub setup: Option<DraftSetupView>,
    /// The steps whose answers are in. A step can be gone to once every step before it is done.
    pub done: Vec<DraftStep>,
    /// Every file Create would write, in full, from the drafted files. Empty until there is
    /// enough to draft them from.
    pub files: Vec<DraftFile>,
    /// How the Factory would work, read from the drafted files, with every command it runs.
    pub way: Option<WayOfWorking>,
    /// Notes the board wants read, such as what a drafted Codebase file assumed.
    pub notes: Vec<String>,
    /// Why Create cannot be used yet. Empty when it can.
    pub problems: Vec<String>,
    /// The files have been read in review and nothing changed since.
    pub reviewed: bool,
    /// For a home that is a new repo: the name it will be made with.
    pub new_repo_name: Option<String>,
    /// For a home that is a GitHub repo: what Create will do there, in a sentence.
    pub home_effect: Option<String>,
    /// Codebase folders of a linked home that are not on this machine yet.
    pub absent_folders: Vec<String>,
    /// The imported Bundle, every phase, command, skill and instruction in full; none when there is not one.
    pub import: Option<super::bundle::BundleImportView>,
}

fn refuse<T>(text: impl Into<String>) -> Result<T, EngineError> {
    Err(EngineError::Invalid(text.into()))
}

impl FactoryDraft {
    pub(super) fn changed(&mut self) {
        self.reviewed = None;
        if self.step == DraftStep::Review {
            self.step = DraftStep::Source;
        }
    }

    fn has(&self, step: DraftStep) -> bool {
        match step {
            DraftStep::Start => true,
            DraftStep::Home => self.home.as_ref().is_some_and(|h| !h.folder().trim().is_empty()),
            DraftStep::Factory => {
                !self.name.trim().is_empty()
                    && !self.codebases.is_empty()
                    && self.codebases_confirmed
                    && self.codebases.iter().all(|c| !c.folder.trim().is_empty())
            }
            DraftStep::Blueprint => self.blueprint_chosen() || self.blueprint_in_home,
            DraftStep::Source => self.source.is_some(),
            DraftStep::Review => self.reviewed.is_some(),
        }
    }

    /// A Template is chosen, the words have drafted files (an earlier draft stands after a failed
    /// one), or a Bundle was imported.
    pub(super) fn blueprint_chosen(&self) -> bool {
        self.template.is_some() || self.bundle.is_some() || self.setup.as_ref().is_some_and(|s| s.state != SetupState::Drafting && !s.files.is_empty())
    }

    fn linked(&self) -> bool {
        matches!(self.start, DraftStart::Link { .. })
    }

    pub(super) fn home_folder(&self) -> &str {
        self.home.as_ref().map(|h| h.folder()).unwrap_or_default()
    }
}

impl Factories {
    /// A saved draft may name a Template this version no longer ships: the choice is dropped and
    /// the person is taken back to make it again, keeping the rest.
    pub(super) fn recover_draft_template(&mut self) -> Result<(), EngineError> {
        let Some(draft) = self.index.draft.as_mut().filter(|d| d.template.as_deref().is_some_and(|id| template_of(id).is_err())) else { return Ok(()) };
        draft.template = None;
        draft.reviewed = None;
        draft.step = draft.step.min(DraftStep::Blueprint);
        draft.furthest = draft.furthest.min(DraftStep::Blueprint);
        self.store.save_index(&self.index)
    }
}

fn template_of(id: &str) -> Result<&'static crate::templates::Template, EngineError> {
    crate::templates::ALL
        .iter()
        .find(|t| t.id == id)
        .ok_or_else(|| EngineError::Invalid(format!("there is no template \"{id}\". Fix: pick one from the list.")))
}

/// `owner/name`, the way GitHub spells it.
fn valid_repo(repo: &str) -> bool {
    let ok = |s: &str| !s.is_empty() && s.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.'));
    matches!(repo.split_once('/'), Some((o, n)) if ok(o) && ok(n))
}

/// `owner/name` of the `origin` remote in a git config's text, when it is on github.com.
fn github_origin(config: &str) -> Option<String> {
    let mut in_origin = false;
    for line in config.lines().map(str::trim) {
        if line.starts_with('[') {
            in_origin = line.replace(' ', "") == "[remote\"origin\"]";
            continue;
        }
        let Some((key, url)) = line.split_once('=') else { continue };
        if in_origin && key.trim() == "url" {
            let url = url.trim();
            let path = ["git@github.com:", "https://github.com/", "ssh://git@github.com/"].iter().find_map(|p| url.strip_prefix(p))?;
            let path = path.trim_end_matches('/');
            let path = path.strip_suffix(".git").unwrap_or(path);
            return valid_repo(path).then(|| path.to_string());
        }
    }
    None
}

fn clean(folder: &str) -> String {
    folder.trim().trim_end_matches('/').to_string()
}

impl Factories {
    /// Nothing has been set up yet: the app opens the new-factory flow instead of a board.
    pub fn first_visit(&self) -> bool {
        self.index.factories.iter().all(|f| f.codebases.is_empty() && f.home.is_none())
    }

    pub(super) fn draft_mut(&mut self) -> Result<&mut FactoryDraft, EngineError> {
        self.index.draft.as_mut().ok_or_else(|| EngineError::Invalid("there is no new Factory being made. Fix: start one first.".into()))
    }

    /// Change the draft and keep it. On a refusal the draft is as it was.
    pub(super) fn edit(&mut self, change: impl FnOnce(&mut FactoryDraft) -> Result<(), EngineError>) -> Result<Vec<FactoryEvent>, EngineError> {
        let draft = self.draft_mut()?;
        let mut next = draft.clone();
        change(&mut next)?;
        next.changed();
        let step = next.step;
        self.index.draft = Some(next);
        self.store.save_index(&self.index)?;
        Ok(vec![FactoryEvent::DraftChanged { step }])
    }

    pub(super) fn dispatch_draft(&mut self, command: super::FactoryCommand) -> Result<Vec<FactoryEvent>, EngineError> {
        use super::FactoryCommand as C;
        match command {
            C::StartDraft { start } => {
                let mut draft = FactoryDraft {
                    start: start.clone(),
                    step: DraftStep::Home,
                    furthest: DraftStep::Home,
                    home: None,
                    name: String::new(),
                    description: String::new(),
                    codebases: vec![],
                    template: None,
                    setup: None,
                    source: None,
                    github: DraftGithub::default(),
                    bundle: None,
                    reviewed: None,
                    drafting_owns: vec![],
                    codebases_confirmed: true,
                    blueprint_in_home: false,
                };
                if start == DraftStart::Scratch {
                    draft.template = Some("software".into());
                }
                if let DraftStart::Link { folder } = &start {
                    self.fill_from_home(&mut draft, &clean(folder))?;
                }
                if let DraftStart::Bundle { text } = &start {
                    self.fill_from_bundle(&mut draft, text)?;
                }
                if let DraftStart::Folder { folder } = &start {
                    self.fill_from_folder(&mut draft, &clean(folder))?;
                }
                self.draft_token = None;
                self.index.draft = Some(draft);
                self.store.save_index(&self.index)?;
                // However much the start filled in, the person goes through it one step at a time.
                Ok(vec![FactoryEvent::DraftChanged { step: self.draft_mut()?.step }])
            }
            C::DiscardDraft => {
                self.index.draft = None;
                self.store.save_index(&self.index)?;
                Ok(vec![FactoryEvent::DraftDiscarded])
            }
            C::GoToStep { step } => {
                let draft = self.draft_mut()?;
                if step == DraftStep::Review {
                    return refuse("the review opens when you ask for it. Fix: press Review on the last step.");
                }
                if let Some(missing) = STEPS.iter().take_while(|s| **s < step).find(|s| !draft.has(**s)) {
                    return refuse(format!("{} is not done yet. Fix: finish it before going on to {}.", label(*missing), label(step)));
                }
                // Going back keeps what was entered; only the review has to be read again.
                draft.reviewed = None;
                draft.step = step;
                draft.furthest = draft.furthest.max(step);
                self.store.save_index(&self.index)?;
                Ok(vec![FactoryEvent::DraftChanged { step }])
            }
            C::SetDraftHome { home } => {
                let folder = clean(home.folder());
                if folder.is_empty() {
                    return refuse("the home folder is empty. Fix: pick the folder that will hold the Factory's files.");
                }
                let home = home.with_folder(folder.clone());
                // Read-only: signed out, an unknown repo, an archived or read-only one are said now.
                self.check_home_repo(&home)?;
                if self.draft_mut()?.linked() && folder != self.draft_mut()?.home_folder() {
                    return refuse("this Factory is linked to the home you chose first. Fix: discard the draft and start again to use another home.");
                }
                self.edit(|d| {
                    // Files drafted for another folder are not these.
                    if d.home_folder() != home.folder() {
                        d.setup = None;
                    }
                    d.home = Some(home);
                    Ok(())
                })
            }
            C::SetDraftFactory { name, description } => {
                if name.trim().is_empty() {
                    return refuse("the Factory's name is empty. Fix: name it after its scope of work, for example \"Issue tracker factory\".");
                }
                self.edit(|d| {
                    d.name = name.trim().to_string();
                    d.description = description.trim().to_string();
                    Ok(())
                })
            }
            C::SetDraftCodebases { codebases } => {
                let mut seen = std::collections::BTreeSet::new();
                let mut repos = std::collections::BTreeSet::new();
                let mut out = vec![];
                for c in codebases {
                    let (name, folder) = (c.name.trim().to_string(), clean(&c.folder));
                    if name.is_empty() || folder.is_empty() {
                        return refuse("a Codebase needs a name and a folder. Fix: fill both in or remove it.");
                    }
                    let repo = match c.repo.as_deref().map(str::trim).filter(|r| !r.is_empty()) {
                        None => None,
                        Some(r) => {
                            if !valid_repo(r) {
                                return refuse(format!("\"{r}\" is not a GitHub repo name like owner/name. Fix: choose the repo from the list, or leave the repo out for a plain folder."));
                            }
                            if !repos.insert(r.to_lowercase()) {
                                return refuse(format!("{r} is the repo of two Codebases. Fix: add each repo once."));
                            }
                            Some(r.to_string())
                        }
                    };
                    if !seen.insert(name.clone()) {
                        return refuse(format!("two Codebases are called \"{name}\". Fix: give each its own name."));
                    }
                    out.push(DraftCodebase { name, folder, repo, owns: c.owns.trim().to_string() });
                }
                if self.draft_mut()?.linked() {
                    if let Some(c) = out.iter().find(|c| self.ports.folders.is_git_repo(&c.folder).is_err()) {
                        return refuse(format!(
                            "{} is not a folder on this machine. Fix: find a copy of \"{}\" here, clone it, or pick its folder.",
                            c.folder, c.name
                        ));
                    }
                }
                self.edit(|d| {
                    // A draft read from other Codebases is not about these.
                    let same = |a: &[DraftCodebase], b: &[DraftCodebase]| a.len() == b.len() && a.iter().zip(b).all(|(x, y)| x.name == y.name && x.folder == y.folder);
                    if !same(&d.codebases, &out) {
                        d.setup = None;
                    }
                    d.codebases = out;
                    // Nobody chose a Source yet: the repos' issues when there are repos, else none.
                    if d.source.is_none() {
                        d.source = Some(if d.codebases.iter().any(|c| c.repo.is_some()) { SourceChoice::Github } else { SourceChoice::None });
                    }
                    let names: Vec<String> = d.codebases.iter().map(|c| c.name.clone()).collect();
                    d.github.codebase_repos.retain(|n, _| names.contains(n));
                    d.codebases_confirmed = true;
                    Ok(())
                })
            }
            C::ChooseDraftTemplate { template } => {
                template_of(&template)?;
                self.edit(|d| {
                    d.template = Some(template);
                    d.setup = None;
                    // A Template replaces the Blueprint of an imported Bundle.
                    d.bundle = None;
                    Ok(())
                })
            }
            C::DraftFactorySetup { words } => {
                let job = self.start_draft_setup(&words)?;
                let report = job.execute(&mut |_| {});
                self.finish_draft_setup(&job, report)
            }
            C::ChooseDraftSource { source } => {
                if matches!(source, SourceChoice::Dpaperwork { .. }) {
                    return refuse("dpaperwork is connected with its address and token. Fix: use Connect dpaperwork on the Source step.");
                }
                self.draft_token = None;
                self.edit(|d| {
                    d.source = Some(source);
                    Ok(())
                })
            }
            C::DraftOwns { names } => self.draft_owns(names),
            C::SetDraftGithubRepos { codebase_repos, issues_repo } => {
                let mut kept = std::collections::BTreeMap::new();
                for (name, repo) in codebase_repos {
                    if !self.draft_mut()?.codebases.iter().any(|c| c.name == name) {
                        return refuse(format!("there is no Codebase \"{name}\" in the draft. Fix: add it on the Factory step first."));
                    }
                    if !repo.trim().is_empty() {
                        kept.insert(name, crate::source::check_repo(&repo)?);
                    }
                }
                let issues_repo = issues_repo.filter(|r| !r.trim().is_empty()).map(|r| crate::source::check_repo(&r)).transpose()?;
                self.edit(|d| {
                    d.github = DraftGithub { codebase_repos: kept, issues_repo };
                    Ok(())
                })
            }
            C::ConnectDraftDpaperwork { address, token, project_id, project_name } => {
                self.draft_mut()?;
                let address = crate::check_address(&address)?;
                let token = crate::source::signed_in_token(self.ports.secrets.as_ref(), &address, &token.0)?;
                let account = self.ports.sources.account(&address, &token)?;
                if !account.projects.iter().any(|p| p.id == project_id) {
                    return refuse("that token cannot open this Project. Fix: pick one from the list.");
                }
                // The token waits in memory for Create; it is never saved with the draft.
                self.draft_token = Some(crate::Secret(token));
                self.edit(|d| {
                    d.source = Some(SourceChoice::Dpaperwork { address, project_id, project_name, more: vec![] });
                    Ok(())
                })
            }
            C::ReviewDraft => self.review(),
            C::CreateFactory => self.create(),
            _ => unreachable!("not a draft command"),
        }
    }

    /// The draft as a person reads it, or none when there is no draft.
    pub fn draft_view(&self) -> Result<Option<DraftView>, EngineError> {
        let Some(draft) = self.index.draft.clone() else { return Ok(None) };
        let mut problems = self.problems(&draft)?;
        problems.extend(self.setup_problems(&draft));
        let absent_folders = self.absent_folders(&draft);
        let (files, way, notes) = if (draft.blueprint_chosen() || draft.blueprint_in_home)
            && draft.has(DraftStep::Home)
            && !draft.codebases.is_empty()
            && draft.codebases.iter().all(|c| !c.folder.trim().is_empty())
        {
            let (mut files, notes) = self.planned_files(&draft)?;
            // After review, the file shows what it held then.
            if let Some(reviewed) = &draft.reviewed {
                for f in &mut files {
                    if let Some(r) = reviewed.iter().find(|r| r.folder == f.folder && r.path == f.path) {
                        f.before = r.before.clone();
                    }
                }
            }
            let (way, more) = self.way_of(&draft, &files);
            problems.extend(more);
            (files, Some(way), notes)
        } else {
            (vec![], None, vec![])
        };
        problems.dedup();
        let done = STEPS.iter().copied().filter(|s| draft.has(*s)).collect();
        let reviewed = draft.reviewed.is_some();
        let import = self.draft_import(&draft);
        let new_repo_name = draft.home.as_ref().filter(|h| matches!(h, DraftHome::NewRepo { .. })).map(|h| new_repo_slug(h, &draft.name)).filter(|n| !n.is_empty());
        let home_effect = match &draft.home {
            Some(DraftHome::NewRepo { private, .. }) => Some(format!(
                "Create makes the {} repo {} on your GitHub account and pushes the Factory's files to it as its first commit.",
                if *private { "private" } else { "public" },
                new_repo_name.as_deref().unwrap_or("named after the Factory")
            )),
            Some(DraftHome::ExistingRepo { repo, .. }) => Some(format!(
                "Create pushes a new branch of {repo} and opens a pull request with the Factory's files. Its default branch is never pushed. The Factory works from the local files until the pull request is merged."
            )),
            _ => None,
        };

        let setup = draft.setup.as_ref().map(|s| DraftSetupView {
            number: s.number,
            state: s.state,
            words: s.words.clone(),
            asked: s.asked.clone(),
            failure: s.failure.clone(),
            summary: s.summary.clone(),
            cost_usd: s.cost_usd,
        });
        Ok(Some(DraftView { draft, setup, done, files, way, notes, problems, reviewed, new_repo_name, home_effect, absent_folders, import }))
    }

    /// What stops a Factory being made from this draft.
    fn problems(&self, draft: &FactoryDraft) -> Result<Vec<String>, EngineError> {
        let mut out = vec![];
        if !draft.linked()
            && !draft.home_folder().is_empty()
            && self.ports.repo.exists(draft.home_folder(), factory_file::FACTORY_FILE)?
        {
            out.push(format!(
                "{} already holds a Factory ({}). Fix: choose another folder, so nothing of it is replaced.",
                draft.home_folder(),
                factory_file::FACTORY_FILE
            ));
        }
        if !draft.drafting_owns.is_empty() {
            out.push("The sentences on what each Codebase owns are still being drafted. Fix: wait for it to finish.".to_string());
        }
        match &draft.home {
            Some(DraftHome::ExistingRepo { repo, folder }) if self.ports.folders.is_git_repo(folder) != Ok(true) => {
                out.push(format!("{folder} is not a Git copy of {repo}. Fix: pick the folder where you cloned it, or clone it first."));
            }
            Some(DraftHome::NewRepo { folder, .. }) if self.ports.folders.is_git_repo(folder) == Ok(true) => {
                out.push(format!("{folder} is already a Git repo. Fix: pick an empty folder, or choose that repo as an existing home."));
            }
            _ => {}
        }
        match &draft.source {
            Some(SourceChoice::Github) if draft.github.repos(&draft.codebases).is_empty() => out.push(
                "GitHub issues have no repo to read. Fix: give a Codebase its repo, or name a repo that holds only issues, or choose another Source."
                    .to_string(),
            ),
            Some(SourceChoice::Dpaperwork { address, .. })
                if self.draft_token.is_none() && self.ports.secrets.get(&crate::source::token_name(address))?.is_none() =>
            {
                out.push("dpaperwork's token is not on this computer. Fix: connect dpaperwork again on the Source step; a token is never kept in a draft.".to_string())
            }
            _ => {}
        }
        if let Some(first) = self.absent_folders(draft).first() {
            out.push(format!("{first} is not a folder on this machine. Fix: find a copy of it here, clone it, or pick its folder."));
        }
        // An imported Blueprint is never laid over one that is there.
        if draft.bundle.is_some() && !draft.home_folder().is_empty() && self.ports.repo.exists(draft.home_folder(), factory_file::FACTORY_BLUEPRINT_FILE)? {
            out.push(format!(
                "{} already holds a Blueprint ({}). Fix: choose another folder, so nothing of it is replaced.",
                draft.home_folder(),
                factory_file::FACTORY_BLUEPRINT_FILE
            ));
        }
        if draft.codebases.len() >= 2 {
            for c in draft.codebases.iter().filter(|c| c.owns.trim().is_empty()) {
                out.push(format!(
                    "Codebase \"{}\" has no sentence on what it owns. Fix: say what it owns, so work goes to the right Codebase.",
                    c.name
                ));
            }
        }
        Ok(out)
    }

    /// Link: read the home's Factory file into the draft. A home with none says so.
    fn fill_from_home(&self, draft: &mut FactoryDraft, folder: &str) -> Result<(), EngineError> {
        if folder.is_empty() {
            return refuse("the folder to link is empty. Fix: pick the folder or repo checkout that holds the Factory.");
        }
        let Some(text) = self.ports.repo.read(folder, factory_file::FACTORY_FILE)? else {
            return refuse(format!(
                "{folder} has no Factory: there is no {} in it. Fix: pick the folder that holds a `.factory` folder, or make a new Factory from scratch.",
                factory_file::FACTORY_FILE
            ));
        };
        let file = factory_file::parse(&text).map_err(EngineError::Invalid)?;
        draft.home = Some(DraftHome::Local { folder: folder.to_string() });
        draft.name = file.name.clone();
        draft.description = file.description.clone();
        draft.codebases = file.codebases.iter().map(|c| DraftCodebase { name: c.name.clone(), folder: c.folder.clone(), repo: c.repo.clone(), owns: c.owns.clone() }).collect();
        draft.github.issues_repo = file.issues_repo.clone();
        draft.source = Some(file.source.clone().unwrap_or(SourceChoice::None));
        draft.blueprint_in_home = self.ports.repo.exists(folder, factory_file::FACTORY_BLUEPRINT_FILE)?;
        // The folders are the ones on the machine that made the file; each needs one here.
        draft.codebases_confirmed = false;
        Ok(())
    }

    /// One folder: it is the home and the only Codebase, the Factory is named after it, work
    /// goes through the Software Template, and work comes from the folder's GitHub repo when it
    /// has one and the person is signed in. Each answer waits in its own step to be read or changed.
    fn fill_from_folder(&self, draft: &mut FactoryDraft, folder: &str) -> Result<(), EngineError> {
        if folder.is_empty() {
            return refuse("no folder was chosen. Fix: choose the folder the Factory builds in.");
        }
        if self.ports.repo.exists(folder, factory_file::FACTORY_FILE)? {
            draft.start = DraftStart::Link { folder: folder.to_string() };
            return self.fill_from_home(draft, folder);
        }
        // Refuses, in words, a folder that is not there.
        let git = self.ports.folders.is_git_repo(folder)?;
        let leaf = folder.rsplit('/').find(|p| !p.is_empty()).unwrap_or(folder).to_string();
        let signed_in = self.engine.github_auth_status().via != crate::auth::AuthVia::SignedOut;
        // Unreadable is the same as none: a worktree's `.git` is a file, with no config under it.
        let repo = (git && signed_in)
            .then(|| self.ports.repo.read(folder, ".git/config").ok().flatten())
            .flatten()
            .and_then(|config| github_origin(&config));
        draft.home = Some(DraftHome::Local { folder: folder.to_string() });
        draft.name = format!("{leaf} factory");
        draft.source = Some(if repo.is_some() { SourceChoice::Github } else { SourceChoice::None });
        draft.codebases = vec![DraftCodebase { name: leaf, folder: folder.to_string(), repo, owns: String::new() }];
        // A Blueprint the folder already has is the person's: used, not replaced.
        draft.blueprint_in_home = self.ports.repo.exists(folder, factory_file::FACTORY_BLUEPRINT_FILE)?;
        if !draft.blueprint_in_home {
            draft.template = Some("software".into());
        }
        Ok(())
    }

    /// A linked home's Codebase folders that are not on this machine.
    fn absent_folders(&self, draft: &FactoryDraft) -> Vec<String> {
        if !draft.linked() {
            return vec![];
        }
        draft.codebases.iter().filter(|c| self.ports.folders.is_git_repo(&c.folder).is_err()).map(|c| c.folder.clone()).collect()
    }

    /// The files Create would write, and what the board noted while drafting them. Files that
    /// already hold exactly this are left out, as are a Codebase file and skills that exist.
    fn planned_files(&self, draft: &FactoryDraft) -> Result<(Vec<DraftFile>, Vec<String>), EngineError> {
        // A Template, a Bundle or a linked home's own Blueprint: only the words (drafted files) need none.
        let material = if draft.setup.is_some() || (draft.blueprint_in_home && draft.template.is_none() && draft.bundle.is_none()) {
            None
        } else {
            Some(self.material(draft)?)
        };
        let home = draft.home_folder().to_string();
        let mut files = vec![];
        let mut notes = vec![];
        let put = |folder: &str, path: String, text: String, files: &mut Vec<DraftFile>| -> Result<(), EngineError> {
            let before = self.ports.repo.read(folder, &path)?;
            if before.as_deref().is_some_and(|b| b.trim_end() == text.trim_end()) {
                return Ok(());
            }
            files.push(DraftFile { folder: folder.to_string(), path, text, before });
            Ok(())
        };
        let file = FactoryFile {
            name: draft.name.clone(),
            description: draft.description.clone(),
            default_blueprint: None,
            review_children: false,
            codebases: draft
                .codebases
                .iter()
                .map(|c| FactoryCodebase {
                    name: c.name.clone(),
                    folder: c.folder.clone(),
                    repo: draft.github.codebase_repos.get(&c.name).cloned().or_else(|| c.repo.clone()).or_else(|| Self::bundle_repo(draft, &c.name)),
                    owns: c.owns.clone(),
                })
                .collect(),
            issues_repo: draft.github.issues_repo.clone(),
            source: draft.source.clone(),
            orchestrator: None,
        };
        let text = factory_file::render(&file).map_err(EngineError::Invalid)?;
        // A linked home's own files are left as they are, whatever they hold.
        let keep = |path: &str| -> Result<bool, EngineError> { Ok(draft.linked() && self.ports.repo.exists(&home, path)?) };
        if !keep(factory_file::FACTORY_FILE)? {
            put(&home, factory_file::FACTORY_FILE.into(), text, &mut files)?;
        }
        if let Some(setup) = &draft.setup {
            self.words_files(draft, setup, &mut |folder, path, text| put(folder, path, text, &mut files))?;
            return Ok((files, notes));
        }
        if let Some(material) = &material {
            if !keep(factory_file::FACTORY_BLUEPRINT_FILE)? {
                put(&home, factory_file::FACTORY_BLUEPRINT_FILE.into(), material.blueprint.clone(), &mut files)?;
            }
        }
        if let Some((blueprint, text)) = material.as_ref().and_then(|m| m.instructions.as_ref()) {
            // Instructions that are there are the person's: kept, and the Bundle's left out.
            let path = super::bundle::instructions_path(blueprint);
            if self.ports.repo.exists(&home, &path)? {
                notes.push(format!("{path} is already there, so the Bundle's instructions for {blueprint} are not written. Yours are kept."));
            } else {
                put(&home, path, text.clone(), &mut files)?;
            }
        }
        for c in &draft.codebases {
            // A Codebase file that exists is the person's: it is left as it is.
            if config::find(self.ports.repo.as_ref(), &c.folder)?.is_none() {
                let text = if self.ports.folders.is_git_repo(&c.folder).unwrap_or(false) {
                    let drafted = connect::draft(self.ports.repo.as_ref(), &c.folder, &self.engine.main_branch(&c.folder))?;
                    notes.extend(drafted.notes.into_iter().map(|n| format!("{}: {n}", c.name)));
                    drafted.text
                } else {
                    "[repo]\nbase_branch = \"main\"\n".to_string()
                };
                put(&c.folder, config::CONFIG_FILE.into(), text, &mut files)?;
            }
            for (skill, skill_files) in material.iter().flat_map(|m| &m.skills) {
                let dir = format!("{}/{skill}", skills::SKILLS_DIR);
                if self.ports.repo.exists(&c.folder, &dir)? {
                    if draft.bundle.is_some() {
                        notes.push(format!("{}: the skill \"{skill}\" is already there, so the Bundle's is not written. Yours is kept.", c.name));
                    }
                    continue;
                }
                for (name, text) in skill_files {
                    put(&c.folder, format!("{dir}/{name}"), text.clone(), &mut files)?;
                }
            }
        }
        Ok((files, notes))
    }

    /// How the Factory would work, read from the drafted files; every command shown unapproved,
    /// because what a Factory already approved is not what this one will.
    fn way_of(&self, draft: &FactoryDraft, files: &[DraftFile]) -> (WayOfWorking, Vec<String>) {
        let first = draft.codebases.first().map(|c| c.folder.clone()).unwrap_or_default();
        let mut view = SetupFiles::new();
        for f in files {
            let path = match f.path.as_str() {
                factory_file::FACTORY_BLUEPRINT_FILE => blueprint::BLUEPRINT_FILE.to_string(),
                factory_file::FACTORY_FILE => continue,
                p => match p.strip_prefix(&format!("{}/", factory_file::FACTORY_INSTRUCTIONS_DIR)) {
                    Some(rest) => format!("{}/{rest}", crate::orchestrator::instructions::INSTRUCTIONS_DIR),
                    None => p.to_string(),
                },
            };
            if f.folder == first || f.folder == draft.home_folder() {
                view.insert(path, f.text.clone());
            }
        }
        // A Blueprints file already in the home is not written, but its commands are still read.
        if !view.contains_key(blueprint::BLUEPRINT_FILE) {
            if let Ok(Some(text)) = self.ports.repo.read(draft.home_folder(), factory_file::FACTORY_BLUEPRINT_FILE) {
                view.insert(blueprint::BLUEPRINT_FILE.to_string(), text);
            }
        }
        let (mut way, problems) = self.engine.way_of_files(&first, &view);
        for c in way.commands.iter_mut().flat_map(|p| &mut p.commands) {
            c.approved = false;
        }
        (way, problems)
    }

    fn review(&mut self) -> Result<Vec<FactoryEvent>, EngineError> {
        let view = self.draft_view()?.ok_or_else(|| EngineError::Invalid("there is no new Factory being made. Fix: start one first.".into()))?;
        let draft = &view.draft;
        if let Some(missing) = STEPS.iter().take_while(|s| **s < DraftStep::Review).find(|s| !draft.has(**s)) {
            return refuse(format!("{} is not done yet. Fix: finish it before the review.", label(*missing)));
        }
        if !view.problems.is_empty() {
            return refuse(format!("the Factory cannot be made as it is:\n{}", view.problems.join("\n")));
        }
        self.home_repo_now(&view.draft)?;
        let draft = self.draft_mut()?;
        draft.reviewed = Some(view.files);
        draft.step = DraftStep::Review;
        draft.furthest = DraftStep::Review;
        self.store.save_index(&self.index)?;
        Ok(vec![FactoryEvent::DraftChanged { step: DraftStep::Review }])
    }

    fn create(&mut self) -> Result<Vec<FactoryEvent>, EngineError> {
        let nothing = |why: &str| -> Result<Vec<FactoryEvent>, EngineError> { refuse(format!("{why} Nothing was written.")) };
        let Some(draft) = self.index.draft.clone() else {
            return nothing("there is no new Factory being made. Fix: start one first.");
        };
        let Some(reviewed) = draft.reviewed.clone() else {
            return nothing("the files have not been read in review since the last change. Fix: review them, then create.");
        };
        let problems = self.problems(&draft)?;
        if !problems.is_empty() {
            return nothing(&format!("the Factory cannot be made as it is:\n{}\nFix: change the draft and review it again.", problems.join("\n")));
        }
        for f in &reviewed {
            if self.ports.repo.read(&f.folder, &f.path)? != f.before {
                return nothing(&format!("{} changed on disk since you reviewed it. Fix: go back to the review and read it again.", f.path));
            }
        }
        let (now, _) = self.planned_files(&draft)?;
        if now != reviewed {
            return nothing("the files to write are not the ones you reviewed: something in a folder changed. Fix: go back to the review and read them again.");
        }

        // The dpaperwork token is found before anything is made or written: the one typed into
        // the draft, else the one already in the keychain for that address.
        let tasks_token = match &draft.source {
            Some(SourceChoice::Dpaperwork { address, .. }) => match self.draft_token.clone() {
                Some(t) => Some(t),
                None => match self.ports.secrets.get(&crate::source::token_name(address))? {
                    Some(t) => Some(crate::Secret(t)),
                    None => return nothing("dpaperwork's token is not on this computer. Fix: connect dpaperwork again on the Source step."),
                },
            },
            _ => None,
        };

        // A new repo is made first: if GitHub refuses (the name, the sign-in), nothing is written.
        let home_repo = match self.home_repo_now(&draft) {
            Ok(r) => r,
            Err(e) => return nothing(&e.to_string()),
        };
        let made = match &draft.home {
            Some(home @ DraftHome::NewRepo { private, .. }) => {
                let name = new_repo_slug(home, &draft.name);
                match self.ports.github.create_repo(&name, *private) {
                    Ok(r) => Some(r),
                    Err(e) => return nothing(&format!("GitHub did not make the repo {name}: {e}. Fix: try again, or keep the files on this machine.")),
                }
            }
            _ => None,
        };

        // The Factory file goes last: until it is there, the home is not a Factory.
        let (last, first): (Vec<_>, Vec<_>) = reviewed.iter().partition(|f| f.path == factory_file::FACTORY_FILE);
        for f in first.into_iter().chain(last) {
            if let Err(e) = self.ports.repo.write(&f.folder, &f.path, &f.text) {
                let made_note = made.as_ref().map(|r| format!(" The new GitHub repo {} was made and is empty.", r.full_name)).unwrap_or_default();
                return refuse(format!(
                    "writing {} in {} failed: {e}. Some files may already be written there, and no Factory was made.{made_note} Fix: check the folder, then review and create again.",
                    f.path, f.folder
                ));
            }
        }

        let id = self.next_id();
        let home = draft.home_folder().to_string();
        let first_codebase = draft.codebases[0].folder.clone();
        let ports = self.ports_of(&id);
        let setup = || -> Result<Engine, EngineError> {
        let mut engine = Engine::new(ports)?;
        engine.set_factory_home(Some(home.clone()));
        engine.dispatch(Command::ConnectFolder { folder: first_codebase.clone() })?;
        match draft.source.clone() {
            Some(SourceChoice::Dpaperwork { address, project_id, project_name, more }) => {
                // Connecting stores the token in the keychain: the one place a draft's secret goes.
                let token = tasks_token.clone().expect("found before anything was written");
                engine.dispatch(Command::ConnectTasks { address, token, project_id, project_name, more })?;
            }
            Some(source) => {
                let github = source == SourceChoice::Github;
                engine.dispatch(Command::SetSource { source })?;
                let repos = draft.github.repos(&draft.codebases);
                if github && !repos.is_empty() {
                    engine.dispatch(Command::SetIssueRepos { repos })?;
                }
            }
            None => {}
        }
        // Creating approves the commands that were shown in review, as accepting a Setup does.
        for p in engine.command_approvals(&first_codebase) {
            let commands = p.commands.iter().map(|c| c.command.clone()).collect();
            engine.dispatch(Command::ApproveCommands { repo: first_codebase.clone(), blueprint: p.blueprint, phase: p.phase, commands })?;
        }
        Ok(engine)
        };
        let engine = match setup() {
            Ok(e) => e,
            Err(e) => {
                let made_note = made.as_ref().map(|r| format!(" The new GitHub repo {} was made and is empty.", r.full_name)).unwrap_or_default();
                return refuse(format!("the files are written in {home}, but the Factory could not be opened: {e}.{made_note} Fix: create again; the files are read as they are."));
            }
        };

        let codebases = draft
            .codebases
            .iter()
            .map(|c| Codebase {
                name: c.name.clone(),
                folder: c.folder.clone(),
                git: self.ports.folders.is_git_repo(&c.folder).unwrap_or(false),
                owns: c.owns.clone(),
            })
            .collect();
        // The empty Factory that stood in for a first visit is replaced, not left beside it.
        let open = self.index.open.clone();
        if self.index.factories.iter().any(|f| f.id == open && f.codebases.is_empty() && f.home.is_none()) && self.engine.state().cards.is_empty() {
            self.index.factories.retain(|f| f.id != open);
        }
        self.index.factories.push(FactorySummary { id: id.clone(), name: draft.name.clone(), description: draft.description.clone(), codebases, home: Some(home.clone()), home_repo: None });
        self.index.open = id.clone();
        self.index.draft = None;
        self.draft_token = None;
        self.engine = engine;
        self.store.save_index(&self.index)?;
        let mut events = vec![FactoryEvent::FactoryCreated { id: id.clone() }];

        // Publishing comes last and never undoes the Factory: it works from the local files.
        let paths: Vec<String> = reviewed.iter().filter(|f| f.folder == home).map(|f| f.path.clone()).collect();
        let published = match (&draft.home, made, home_repo) {
            (Some(DraftHome::NewRepo { .. }), Some(repo), _) => self
                .ports
                .github
                .publish_first_commit(&repo.full_name, &home, &paths, &format!("Add the {} Factory", draft.name))
                .map(|_| (repo.full_name, None)),
            (Some(DraftHome::ExistingRepo { repo, .. }), _, Some(summary)) => {
                let spec = PrSpec {
                    title: format!("Add the {} Factory", draft.name),
                    body: format!(
                        "{}\n\nThe Factory's files, opened by the Factory board. It runs from the local files until this is merged.",
                        if draft.description.is_empty() { draft.name.as_str() } else { draft.description.as_str() }
                    ),
                    head: format!("factory/{}", Some(repo_slug(&draft.name)).filter(|s| !s.is_empty()).unwrap_or_else(|| "new".into())),
                    base: summary.default_branch,
                    attachments: vec![],
                };
                self.ports.github.open_files_pull_request(repo, &home, &paths, &spec).map(|o| (repo.clone(), Some(o.url)))
            }
            _ => return Ok(events),
        };
        let repo_name = match &draft.home {
            Some(DraftHome::ExistingRepo { repo, .. }) => repo.clone(),
            Some(home) => format!("{}/{}", self.engine.github_auth_status().login.unwrap_or_default(), new_repo_slug(home, &draft.name)),
            None => String::new(),
        };
        let (event, record) = match published {
            Ok((repo, pull_request)) => (
                FactoryEvent::HomePublished { repo: repo.clone(), pull_request: pull_request.clone() },
                HomeRepo { repo, pull_request, problem: None },
            ),
            Err(e) => {
                let reason = format!("{e}. The Factory works from the files in {home}. Fix: check your GitHub sign-in, then publish them yourself.");
                (FactoryEvent::HomePublishFailed { reason: reason.clone() }, HomeRepo { repo: repo_name, pull_request: None, problem: Some(reason) })
            }
        };
        self.summary_mut(&id).home_repo = Some(record);
        self.store.save_index(&self.index)?;
        events.push(event);
        Ok(events)
    }

    /// A GitHub home must be usable as chosen. Read-only; makes nothing.
    fn check_home_repo(&self, home: &DraftHome) -> Result<(), EngineError> {
        match home {
            DraftHome::Local { .. } => Ok(()),
            DraftHome::ExistingRepo { repo, .. } => self.usable_repo(repo).map(|_| ()),
            DraftHome::NewRepo { .. } => {
                // The name typed is checked now, not at the end. With none, the Factory's name is used and checked at review.
                let name = new_repo_slug(home, "");
                if name.is_empty() {
                    self.ports.github.list_repos(None).map(|_| ())
                } else {
                    self.repo_name_free(&name)
                }
            }
        }
    }

    fn usable_repo(&self, repo: &str) -> Result<RepoSummary, EngineError> {
        let choices = self.home_repo_choices(None)?;
        let Some(choice) = choices.into_iter().find(|c| c.repo.full_name.eq_ignore_ascii_case(repo)) else {
            return refuse(format!("{repo} is not one of your repos on GitHub. Fix: pick one from the list, or sign in as the account that has it."));
        };
        match choice.reason {
            Some(reason) => refuse(format!("{repo} cannot be the Factory's home. {reason} Fix: choose another repo, or keep the files on this machine.")),
            None => Ok(choice.repo),
        }
    }

    /// The GitHub home as it stands now: an existing repo still usable (returned, for its default
    /// branch), a new repo's name still free. Read-only.
    fn home_repo_now(&self, draft: &FactoryDraft) -> Result<Option<RepoSummary>, EngineError> {
        match &draft.home {
            Some(DraftHome::ExistingRepo { repo, .. }) => self.usable_repo(repo).map(Some),
            Some(home @ DraftHome::NewRepo { .. }) => {
                let name = new_repo_slug(home, &draft.name);
                if name.is_empty() {
                    return refuse("the new repo has no name yet. Fix: give the repo a name, or name the Factory first.");
                }
                self.repo_name_free(&name)?;
                Ok(None)
            }
            _ => Ok(None),
        }
    }

    /// Read-only: refuses when the account already has a repo of this name.
    fn repo_name_free(&self, name: &str) -> Result<(), EngineError> {
        let repos = self.ports.github.list_repos(None)?;
        let login = self.engine.github_auth_status().login.unwrap_or_default();
        if repos.iter().any(|r| r.full_name.eq_ignore_ascii_case(&format!("{login}/{name}"))) {
            return refuse(format!("a repo called {name} already exists on your account. Fix: choose another name, or choose that repo as an existing home."));
        }
        Ok(())
    }

    fn next_id(&self) -> String {
        let n = self.index.factories.iter().filter_map(|f| f.id.strip_prefix("factory-")?.parse::<u32>().ok()).max().unwrap_or(0);
        format!("factory-{}", n + 1)
    }
}

fn label(step: DraftStep) -> &'static str {
    match step {
        DraftStep::Start => "Start",
        DraftStep::Home => "Home",
        DraftStep::Factory => "The Factory's name and Codebases",
        DraftStep::Blueprint => "The Blueprint",
        DraftStep::Source => "The Source",
        DraftStep::Review => "The review",
    }
}
