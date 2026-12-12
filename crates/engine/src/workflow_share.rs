//! Sharing a Workflow as a bundle and importing one (`workflow_bundle.rs` has the layout). A
//! bundle holds one Workflow that stands alone (a base is folded in), the skills its phases name
//! with their supporting files, and its Orchestrator instructions. Importing reads it, shows every
//! phase, command, skill and instruction, and only then writes them: the Workflow into the
//! Project's `workflow.toml`, the skills into `.claude/skills`, the instructions into
//! `.claude/orchestrator`. Nothing is overwritten: a name, label, skill or instructions file
//! already here with other text is reported and the import is refused whole. Skills and
//! instructions steer an agent, so they are only ever written by this accepted import (ADR 0010);
//! once there they are rule files like any other (changing one is gated). The Workflow must
//! parse and be something the board can run (the safety floor), its commands arrive unapproved
//! (see `phase_commands.rs`), and a file holding something that looks like a credential is
//! refused without repeating it. A plain Workflow file shared the old way is a bundle of one file.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use crate::workflow::{self, StepType, Workflow, WorkflowFile};
use crate::workflow_bundle::{self as bundle, Bundle, BundleSkill};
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
    pub question: Option<crate::workflow::PhaseQuestion>,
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
    /// The Workflow already has instructions here with other text. Not replaced; the import is refused.
    pub taken: bool,
    pub same: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ImportLabelConflict {
    pub label: String,
    /// The Workflow already using it.
    pub workflow: String,
}

/// What importing a file would do, read without writing anything.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct WorkflowImportPreview {
    /// The Workflow's name in the file, when it has exactly one.
    pub workflow: Option<String>,
    pub labels: Vec<String>,
    pub phases: Vec<ImportPhase>,
    /// The phases and the paths between them, to draw.
    #[serde(default)]
    pub diagram: crate::Diagram,
    /// A Workflow of that name already exists here.
    pub name_taken: bool,
    pub label_conflicts: Vec<ImportLabelConflict>,
    /// The skills the bundle brings, each in full. Empty for a plain Workflow file.
    #[serde(default)]
    pub skills: Vec<ImportSkill>,
    #[serde(default)]
    pub instructions: Option<ImportInstructions>,
    /// Why the file cannot be imported at all (does not parse, or the board cannot run it).
    pub problems: Vec<String>,
}

#[derive(Serialize)]
struct Fragment<'a> {
    workflows: BTreeMap<&'a str, &'a Workflow>,
}

fn standalone(file: &WorkflowFile, name: &str) -> Option<Workflow> {
    let mut w = file.workflows.get(name)?.clone();
    w.base = None;
    w.overrides.clear();
    Some(w)
}

impl Engine {
    /// One Workflow of the Project as a bundle to give to another team: the Workflow file, the
    /// Project's skills its phases name (with supporting files) and its Orchestrator instructions.
    pub fn export_workflow(&self, repo: &str, name: &str) -> Result<String, EngineError> {
        let file = self.project_workflows(repo)?;
        let w = standalone(&file, name).ok_or_else(|| {
            EngineError::Invalid(format!("this Project has no workflow \"{name}\". Fix: pick one from the Workflow view."))
        })?;
        let mut skills = BTreeMap::new();
        for s in w.phases.iter().flat_map(|p| p.skills.iter().chain(p.skill.iter())) {
            let s = s.trim_start_matches('/');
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
        let instructions = self.ports.repo.read(repo, &crate::orchestrator::instructions::path_for(name))?.filter(|t| !t.trim().is_empty());
        let out = WorkflowFile { version: file.version, default: name.to_string(), workflows: BTreeMap::from([(name.to_string(), w)]) };
        let workflow = toml::to_string(&out).map_err(|e| EngineError::Invalid(format!("the workflow could not be written as a file: {e}")))?;
        let text = bundle::write(&Bundle { workflow, skills, instructions }).map_err(EngineError::Invalid)?;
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
        scan("workflow.toml".into(), &b.workflow);
        for (name, s) in &b.skills {
            scan(format!("skills/{name}/SKILL.md"), s.skill_md.as_deref().unwrap_or(""));
            for (f, body) in &s.files {
                scan(format!("skills/{name}/{f}"), body);
            }
        }
        if let Some(i) = &b.instructions {
            scan("instructions.md".into(), i);
        }
        if out.is_empty() {
            Ok(())
        } else {
            Err(out)
        }
    }

    /// What importing this file would do. Writes nothing.
    pub fn preview_workflow_import(&self, repo: &str, text: &str) -> WorkflowImportPreview {
        let mut out = WorkflowImportPreview::default();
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
        let file = match workflow::parse(&parsed.workflow) {
            Ok(f) => f,
            Err(p) => {
                out.problems = p;
                return out;
            }
        };
        out.problems = workflow::not_runnable(&file);
        if file.workflows.len() != 1 {
            out.problems.push(format!(
                "the file holds {} workflows. Fix: a shared file holds one Workflow; share them one at a time.",
                file.workflows.len()
            ));
            return out;
        }
        let (name, w) = file.workflows.iter().next().expect("one workflow");
        out.workflow = Some(name.clone());
        out.labels = w.labels.clone();
        out.diagram = crate::diagram::of(w);
        out.phases = w
            .phases
            .iter()
            .map(|p| ImportPhase {
                phase: p.name.clone(),
                step: p.step,
                commands: p.commands.clone(),
                skills: p.skills.iter().chain(p.skill.iter()).map(|s| s.trim_start_matches('/').to_string()).collect(),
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
            let here = self.ports.repo.read(repo, &crate::orchestrator::instructions::path_for(name)).ok().flatten();
            let same = here.as_deref().is_some_and(|h| h.trim_end() == c.trim_end());
            ImportInstructions { content: c.clone(), taken: here.is_some() && !same, same }
        });
        if let Ok(mine) = self.project_workflows(repo) {
            out.name_taken = mine.workflows.contains_key(name);
            for label in &w.labels {
                if let Some((owner, _)) =
                    mine.workflows.iter().find(|(_, o)| o.labels.iter().any(|l| l.eq_ignore_ascii_case(label)))
                {
                    out.label_conflicts.push(ImportLabelConflict { label: label.clone(), workflow: owner.clone() });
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

    pub(crate) fn import_workflow(
        &self,
        next: &mut crate::BoardState,
        repo: &str,
        text: &str,
        name: Option<String>,
        without_labels: bool,
    ) -> Result<Vec<Event>, EngineError> {
        let preview = self.preview_workflow_import(repo, text);
        if !preview.problems.is_empty() {
            return Err(EngineError::Invalid(preview.problems.join("\n")));
        }
        let parsed = bundle::parse(text).expect("previewed");
        let file = workflow::parse(&parsed.workflow).expect("previewed");
        let original = file.workflows.keys().next().expect("one workflow").clone();
        let name = name.map(|n| n.trim().to_string()).filter(|n| !n.is_empty()).unwrap_or_else(|| original.clone());
        let mine = self.project_workflows(repo)?;
        if mine.workflows.contains_key(&name) {
            return Err(EngineError::Invalid(format!(
                "a workflow named \"{name}\" already exists in this Project. Fix: import it under another name; nothing was changed."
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
                mine.workflows
                    .iter()
                    .find(|(_, o)| o.labels.iter().any(|x| x.eq_ignore_ascii_case(l)))
                    .map(|(owner, _)| format!("label \"{l}\" is already used by workflow \"{owner}\""))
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
        let instructions_path = crate::orchestrator::instructions::path_for(&name);
        if let Some(i) = &parsed.instructions {
            let here = self.ports.repo.read(repo, &instructions_path)?;
            if here.as_deref().is_some_and(|h| h.trim_end() != i.trim_end()) {
                clashes.push(format!("the workflow \"{name}\" already has instructions in this Project with other text"));
            }
        }
        if !clashes.is_empty() {
            return Err(EngineError::Invalid(format!(
                "{}. Fix: rename or remove yours first, or import without this bundle's version; nothing was changed.",
                clashes.join("; ")
            )));
        }
        let fragment = toml::to_string(&Fragment { workflows: BTreeMap::from([(name.as_str(), &w)]) })
            .map_err(|e| EngineError::Invalid(format!("the workflow could not be written: {e}")))?;
        let current = match self.ports.repo.read(repo, workflow::WORKFLOW_FILE)? {
            Some(t) => t,
            None => workflow::DEFAULT_WORKFLOW.to_string(),
        };
        let merged = format!("{}\n\n{}", current.trim_end(), fragment);
        let problems = self.workflow_text_problems(&merged);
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
            if self.ports.repo.read(repo, &instructions_path)?.is_none() {
                self.ports.repo.write(repo, &instructions_path, i)?;
                instructions_added = true;
            }
        }
        self.ports.repo.write(repo, workflow::WORKFLOW_FILE, &merged)?;
        // An import never inherits approvals, not even those left by a Workflow once called this.
        next.command_approvals.retain(|a| a.workflow != name);
        Ok(vec![Event::WorkflowImported { repo: repo.to_string(), workflow: name, skills: skills_added, instructions: instructions_added }])
    }
}
