//! Sharing a Workflow as a file and importing one. A shared file holds one Workflow, stands alone
//! (a base is folded in) and is an ordinary workflow file. Importing reads it, shows every phase
//! and command, and only then adds it to the Project's `workflow.toml`. Nothing is overwritten:
//! a name or label already in use is reported. The file must parse and be something the board can
//! run (the safety floor), and its commands arrive unapproved (see `phase_commands.rs`), so
//! nothing in it runs until a person has read and approved it.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use crate::workflow::{self, StepType, Workflow, WorkflowFile};
use crate::{Engine, EngineError, Event};

/// One phase of a file about to be imported, with the commands it would run once approved.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ImportPhase {
    pub phase: String,
    pub step: StepType,
    pub commands: Vec<String>,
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
    /// A Workflow of that name already exists here.
    pub name_taken: bool,
    pub label_conflicts: Vec<ImportLabelConflict>,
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
    /// One Workflow of the Project as a file to give to another team.
    pub fn export_workflow(&self, repo: &str, name: &str) -> Result<String, EngineError> {
        let file = self.project_workflows(repo)?;
        let w = standalone(&file, name).ok_or_else(|| {
            EngineError::Invalid(format!("this project has no workflow \"{name}\". Fix: pick one from the Workflow view."))
        })?;
        let out = WorkflowFile { version: file.version, default: name.to_string(), workflows: BTreeMap::from([(name.to_string(), w)]) };
        toml::to_string(&out).map_err(|e| EngineError::Invalid(format!("the workflow could not be written as a file: {e}")))
    }

    /// What importing this file would do. Writes nothing.
    pub fn preview_workflow_import(&self, repo: &str, text: &str) -> WorkflowImportPreview {
        let mut out = WorkflowImportPreview::default();
        let file = match workflow::parse(text) {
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
        out.phases = w.phases.iter().map(|p| ImportPhase { phase: p.name.clone(), step: p.step, commands: p.commands.clone() }).collect();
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
        let file = workflow::parse(text).expect("previewed");
        let original = file.workflows.keys().next().expect("one workflow").clone();
        let name = name.map(|n| n.trim().to_string()).filter(|n| !n.is_empty()).unwrap_or_else(|| original.clone());
        let mine = self.project_workflows(repo)?;
        if mine.workflows.contains_key(&name) {
            return Err(EngineError::Invalid(format!(
                "a workflow named \"{name}\" already exists in this project. Fix: import it under another name; nothing was changed."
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
        self.ports.repo.write(repo, workflow::WORKFLOW_FILE, &merged)?;
        // An import never inherits approvals, not even those left by a Workflow once called this.
        next.command_approvals.retain(|a| a.workflow != name);
        Ok(vec![Event::WorkflowImported { repo: repo.to_string(), workflow: name }])
    }
}
