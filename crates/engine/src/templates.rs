//! Templates: ready-made Workflows a person starts from. Each is a complete `workflow.toml`
//! shipped with the engine, so it must parse and pass `workflow::not_runnable` (a test holds
//! every one to that). A setup drafts from one with no agent, and gives them to the agent as examples.

use serde::{Deserialize, Serialize};

use crate::PhaseSummary;

/// One built-in Template. `text` is a whole workflow file whose one Workflow is keyed by `id`.
pub struct Template {
    pub id: &'static str,
    pub name: &'static str,
    pub summary: &'static str,
    pub text: &'static str,
    /// The skills it ships: each a folder of files written into the Project's `.claude/skills`.
    pub skills: &'static [ShippedSkill],
}

/// One skill a Template ships. `files` are paths inside its folder, `SKILL.md` first.
pub struct ShippedSkill {
    pub name: &'static str,
    pub files: &'static [(&'static str, &'static str)],
}

macro_rules! skill {
    ($tpl:literal, $name:literal, $($file:literal),+) => {
        ShippedSkill { name: $name, files: &[$(($file, include_str!(concat!("template_skills/", $tpl, "/", $name, "/", $file)))),+] }
    };
}

/// Every Template, in the order the app lists them.
pub const ALL: &[Template] = &[
    Template {
        id: "software",
        name: "Software",
        summary: "Build a small fix straight away or plan the rest first, prove it with checks, review it and merge the pull request.",
        text: include_str!("software.toml"),
        skills: &[skill!("software", "plan-ticket", "SKILL.md", "plan-outline.md"), skill!("software", "build-ticket", "SKILL.md")],
    },
    Template {
        id: "bug-fix",
        name: "Bug fix",
        summary: "Triage a reported bug, plan the fix, fix it, prove it with checks and a fresh reviewer, and merge the pull request.",
        text: include_str!("bug_fix.toml"),
        skills: &[skill!("bug-fix", "triage-bug", "SKILL.md"), skill!("bug-fix", "plan-fix", "SKILL.md"), skill!("bug-fix", "fix-bug", "SKILL.md")],
    },
    Template {
        id: "seo-article",
        name: "SEO article",
        summary: "Turn a typed brief into a draft, score it against a checklist, approve it and save it to a folder.",
        text: include_str!("seo_article.toml"),
        skills: &[skill!("seo-article", "read-seo-brief", "SKILL.md"), skill!("seo-article", "write-seo-article", "SKILL.md", "article-structure.md")],
    },
];

/// A Template as the app lists it: its phases, shown before anything is written.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TemplateSummary {
    pub id: String,
    pub name: String,
    pub summary: String,
    pub phases: Vec<PhaseSummary>,
    /// The phases and the paths between them, to draw.
    #[serde(default)]
    pub diagram: crate::Diagram,
    /// The names of the skills adding it writes into the Project.
    #[serde(default)]
    pub skills: Vec<String>,
}
