//! Bundles that carry a whole Factory, in the new-factory flow (`docs/adr/0016`).
//!
//! - Start can import one: its name, description, Codebases (with what each owns) and Source
//!   fill the draft, and its Blueprint, skills and instructions are what Create writes.
//! - [`Factories::preview_bundle`] reads a Bundle and shows every phase, command, skill and
//!   instruction before anything is added. It writes nothing, like every draft command.
//! - A skill or instruction already in a Codebase or the home is never replaced: it is kept and
//!   the Bundle's is left out, with a note saying so.
//! - [`Factories::export_factory`] writes the open Factory as one Bundle file that imports back.
//! - A Bundle without a Factory section still imports, as a Blueprint.

use serde::Serialize;

use super::new_factory::{DraftCodebase, FactoryDraft};
use super::Factories;
use crate::factory_file::{self, FACTORY_FILE};
use crate::blueprint_bundle::{self as bundle, BundleCodebase, BundleFactory};
use crate::{EngineError, BlueprintImportPreview};

/// A Bundle as a person reads it before it is added.
#[derive(Debug, Clone, Default, PartialEq, Serialize)]
pub struct BundleImportView {
    /// The Factory it carries; none for a Bundle of a Blueprint only.
    pub factory: Option<BundleFactory>,
    /// Every phase, command, skill and instruction in it, in full.
    pub blueprint: BlueprintImportPreview,
}

/// What Create writes for the Blueprint step, from a Template or from a Bundle.
pub(super) struct Material {
    pub blueprint: String,
    /// Each skill: its name and its files by path in the skill's folder, `SKILL.md` first.
    pub skills: Vec<(String, Vec<(String, String)>)>,
    /// The Blueprint's name and the instructions text.
    pub instructions: Option<(String, String)>,
}

impl FactoryDraft {
    pub(super) fn bundle_factory(&self) -> Option<BundleFactory> {
        let parsed = bundle::parse(self.bundle.as_deref()?).ok()?;
        bundle::parse_factory(&parsed.factory?).ok()
    }
}

impl Factories {
    /// Read a Bundle and say what adding it would do. Nothing is written. Folders do not exist
    /// yet, so nothing is reported as already there.
    pub fn preview_bundle(&self, text: &str) -> BundleImportView {
        self.bundle_view(text, &[], "")
    }

    fn bundle_view(&self, text: &str, codebases: &[String], home: &str) -> BundleImportView {
        let mut blueprint = self.engine.preview_blueprint_import(codebases.first().map(String::as_str).unwrap_or_default(), text);
        // The Blueprint is going to a new Factory: names and labels of the open one do not clash.
        blueprint.name_taken = false;
        blueprint.label_conflicts.clear();
        let parsed = bundle::parse(text).ok();
        let factory = parsed.as_ref().and_then(|b| b.factory.as_deref()).and_then(|f| bundle::parse_factory(f).ok());
        if let Some(parsed) = &parsed {
            for (skill, theirs) in blueprint.skills.iter_mut().zip(parsed.skills.values()) {
                let dir = format!("{}/{}", crate::skills::SKILLS_DIR, skill.name);
                let (mut here, mut same) = (false, true);
                for c in codebases {
                    if !self.ports.repo.exists(c, &dir).unwrap_or(false) {
                        same = false;
                        continue;
                    }
                    here = true;
                    let is = |path: String, want: &str| self.ports.repo.read(c, &path).ok().flatten().is_some_and(|h| h.trim_end() == want.trim_end());
                    same &= is(format!("{dir}/SKILL.md"), theirs.skill_md.as_deref().unwrap_or(""))
                        && theirs.files.iter().all(|(f, body)| is(format!("{dir}/{f}"), body));
                }
                skill.same = here && same;
                skill.taken = here && !same;
            }
            if let (Some(i), Some(name)) = (blueprint.instructions.as_mut(), blueprint.blueprint.as_deref()) {
                let held = if home.is_empty() { None } else { self.ports.repo.read(home, &instructions_path(name)).ok().flatten() };
                i.same = held.as_deref().is_some_and(|h| h.trim_end() == i.content.trim_end());
                i.taken = held.is_some() && !i.same;
            }
        }
        BundleImportView { factory, blueprint }
    }

    /// The imported Bundle of a draft, read against the draft's own folders.
    pub(super) fn draft_import(&self, draft: &FactoryDraft) -> Option<BundleImportView> {
        let text = draft.bundle.as_deref()?;
        let folders: Vec<String> = draft.codebases.iter().map(|c| c.folder.clone()).filter(|f| !f.is_empty()).collect();
        Some(self.bundle_view(text, &folders, draft.home.as_ref().map(|h| h.folder_str()).unwrap_or_default()))
    }

    /// Fill a draft from a Bundle. Refused, with nothing started, when the Bundle cannot be added.
    pub(super) fn fill_from_bundle(&self, draft: &mut FactoryDraft, text: &str) -> Result<(), EngineError> {
        let view = self.bundle_view(text, &[], "");
        if !view.blueprint.problems.is_empty() {
            return Err(EngineError::Invalid(format!("the Bundle cannot be added:\n{}", view.blueprint.problems.join("\n"))));
        }
        if let Some(f) = view.factory {
            draft.name = f.name.trim().to_string();
            draft.description = f.description.trim().to_string();
            // Folders are this machine's: the person picks one for each.
            draft.codebases = f
                .codebases
                .iter()
                .map(|c| DraftCodebase { name: c.name.trim().to_string(), folder: String::new(), repo: None, owns: c.owns.trim().to_string() })
                .collect();
            draft.source = f.source;
        }
        draft.bundle = Some(text.to_string());
        Ok(())
    }

    /// What Create writes for the Blueprint step.
    pub(super) fn material(&self, draft: &FactoryDraft) -> Result<Material, EngineError> {
        if let Some(text) = &draft.bundle {
            let b = bundle::parse(text).map_err(|p| EngineError::Invalid(p.join("\n")))?;
            let name = crate::blueprint::parse(&b.blueprint).ok().and_then(|f| f.blueprints.keys().next().cloned());
            return Ok(Material {
                blueprint: b.blueprint.clone(),
                skills: b
                    .skills
                    .iter()
                    .map(|(n, s)| {
                        let mut files = vec![("SKILL.md".to_string(), s.skill_md.clone().unwrap_or_default())];
                        files.extend(s.files.iter().map(|(f, t)| (f.clone(), t.clone())));
                        (n.clone(), files)
                    })
                    .collect(),
                instructions: name.zip(b.instructions),
            });
        }
        let t = crate::templates::ALL
            .iter()
            .find(|t| Some(t.id) == draft.template.as_deref())
            .ok_or_else(|| EngineError::Invalid("there is no template chosen. Fix: pick one from the list.".into()))?;
        Ok(Material {
            blueprint: t.text.to_string(),
            skills: t.skills.iter().map(|s| (s.name.to_string(), s.files.iter().map(|(f, x)| (f.to_string(), x.to_string())).collect())).collect(),
            instructions: None,
        })
    }

    /// The repo a Codebase came from, when the Bundle said.
    pub(super) fn bundle_repo(draft: &FactoryDraft, name: &str) -> Option<String> {
        draft.bundle_factory()?.codebases.into_iter().find(|c| c.name == name).and_then(|c| c.repo)
    }

    /// The open Factory as one Bundle file: its Factory file's name, description, Codebases (what
    /// each owns) and Source, and its default Blueprint with the skills its phases name and its
    /// Orchestrator instructions. Importing it gives the same Factory, with folders to choose.
    pub fn export_factory(&self) -> Result<String, EngineError> {
        let open = self
            .summary(&self.index.open)
            .ok_or_else(|| EngineError::Invalid("there is no open Factory. Fix: open one first.".into()))?;
        let first = open
            .codebases
            .first()
            .ok_or_else(|| EngineError::Invalid("this Factory has no Codebase yet. Fix: add one before exporting it.".into()))?;
        let home = self.home().unwrap_or_else(|| first.folder.clone());
        let file = match self.ports.repo.read(&home, FACTORY_FILE)? {
            Some(t) => Some(factory_file::parse(&t).map_err(EngineError::Invalid)?),
            None => None,
        };
        let blueprint = match file.as_ref().and_then(|f| f.default_blueprint.clone()) {
            Some(w) => w,
            None => self.engine.project_blueprints(&first.folder)?.default,
        };
        let text = self.engine.export_blueprint(&first.folder, &blueprint)?;
        let mut b = bundle::parse(&text).map_err(|p| EngineError::Invalid(p.join("\n")))?;
        let repo_of = |folder: &str| file.as_ref().and_then(|f| f.codebases.iter().find(|c| c.folder == folder)).and_then(|c| c.repo.clone());
        let section = BundleFactory {
            name: open.name.clone(),
            description: open.description.clone(),
            source: file.as_ref().and_then(|f| f.source.clone()).or_else(|| Some(self.engine.state().github.source.clone())),
            codebases: open.codebases.iter().map(|c| BundleCodebase { name: c.name.clone(), repo: repo_of(&c.folder), owns: c.owns.clone() }).collect(),
        };
        let section = bundle::render_factory(&section).map_err(EngineError::Invalid)?;
        if let Some(p) = crate::skills::credential_problems(&section).first() {
            return Err(EngineError::Invalid(format!("the bundle was not made: factory.toml: {p}")));
        }
        b.factory = Some(section);
        bundle::write(&b).map_err(EngineError::Invalid)
    }
}

/// Where a Blueprint's instructions go in a new Factory's home.
pub(super) fn instructions_path(blueprint: &str) -> String {
    format!("{}/{}", factory_file::FACTORY_INSTRUCTIONS_DIR, crate::orchestrator::instructions::file_name(blueprint))
}
