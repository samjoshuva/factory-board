//! Templates: ready-made Blueprints a person starts from. Each is a complete `blueprint.toml`
//! shipped with the engine, so it must parse (a test holds every
//! one to that). A setup drafts from one with no agent, and gives them to the agent as examples.

use serde::{Deserialize, Serialize};

use crate::StepSummary;

/// One built-in Template. `text` is a whole blueprint file whose one Blueprint is keyed by `id`.
pub struct Template {
    pub id: &'static str,
    pub name: &'static str,
    pub summary: &'static str,
    pub text: &'static str,
    /// The skills it ships: each a folder of files written into the Project's `.claude/skills`.
    pub skills: &'static [ShippedSkill],
    /// The rubrics it ships (`.claude/rubrics`): what the reviewer and the Retro look for.
    pub rubrics: &'static [crate::rubrics::RubricKind],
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
        summary: "Plan the ticket, build it, check it and merge the pull request once you approve. A small, spelled-out change skips the plan.",
        text: include_str!("software.toml"),
        skills: &[skill!("software", "plan-ticket", "SKILL.md", "plan-outline.md"), skill!("software", "triage-bug", "SKILL.md"), skill!("software", "build-ticket", "SKILL.md")],
        rubrics: &crate::rubrics::RubricKind::ALL,
    },
];

/// The Template of this id.
pub fn named(id: &str) -> Result<&'static Template, crate::EngineError> {
    ALL.iter().find(|t| t.id == id).ok_or_else(|| crate::EngineError::Invalid(format!("there is no template \"{id}\". Fix: pick one from the list.")))
}

/// A Template as the app lists it: its steps, shown before anything is written.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TemplateSummary {
    pub id: String,
    pub name: String,
    pub summary: String,
    pub steps: Vec<StepSummary>,
    /// How approved work leaves the board.
    #[serde(default)]
    pub deliver: Option<crate::blueprint::Deliver>,
    /// The names of the skills adding it writes into the Project.
    #[serde(default)]
    pub skills: Vec<String>,
}
