//! Templates: ready-made Workflows a person starts from. Each is a complete `workflow.toml`
//! shipped with the engine, so it must parse and pass `workflow::not_runnable` (a test holds
//! every one to that). Adding one to a file appends it as a new Workflow and touches nothing else.

use serde::{Deserialize, Serialize};

use crate::workflow::{self, WorkflowFile};
use crate::PhaseSummary;

/// One built-in Template. `text` is a whole workflow file whose one Workflow is keyed by `id`.
pub struct Template {
    pub id: &'static str,
    pub name: &'static str,
    pub summary: &'static str,
    pub text: &'static str,
}

/// Every Template, in the order the app lists them.
pub const ALL: &[Template] = &[
    Template {
        id: "software",
        name: "Software",
        summary: "Plan a ticket, build it, prove it with checks, review it and merge the pull request.",
        text: workflow::DEFAULT_WORKFLOW,
    },
    Template {
        id: "seo-article",
        name: "SEO article",
        summary: "Turn a typed brief into a draft, score it against a checklist, approve it and save it to a folder.",
        text: include_str!("seo_article.toml"),
    },
];

/// A Template as the app lists it: its phases, shown before anything is written.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TemplateSummary {
    pub id: String,
    pub name: String,
    pub summary: String,
    pub phases: Vec<PhaseSummary>,
}

/// The file text with a Template added, and what was changed to fit.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TemplateAdded {
    pub text: String,
    /// The name the new Workflow has in the file (the Template's id, or that with `-2`, `-3`...).
    pub workflow: String,
    /// Labels the Template names that another Workflow already claims; the new one does not take them.
    pub dropped_labels: Vec<String>,
}

pub fn add(existing: &str, id: &str) -> Result<TemplateAdded, String> {
    let template = ALL.iter().find(|t| t.id == id).ok_or_else(|| format!("there is no template \"{id}\"."))?;
    add_text(existing, template.id, template.text)
}

pub(crate) fn add_text(existing: &str, id: &str, template: &str) -> Result<TemplateAdded, String> {
    if existing.trim().is_empty() {
        return Ok(TemplateAdded { text: template.to_string(), workflow: id.to_string(), dropped_labels: vec![] });
    }
    let file: WorkflowFile = toml::from_str(existing)
        .map_err(|_| "the file is not valid TOML, so a template cannot be added. Fix: correct it in the text view first.".to_string())?;
    let name = (1..)
        .map(|n| if n == 1 { id.to_string() } else { format!("{id}-{n}") })
        .find(|n| !file.workflows.contains_key(n))
        .unwrap();
    let taken: Vec<&str> = file.workflows.values().flat_map(|w| w.labels.iter().map(String::as_str)).collect();
    let mut dropped = vec![];
    let from = template.lines().position(|l| l.starts_with("[workflows.")).ok_or("the template has no workflow.")?;
    let mut body: Vec<String> = vec![];
    for line in template.lines().skip(from) {
        let rename = |head: &str| line.strip_prefix(&format!("{head}workflows.{id}")).map(|rest| format!("{head}workflows.{name}{rest}"));
        if let Some(l) = rename("[[").or_else(|| rename("[")) {
            body.push(l);
        } else if line.trim_start().starts_with("labels") {
            let all: Vec<String> = line.split('"').skip(1).step_by(2).map(str::to_string).collect();
            let (kept, lost): (Vec<_>, Vec<_>) = all.into_iter().partition(|l| !taken.iter().any(|t| t.eq_ignore_ascii_case(l)));
            dropped.extend(lost);
            if !kept.is_empty() {
                let list: Vec<String> = kept.iter().map(|l| format!("\"{l}\"")).collect();
                body.push(format!("labels = [{}]", list.join(", ")));
            }
        } else {
            body.push(line.to_string());
        }
    }
    let text = format!("{}\n\n# From the {id} template.\n{}\n", existing.trim_end(), body.join("\n").trim_end());
    workflow::read(&text).map_err(|p| format!("the template did not fit this file: {}", p.join(" ")))?;
    Ok(TemplateAdded { text, workflow: name, dropped_labels: dropped })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_label_another_workflow_has_is_not_claimed() {
        let existing = "version = 1\ndefault = \"a\"\n\n[workflows.a]\nlabels = [\"Article\"]\n\n[[workflows.a.phases]]\nname = \"Do\"\nstep = \"agent\"\n";
        let template = "version = 1\ndefault = \"seo\"\n\n[workflows.seo]\nlabels = [\"article\", \"seo\"]\n\n[[workflows.seo.phases]]\nname = \"Draft\"\nstep = \"agent\"\n";
        let added = add_text(existing, "seo", template).unwrap();
        assert_eq!(added.dropped_labels, ["article"]);
        let file = workflow::parse(&added.text).unwrap();
        assert_eq!(file.workflows["seo"].labels, ["seo"]);
        assert_eq!(file.workflows["a"].labels, ["Article"]);
    }
}
