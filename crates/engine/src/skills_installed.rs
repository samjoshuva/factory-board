//! Moving skills over: the skills installed on this machine, copied into the Project when the
//! person accepts. The places Claude Code installs to are the `InstalledSkills` adapter's
//! business; here a copy never overwrites a skill of the Project, and a skill holding something
//! that looks like a credential is refused without repeating it.

use serde::{Deserialize, Serialize};

use crate::ports::InstalledEntry;
use crate::skills::{bad_name, credential_kind, path_of, problems_of, split, valid_name, SKILLS_DIR};
use crate::{Engine, EngineError, Event};

/// A skill installed on this machine that can be copied into the Project.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct InstalledSkill {
    /// The folder name; what the copy is called in the Project.
    pub name: String,
    /// How Claude Code invokes it, for example `plugin:name`.
    pub invoked_as: String,
    /// Where it was found.
    pub source: String,
    pub description: String,
    /// Its other files, relative to its folder.
    pub files: Vec<String>,
    /// The Project already has a skill of this name, so a copy would clash and is refused.
    pub in_project: bool,
}

/// What a phase's old-style `skill = "x"` comes to once the Project is looked at.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LegacySkillState {
    /// The Project has a skill of that name: moving over uses it.
    InProject,
    /// Installed on this machine, not in the Project: moving over copies it in first.
    Installed,
    /// Found nowhere: a slash command the agent may know, or a skill that is gone.
    NotFound,
}

/// A phase's old-style `skill`, and where it stands.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LegacySkill {
    pub name: String,
    /// What the skill is called in the Project, once moved over; absent when it is found nowhere.
    pub project_name: Option<String>,
    pub state: LegacySkillState,
    /// The installed skill that matches (its place), when there is one.
    pub source: Option<String>,
    /// In words, for showing beside the phase.
    pub message: String,
}

impl Engine {
    fn installed_entries(&self) -> Vec<InstalledEntry> {
        self.ports.installed.list().unwrap_or_default().into_iter().filter(|e| valid_name(&e.name)).collect()
    }

    /// Every skill installed on this machine, with whether the Project already has one of that
    /// name. Reads only.
    pub fn installed_skills(&self, repo: &str) -> Vec<InstalledSkill> {
        let mut out: Vec<InstalledSkill> = self
            .installed_entries()
            .into_iter()
            .map(|e| {
                let text = self.ports.installed.read(&e.id, "SKILL.md").ok().flatten().unwrap_or_default();
                let mut files: Vec<String> =
                    self.ports.installed.files(&e.id).unwrap_or_default().into_iter().filter(|f| f != "SKILL.md").collect();
                files.sort();
                InstalledSkill {
                    in_project: self.ports.repo.exists(repo, &format!("{SKILLS_DIR}/{}", e.name)).unwrap_or(false),
                    description: split(&text).1.unwrap_or_default(),
                    name: e.name,
                    invoked_as: e.invoked_as,
                    source: e.source,
                    files,
                }
            })
            .collect();
        out.sort_by(|a, b| (&a.name, &a.source).cmp(&(&b.name, &b.source)));
        out
    }

    /// Where a legacy `skill` stands: the Project's own first, then the installed ones.
    pub(crate) fn legacy_skill(&self, repo: &str, raw: &str) -> LegacySkill {
        let name = raw.trim().trim_start_matches('/').to_string();
        let found = self.installed_entries().into_iter().find(|e| e.invoked_as == name || e.name == name);
        let local = found.as_ref().map(|e| e.name.clone()).unwrap_or_else(|| name.clone());
        let in_project = valid_name(&local) && self.ports.repo.exists(repo, &format!("{SKILLS_DIR}/{local}")).unwrap_or(false);
        let (state, source, message) = if in_project {
            (LegacySkillState::InProject, found.map(|e| e.source), format!("\"{name}\" is a skill of this Project. Move it over to give the run its full text."))
        } else if let Some(e) = found {
            let m = format!("\"{name}\" is installed on this machine ({}), not in this Project. Copy it in to keep it with the Project.", e.source);
            (LegacySkillState::Installed, Some(e.source), m)
        } else {
            (
                LegacySkillState::NotFound,
                None,
                format!("\"{name}\" is not in this Project and not installed on this machine. Fix: write it on the Skills page, copy another in, or clear it."),
            )
        };
        LegacySkill { project_name: (state != LegacySkillState::NotFound).then_some(local), name, state, source, message }
    }

    /// The text with a phase's old-style `skill` replaced by `skills`, when the Project now has
    /// that skill (copy it in first if it is only installed). Nothing else in the file changes, a
    /// prompt included, and nothing is written: the person saves the text when they choose. A
    /// run after that is given the skill's full text instead of starting with a slash command.
    pub fn move_skill_over_text(&self, repo: &str, text: &str, workflow: &str, phase: usize) -> Result<String, String> {
        let (file, _) = crate::workflow::read(text).map_err(|p| p.join(" "))?;
        let p = file
            .workflows
            .get(workflow)
            .and_then(|w| w.phases.get(phase))
            .ok_or_else(|| format!("there is no phase {} in workflow \"{workflow}\".", phase + 1))?;
        let Some(old) = p.skill.as_deref().filter(|s| !s.trim().is_empty()) else {
            return Err("this phase has no old-style skill to move over.".into());
        };
        let legacy = self.legacy_skill(repo, old);
        let local = match (legacy.state, legacy.project_name) {
            (LegacySkillState::InProject, Some(n)) => n,
            (LegacySkillState::Installed, _) => {
                return Err(format!("\"{}\" is installed here but not in this Project. Fix: copy it in first, then move the phase over.", legacy.name))
            }
            _ => return Err(format!("\"{}\" is not in this Project and not installed here. Fix: write it on the Skills page first.", legacy.name)),
        };
        let mut skills = p.skills.clone();
        if !skills.contains(&local) {
            skills.push(local);
        }
        let edit = |change| crate::PhaseEdit { workflow: workflow.to_string(), phase, change };
        let text = self.edit_workflow_text(text, &edit(crate::PhaseChange::Skills(skills)))?;
        self.edit_workflow_text(&text, &edit(crate::PhaseChange::Skill(None)))
    }

    pub(crate) fn copy_skill(&self, repo: &str, name: &str, source: Option<&str>) -> Result<Vec<Event>, EngineError> {
        let wanted = name.trim().trim_start_matches('/');
        let entry = self
            .installed_entries()
            .into_iter()
            .find(|e| (e.name == wanted || e.invoked_as == wanted) && source.is_none_or(|s| s == e.source))
            .ok_or_else(|| {
                EngineError::Invalid(format!("no skill \"{wanted}\" is installed on this machine. Fix: pick one from the list; nothing was copied."))
            })?;
        let name = entry.name.clone();
        if !valid_name(&name) {
            return Err(bad_name(&name));
        }
        if self.ports.repo.exists(repo, &format!("{SKILLS_DIR}/{name}"))? {
            return Err(EngineError::Invalid(format!(
                "this project already has a skill named \"{name}\", so the installed one was not copied over it. Fix: keep the project's, or delete or rename it first; nothing was changed."
            )));
        }
        let mut paths = self.ports.installed.files(&entry.id)?;
        paths.sort();
        let (mut files, mut skipped) = (vec![], vec![]);
        for path in paths {
            if path.starts_with('/') || path.split('/').any(|p| p == ".." || p.is_empty()) {
                skipped.push(path);
                continue;
            }
            match self.ports.installed.read(&entry.id, &path)? {
                Some(text) => files.push((path, text)),
                None => skipped.push(path),
            }
        }
        let Some((_, main)) = files.iter().find(|(p, _)| p == "SKILL.md") else {
            return Err(EngineError::Invalid(format!("the installed skill \"{name}\" has no SKILL.md, so it was not copied. Fix: pick another.")));
        };
        let refused: Vec<String> = problems_of(main).into_iter().filter(|p| p.contains("credential") || p.contains("empty")).collect();
        if !refused.is_empty() {
            return Err(EngineError::Invalid(format!("the skill \"{name}\" was not copied: {}", refused.join(" "))));
        }
        for (path, text) in files.iter().filter(|(p, _)| p != "SKILL.md") {
            if let Some((i, kind)) = text.lines().enumerate().find_map(|(i, l)| credential_kind(l).map(|k| (i, k))) {
                return Err(EngineError::Invalid(format!(
                    "the skill \"{name}\" was not copied: {path} line {} looks like a credential ({kind}). Fix: remove it there first; nothing was written.",
                    i + 1
                )));
            }
        }
        for (path, text) in &files {
            let target = if path == "SKILL.md" { path_of(&name) } else { format!("{SKILLS_DIR}/{name}/{path}") };
            self.ports.repo.write(repo, &target, text)?;
        }
        let copied = files.into_iter().map(|(p, _)| p).filter(|p| p != "SKILL.md").collect();
        Ok(vec![Event::SkillCopied { repo: repo.to_string(), name, files: copied, skipped }])
    }
}
