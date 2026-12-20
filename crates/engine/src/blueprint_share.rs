//! Sharing a Blueprint as a bundle and importing one (`blueprint_bundle.rs` has the layout). A
//! bundle holds one Blueprint that stands alone (a base is folded in), the skills its phases name
//! with their supporting files, and its Orchestrator instructions. Importing reads it, shows every
//! phase, command, skill and instruction, and only then writes them: the Blueprint into the
//! Project's `blueprint.toml`, the skills into `.claude/skills`, the instructions into
//! `.claude/orchestrator`. Nothing is overwritten: a name, label, skill or instructions file
//! already here with other text is reported and the import is refused whole. Skills and
//! instructions steer an agent, so they are only ever written by this accepted import (ADR 0010);
//! once there they are rule files like any other (changing one is gated). The Blueprint must
//! parse and be something the board can run (the safety floor), its commands arrive unapproved
//! (see `phase_commands.rs`), and a file holding something that looks like a credential is
//! refused without repeating it. A plain Blueprint file shared the old way is a bundle of one file.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use crate::blueprint::{self, StepType, Blueprint, BlueprintFile};
use crate::blueprint_bundle::{self as bundle, Bundle, BundleSkill};
use crate::{Engine, EngineError, Event};

/// One phase of a file about to be imported, with the commands it would run once approved.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ImportPhase {
    pub phase: String,
    pub step: StepType,
    pub commands: Vec<String>,
    /// The skills it names, which the bundle brings or the Project has.
    #[serde(default)]
    pub skills: Vec<String>,
    #[serde(default)]
    pub goal: Option<String>,
    #[serde(default)]
    pub done_when: Option<String>,
    #[serde(default)]
    pub question: Option<crate::blueprint::PhaseQuestion>,
}

/// A supporting file of a skill about to be imported.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ImportFile {
    pub name: String,
    pub content: String,
}

/// A skill in a bundle, shown in full before it is written.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ImportSkill {
    pub name: String,
    pub description: String,
    /// The whole `SKILL.md`.
    pub content: String,
    pub files: Vec<ImportFile>,
    /// What is wrong with it, never repeating its text.
    pub problems: Vec<String>,
    /// A skill of this name is here with other text. It is not replaced, and the import is refused.
    pub taken: bool,
    /// The Project already has exactly this skill; nothing is written for it.
    pub same: bool,
}

/// A bundle's Orchestrator instructions, shown in full before they are written.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ImportInstructions {
    pub content: String,
    /// The Blueprint already has instructions here with other text. Not replaced; the import is refused.
    pub taken: bool,
    pub same: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ImportLabelConflict {
    pub label: String,
    /// The Blueprint already using it.
    #[serde(alias = "workflow")]
    pub blueprint: String,
}

/// What importing a file would do, read without writing anything.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct BlueprintImportPreview {
    /// The Blueprint's name in the file, when it has exactly one.
    #[serde(alias = "workflow")]
    pub blueprint: Option<String>,
    pub labels: Vec<String>,
    pub phases: Vec<ImportPhase>,
    /// The phases and the paths between them, to draw.
    #[serde(default)]
    pub diagram: crate::Diagram,
    /// A Blueprint of that name already exists here.
    pub name_taken: bool,
    pub label_conflicts: Vec<ImportLabelConflict>,
    /// The skills the bundle brings, each in full. Empty for a plain Blueprint file.
    #[serde(default)]
    pub skills: Vec<ImportSkill>,
    #[serde(default)]
    pub instructions: Option<ImportInstructions>,
    /// Why the file cannot be imported at all (does not parse, or the board cannot run it).
    pub problems: Vec<String>,
}

#[derive(Serialize)]
struct Fragment<'a> {
    blueprints: BTreeMap<&'a str, &'a Blueprint>,
}

fn standalone(file: &BlueprintFile, name: &str) -> Option<Blueprint> {
    let mut w = file.blueprints.get(name)?.clone();
    w.base = None;
    w.overrides.clear();
    Some(w)
}

impl Engine {
    /// One Blueprint of the Project as a bundle to give to another team: the Blueprint file, the
    /// Project's skills its phases name (with supporting files) and its Orchestrator instructions.
    pub fn export_blueprint(&self, repo: &str, name: &str) -> Result<String, EngineError> {
        let file = self.project_blueprints(repo)?;
        let w = standalone(&file, name).ok_or_else(|| {
            EngineError::Invalid(format!("this Project has no blueprint \"{name}\". Fix: pick one from the Blueprint view."))
        })?;
        let mut skills = BTreeMap::new();
        for s in w.phases.iter().flat_map(|p| &p.skills) {
            if skills.contains_key(s) || !crate::skills::valid_name(s) {
                continue;
            }
            let dir = format!("{}/{s}", crate::skills::SKILLS_DIR);
            let Some(skill_md) = self.ports.repo.read(repo, &format!("{dir}/SKILL.md"))? else { continue };
            let mut files = BTreeMap::new();
            for f in self.ports.repo.list(repo, &dir)?.into_iter().filter(|f| f != "SKILL.md") {
                let body = self.ports.repo.read(repo, &format!("{dir}/{f}")).ok().flatten().ok_or_else(|| {
                    EngineError::Invalid(format!("the skill \"{s}\" has a file \"{f}\" that cannot be shared as text. Fix: remove it or replace it with a text file."))
                })?;
                files.insert(f, body);
            }
            skills.insert(s.to_string(), BundleSkill { skill_md: Some(skill_md), files });
        }
        let instructions = self.read_instructions_text(repo, name)?.filter(|t| !t.trim().is_empty());
        let out = BlueprintFile { version: file.version, default: name.to_string(), blueprints: BTreeMap::from([(name.to_string(), w)]) };
        let blueprint = toml::to_string(&out).map_err(|e| EngineError::Invalid(format!("the blueprint could not be written as a file: {e}")))?;
        let text = bundle::write(&Bundle { blueprint, skills, instructions, factory: None }).map_err(EngineError::Invalid)?;
        // What leaves this machine is checked like what arrives: never a credential.
        if let Err(p) = self.bundle_credentials(&bundle::parse(&text).expect("just written")) {
            return Err(EngineError::Invalid(format!("the bundle was not made: {}", p.join(" "))));
        }
        Ok(text)
    }

    /// Credential-like content in any file of the bundle, by file, never repeating it.
    fn bundle_credentials(&self, b: &Bundle) -> Result<(), Vec<String>> {
        let mut out = vec![];
        let mut scan = |path: String, text: &str| {
            for p in crate::skills::credential_problems(text) {
                out.push(format!("{path}: {p}"));
            }
        };
        scan("blueprint.toml".into(), &b.blueprint);
        for (name, s) in &b.skills {
            scan(format!("skills/{name}/SKILL.md"), s.skill_md.as_deref().unwrap_or(""));
            for (f, body) in &s.files {
                scan(format!("skills/{name}/{f}"), body);
            }
        }
        if let Some(i) = &b.instructions {
            scan("instructions.md".into(), i);
        }
        if let Some(f) = &b.factory {
            scan("factory.toml".into(), f);
        }
        if out.is_empty() {
            Ok(())
        } else {
            Err(out)
        }
    }

    /// What importing this file would do. Writes nothing.
    pub fn preview_blueprint_import(&self, repo: &str, text: &str) -> BlueprintImportPreview {
        let mut out = BlueprintImportPreview::default();
        let parsed = match bundle::parse(text) {
            Ok(b) => b,
            Err(p) => {
                out.problems = p;
                return out;
            }
        };
        // A credential anywhere refuses the whole bundle, and nothing of it is shown.
        if let Err(p) = self.bundle_credentials(&parsed) {
            out.problems = p.into_iter().map(|m| format!("{m} The bundle was not read further.")).collect();
            return out;
        }
        let file = match blueprint::parse(&parsed.blueprint) {
            Ok(f) => f,
            Err(p) => {
                out.problems = p;
                return out;
            }
        };
        out.problems = blueprint::not_runnable(&file);
        if file.blueprints.len() != 1 {
            out.problems.push(format!(
                "the file holds {} blueprints. Fix: a shared file holds one Blueprint; share them one at a time.",
                file.blueprints.len()
            ));
            return out;
        }
        let (name, w) = file.blueprints.iter().next().expect("one blueprint");
        out.blueprint = Some(name.clone());
        out.labels = w.labels.clone();
        out.diagram = crate::diagram::of(w);
        out.phases = w
            .phases
            .iter()
            .map(|p| ImportPhase {
                phase: p.name.clone(),
                step: p.step,
                commands: p.commands.clone(),
                skills: p.skills.clone(),
                goal: p.goal.clone().or_else(|| p.prompt.clone()),
                done_when: p.done_when.clone(),
                question: p.question.clone(),
            })
            .collect();
        for (sname, s) in &parsed.skills {
            let md = s.skill_md.clone().unwrap_or_default();
            let (_, description, _) = crate::skills::split(&md);
            let problems = crate::skills::problems_of(&md);
            for p in problems.iter().filter(|p| p.contains("empty")) {
                out.problems.push(format!("the skill \"{sname}\" in the bundle: {p}"));
            }
            let dir = format!("{}/{sname}", crate::skills::SKILLS_DIR);
            let taken_here = self.ports.repo.exists(repo, &dir).unwrap_or(false);
            let same = taken_here && self.skill_same(repo, &dir, s);
            out.skills.push(ImportSkill {
                name: sname.clone(),
                description: description.unwrap_or_default(),
                content: md,
                files: s.files.iter().map(|(n, c)| ImportFile { name: n.clone(), content: c.clone() }).collect(),
                problems,
                taken: taken_here && !same,
                same,
            });
        }
        out.instructions = parsed.instructions.as_ref().map(|c| {
            let here = self.read_instructions_text(repo, name).ok().flatten();
            let same = here.as_deref().is_some_and(|h| h.trim_end() == c.trim_end());
            ImportInstructions { content: c.clone(), taken: here.is_some() && !same, same }
        });
        if let Ok(mine) = self.project_blueprints(repo) {
            out.name_taken = mine.blueprints.contains_key(name);
            for label in &w.labels {
                if let Some((owner, _)) =
                    mine.blueprints.iter().find(|(_, o)| o.labels.iter().any(|l| l.eq_ignore_ascii_case(label)))
                {
                    out.label_conflicts.push(ImportLabelConflict { label: label.clone(), blueprint: owner.clone() });
                }
            }
        }
        out
    }

    /// The Project's skill in `dir` already holds exactly this text and every one of these files.
    fn skill_same(&self, repo: &str, dir: &str, s: &BundleSkill) -> bool {
        let same = |path: String, want: &str| self.ports.repo.read(repo, &path).ok().flatten().is_some_and(|h| h.trim_end() == want.trim_end());
        same(format!("{dir}/SKILL.md"), s.skill_md.as_deref().unwrap_or("")) && s.files.iter().all(|(f, body)| same(format!("{dir}/{f}"), body))
    }

    pub(crate) fn import_blueprint(
        &self,
        next: &mut crate::BoardState,
        repo: &str,
        text: &str,
        name: Option<String>,
        without_labels: bool,
    ) -> Result<Vec<Event>, EngineError> {
        let preview = self.preview_blueprint_import(repo, text);
        if !preview.problems.is_empty() {
            return Err(EngineError::Invalid(preview.problems.join("\n")));
        }
        let parsed = bundle::parse(text).expect("previewed");
        let file = blueprint::parse(&parsed.blueprint).expect("previewed");
        let original = file.blueprints.keys().next().expect("one blueprint").clone();
        let name = name.map(|n| n.trim().to_string()).filter(|n| !n.is_empty()).unwrap_or_else(|| original.clone());
        let mine = self.project_blueprints(repo)?;
        if mine.blueprints.contains_key(&name) {
            return Err(EngineError::Invalid(format!(
                "a blueprint named \"{name}\" already exists in this Project. Fix: import it under another name; nothing was changed."
            )));
        }
        let mut w = standalone(&file, &original).expect("present");
        if without_labels {
            w.labels.clear();
        }
        let conflicts: Vec<String> = w
            .labels
            .iter()
            .filter_map(|l| {
                mine.blueprints
                    .iter()
                    .find(|(_, o)| o.labels.iter().any(|x| x.eq_ignore_ascii_case(l)))
                    .map(|(owner, _)| format!("label \"{l}\" is already used by blueprint \"{owner}\""))
            })
            .collect();
        if !conflicts.is_empty() {
            return Err(EngineError::Invalid(format!("{}. Fix: import it without its labels; nothing was changed.", conflicts.join("; "))));
        }
        let mut clashes: Vec<String> = preview
            .skills
            .iter()
            .filter(|k| k.taken)
            .map(|k| format!("a skill named \"{}\" already exists in this Project with other text", k.name))
            .collect();
        let instructions_path = self.instructions_path(repo, &name);
        if let Some(i) = &parsed.instructions {
            let here = self.read_instructions_text(repo, &name)?;
            if here.as_deref().is_some_and(|h| h.trim_end() != i.trim_end()) {
                clashes.push(format!("the blueprint \"{name}\" already has instructions in this Project with other text"));
            }
        }
        if !clashes.is_empty() {
            return Err(EngineError::Invalid(format!(
                "{}. Fix: rename or remove yours first, or import without this bundle's version; nothing was changed.",
                clashes.join("; ")
            )));
        }
        let fragment = toml::to_string(&Fragment { blueprints: BTreeMap::from([(name.as_str(), &w)]) })
            .map_err(|e| EngineError::Invalid(format!("the blueprint could not be written: {e}")))?;
        let blueprint_path = self.blueprint_path(repo);
        let current = match self.read_blueprint_text(repo)? {
            Some(t) => t,
            None => blueprint::DEFAULT_BLUEPRINT.to_string(),
        };
        let merged = format!("{}\n\n{}", current.trim_end(), fragment);
        let problems = self.blueprint_text_problems(&merged);
        if !problems.is_empty() {
            return Err(EngineError::Invalid(problems.join("\n")));
        }
        let mut skills_added = vec![];
        for (sname, k) in preview.skills.iter().zip(parsed.skills.values()).filter(|(p, _)| !p.same) {
            let dir = format!("{}/{}", crate::skills::SKILLS_DIR, sname.name);
            self.ports.repo.write(repo, &format!("{dir}/SKILL.md"), k.skill_md.as_deref().unwrap_or(""))?;
            for (f, body) in &k.files {
                self.ports.repo.write(repo, &format!("{dir}/{f}"), body)?;
            }
            skills_added.push(sname.name.clone());
        }
        let mut instructions_added = false;
        if let Some(i) = &parsed.instructions {
            if self.read_instructions_text(repo, &name)?.is_none() {
                self.ports.repo.write(repo, &instructions_path, i)?;
                instructions_added = true;
            }
        }
        self.ports.repo.write(repo, blueprint_path, &merged)?;
        // An import never inherits approvals, not even those left by a Blueprint once called this.
        next.command_approvals.retain(|a| a.blueprint != name);
        Ok(vec![Event::BlueprintImported { repo: repo.to_string(), blueprint: name, skills: skills_added, instructions: instructions_added }])
    }
}
