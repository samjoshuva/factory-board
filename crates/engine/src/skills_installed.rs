//! The skills installed on this machine, copied into the Project when the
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
                "this Project already has a skill named \"{name}\", so the installed one was not copied over it. Fix: keep the Project's, or delete or rename it first; nothing was changed."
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
