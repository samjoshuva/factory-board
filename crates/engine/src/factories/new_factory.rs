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

use super::{Codebase, Factories, FactoryEvent, FactorySummary};
use crate::factory_file::{self, FactoryCodebase, FactoryFile};
use crate::setup::{SetupDraft, SetupFiles, SetupState, WayOfWorking};
use crate::{config, connect, skills, workflow, Command, Engine, EngineError, SourceChoice};

/// How a draft was started. Linking a home that holds a Factory and importing a Bundle come later.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum DraftStart {
    Scratch,
}

/// Where the Factory's own files live. A repo, existing or new, comes later.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum DraftHome {
    /// A folder on this machine.
    Local { folder: String },
}

impl DraftHome {
    fn folder(&self) -> &str {
        match self {
            DraftHome::Local { folder } => folder,
        }
    }
}

/// The steps of the flow, in order. The rail shows them.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DraftStep {
    Start,
    Home,
    Factory,
    Workflow,
    Source,
    Review,
}

const STEPS: [DraftStep; 6] = [DraftStep::Start, DraftStep::Home, DraftStep::Factory, DraftStep::Workflow, DraftStep::Source, DraftStep::Review];

/// One Codebase as typed into the draft.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DraftCodebase {
    pub name: String,
    pub folder: String,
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
    pub home: Option<DraftHome>,
    pub name: String,
    pub description: String,
    pub codebases: Vec<DraftCodebase>,
    pub template: Option<String>,
    /// The Workflow said in words instead of taken from a Template: the drafting agent's files
    /// for the whole Factory, kept in the paths a Setup uses. Set or `template`, never both.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub setup: Option<SetupDraft>,
    pub source: Option<SourceChoice>,
    /// The files as they were read in review, with what each held on disk then. Any change to
    /// the draft clears it.
    #[serde(default)]
    pub reviewed: Option<Vec<DraftFile>>,
}

/// The words-and-agent draft of the Workflow, as a person reads it; the files themselves are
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
    /// The Workflow said in words, when it was.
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
}

fn refuse<T>(text: impl Into<String>) -> Result<T, EngineError> {
    Err(EngineError::Invalid(text.into()))
}

impl FactoryDraft {
    fn changed(&mut self) {
        self.reviewed = None;
        if self.step == DraftStep::Review {
            self.step = DraftStep::Source;
        }
    }

    fn has(&self, step: DraftStep) -> bool {
        match step {
            DraftStep::Start => true,
            DraftStep::Home => self.home.as_ref().is_some_and(|h| !h.folder().trim().is_empty()),
            DraftStep::Factory => !self.name.trim().is_empty() && !self.codebases.is_empty(),
            DraftStep::Workflow => self.workflow_chosen(),
            DraftStep::Source => self.source.is_some(),
            DraftStep::Review => self.reviewed.is_some(),
        }
    }

    /// A Template is chosen, or the words have drafted files (an earlier draft stands after a failed one).
    pub(super) fn workflow_chosen(&self) -> bool {
        self.template.is_some() || self.setup.as_ref().is_some_and(|s| s.state != SetupState::Drafting && !s.files.is_empty())
    }

    pub(super) fn home_folder(&self) -> &str {
        self.home.as_ref().map(|h| h.folder()).unwrap_or_default()
    }
}

fn template_of(id: &str) -> Result<&'static crate::templates::Template, EngineError> {
    crate::templates::ALL
        .iter()
        .find(|t| t.id == id)
        .ok_or_else(|| EngineError::Invalid(format!("there is no template \"{id}\". Fix: pick one from the list.")))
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
                self.index.draft = Some(FactoryDraft {
                    start,
                    step: DraftStep::Home,
                    home: None,
                    name: String::new(),
                    description: String::new(),
                    codebases: vec![],
                    template: None,
                    setup: None,
                    source: None,
                    reviewed: None,
                });
                self.store.save_index(&self.index)?;
                Ok(vec![FactoryEvent::DraftChanged { step: DraftStep::Home }])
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
                self.store.save_index(&self.index)?;
                Ok(vec![FactoryEvent::DraftChanged { step }])
            }
            C::SetDraftHome { home } => {
                let folder = clean(home.folder());
                if folder.is_empty() {
                    return refuse("the home folder is empty. Fix: pick the folder that will hold the Factory's files.");
                }
                self.edit(|d| {
                    // Files drafted for another folder are not these.
                    if d.home_folder() != folder {
                        d.setup = None;
                    }
                    d.home = Some(DraftHome::Local { folder });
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
                let mut out = vec![];
                for c in codebases {
                    let (name, folder) = (c.name.trim().to_string(), clean(&c.folder));
                    if name.is_empty() || folder.is_empty() {
                        return refuse("a Codebase needs a name and a folder. Fix: fill both in or remove it.");
                    }
                    if !seen.insert(name.clone()) {
                        return refuse(format!("two Codebases are called \"{name}\". Fix: give each its own name."));
                    }
                    out.push(DraftCodebase { name, folder, owns: c.owns.trim().to_string() });
                }
                self.edit(|d| {
                    // A draft read from other Codebases is not about these.
                    let same = |a: &[DraftCodebase], b: &[DraftCodebase]| a.len() == b.len() && a.iter().zip(b).all(|(x, y)| x.name == y.name && x.folder == y.folder);
                    if !same(&d.codebases, &out) {
                        d.setup = None;
                    }
                    d.codebases = out;
                    Ok(())
                })
            }
            C::ChooseDraftTemplate { template } => {
                template_of(&template)?;
                self.edit(|d| {
                    d.template = Some(template);
                    d.setup = None;
                    Ok(())
                })
            }
            C::DraftFactorySetup { words } => {
                let job = self.start_draft_setup(&words)?;
                let report = job.execute(&mut |_| {});
                self.finish_draft_setup(&job, report)
            }
            C::ChooseDraftSource { source } => {
                if source != SourceChoice::None {
                    return refuse("only \"no Source\" can be chosen while a Factory is made. Fix: choose none; add a Source in Settings once the Factory exists.");
                }
                self.edit(|d| {
                    d.source = Some(source);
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
        let (files, way, notes) = if draft.workflow_chosen() && draft.has(DraftStep::Home) && !draft.codebases.is_empty() {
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
        let setup = draft.setup.as_ref().map(|s| DraftSetupView {
            number: s.number,
            state: s.state,
            words: s.words.clone(),
            asked: s.asked.clone(),
            failure: s.failure.clone(),
            summary: s.summary.clone(),
            cost_usd: s.cost_usd,
        });
        Ok(Some(DraftView { draft, setup, done, files, way, notes, problems, reviewed }))
    }

    /// What stops a Factory being made from this draft.
    fn problems(&self, draft: &FactoryDraft) -> Result<Vec<String>, EngineError> {
        let mut out = vec![];
        if !draft.home_folder().is_empty()
            && self.ports.repo.exists(draft.home_folder(), factory_file::FACTORY_FILE)?
        {
            out.push(format!(
                "{} already holds a Factory ({}). Fix: choose another folder, so nothing of it is replaced.",
                draft.home_folder(),
                factory_file::FACTORY_FILE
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

    /// The files Create would write, and what the board noted while drafting them. Files that
    /// already hold exactly this are left out, as are a Codebase file and skills that exist.
    fn planned_files(&self, draft: &FactoryDraft) -> Result<(Vec<DraftFile>, Vec<String>), EngineError> {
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
            default_workflow: None,
            codebases: draft
                .codebases
                .iter()
                .map(|c| FactoryCodebase { name: c.name.clone(), folder: c.folder.clone(), repo: None, owns: c.owns.clone() })
                .collect(),
            source: draft.source.clone(),
            orchestrator: None,
        };
        let text = factory_file::render(&file).map_err(EngineError::Invalid)?;
        put(&home, factory_file::FACTORY_FILE.into(), text, &mut files)?;
        if let Some(setup) = &draft.setup {
            self.words_files(draft, setup, &mut |folder, path, text| put(folder, path, text, &mut files))?;
            return Ok((files, notes));
        }
        let template = template_of(draft.template.as_deref().unwrap_or_default())?;
        put(&home, factory_file::FACTORY_WORKFLOW_FILE.into(), template.text.to_string(), &mut files)?;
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
            for skill in template.skills {
                let dir = format!("{}/{}", skills::SKILLS_DIR, skill.name);
                if self.ports.repo.exists(&c.folder, &dir)? {
                    continue;
                }
                for (name, text) in skill.files {
                    put(&c.folder, format!("{dir}/{name}"), text.to_string(), &mut files)?;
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
                factory_file::FACTORY_WORKFLOW_FILE => workflow::WORKFLOW_FILE.to_string(),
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
        let draft = self.draft_mut()?;
        draft.reviewed = Some(view.files);
        draft.step = DraftStep::Review;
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

        // The Factory file goes last: until it is there, the home is not a Factory.
        let (last, first): (Vec<_>, Vec<_>) = reviewed.iter().partition(|f| f.path == factory_file::FACTORY_FILE);
        for f in first.into_iter().chain(last) {
            self.ports.repo.write(&f.folder, &f.path, &f.text)?;
        }

        let id = self.next_id();
        let home = draft.home_folder().to_string();
        let first_codebase = draft.codebases[0].folder.clone();
        let mut engine = Engine::new(self.ports_for(&id))?;
        engine.set_factory_home(Some(home.clone()));
        engine.dispatch(Command::ConnectFolder { folder: first_codebase.clone() })?;
        if let Some(source) = draft.source.clone() {
            engine.dispatch(Command::SetSource { source })?;
        }
        // Creating approves the commands that were shown in review, as accepting a Setup does.
        for p in engine.command_approvals(&first_codebase) {
            let commands = p.commands.iter().map(|c| c.command.clone()).collect();
            engine.dispatch(Command::ApproveCommands { repo: first_codebase.clone(), workflow: p.workflow, phase: p.phase, commands })?;
        }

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
        self.index.factories.push(FactorySummary { id: id.clone(), name: draft.name.clone(), description: draft.description.clone(), codebases, home: Some(home) });
        self.index.open = id.clone();
        self.index.draft = None;
        self.engine = engine;
        self.store.save_index(&self.index)?;
        Ok(vec![FactoryEvent::FactoryCreated { id }])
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
        DraftStep::Workflow => "The Workflow",
        DraftStep::Source => "The Source",
        DraftStep::Review => "The review",
    }
}
