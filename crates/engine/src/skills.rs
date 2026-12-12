//! Skills kept in the Project. A skill is a folder `.claude/skills/<name>/` with a `SKILL.md`
//! (the format Claude Code uses: front matter with `name` and `description`, then the
//! instructions). Read and written through the `RepoFiles` adapter, so a Project with or
//! without Git holds them the same way. A skill is prose that steers an agent, so what a
//! person writes is checked: a missing name or description, empty content and anything that
//! looks like a credential are problems, and no message ever repeats the text it found.

use serde::{Deserialize, Serialize};

use crate::{Engine, EngineError, Event};

pub const SKILLS_DIR: &str = ".claude/skills";
const SKILL_FILE: &str = "SKILL.md";

/// One skill of the Project, read from its folder.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Skill {
    /// The folder name.
    pub name: String,
    /// From the front matter; empty when missing.
    pub description: String,
    /// The whole `SKILL.md`, as written.
    pub content: String,
    /// The instructions after the front matter, for showing the skill without parsing it.
    pub body: String,
    /// Other files in the folder, copied with the skill.
    pub files: Vec<String>,
    /// What is wrong with it, in words that never repeat the content.
    pub problems: Vec<String>,
    /// The phases that name this skill, as `workflow / phase`.
    pub used_by: Vec<String>,
}

/// A skill as a Workflow version holds it: the text and the supporting files, as they were when
/// a Card started. This is what a Card's run is given, so editing the skill later changes
/// nothing for it. Orchestrator instructions will be kept the same way, beside these.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct PinnedSkill {
    pub content: String,
    pub files: Vec<String>,
}

/// The skills a Workflow version holds, by skill name.
pub type SkillTexts = std::collections::BTreeMap<String, PinnedSkill>;

pub(crate) fn path_of(name: &str) -> String {
    format!("{SKILLS_DIR}/{name}/{SKILL_FILE}")
}

pub(crate) fn valid_name(name: &str) -> bool {
    !name.is_empty()
        && name.len() <= 64
        && name.chars().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-' || c == '_')
        && !name.starts_with(['-', '_'])
}

pub(crate) fn bad_name(name: &str) -> EngineError {
    EngineError::Invalid(format!(
        "\"{name}\" is not a usable skill name. Fix: use lowercase letters, digits, - and _ (up to 64), for example \"write-article\"."
    ))
}

/// The front matter value of `key` and the instructions after it.
pub(crate) fn split(text: &str) -> (Option<String>, Option<String>, String) {
    let text = text.trim_start_matches('\u{feff}');
    let mut lines = text.lines();
    let (mut name, mut description) = (None, None);
    if lines.clone().next().map(str::trim) != Some("---") {
        return (None, None, text.to_string());
    }
    lines.next();
    let mut body: Vec<&str> = vec![];
    let mut closed = false;
    for line in lines {
        if !closed {
            if line.trim() == "---" {
                closed = true;
                continue;
            }
            if let Some((k, v)) = line.split_once(':') {
                let v = v.trim().trim_matches(|c| c == '"' || c == '\'').trim().to_string();
                match k.trim() {
                    "name" if !v.is_empty() => name = Some(v),
                    "description" if !v.is_empty() => description = Some(v),
                    _ => {}
                }
            }
        } else {
            body.push(line);
        }
    }
    if !closed {
        return (None, None, text.to_string());
    }
    (name, description, body.join("\n"))
}

/// What kind of credential a line looks like, never the credential itself.
pub(crate) fn credential_kind(line: &str) -> Option<&'static str> {
    if line.contains("-----BEGIN") && line.contains("PRIVATE KEY") {
        return Some("a private key");
    }
    for tok in line.split(|c: char| !(c.is_ascii_alphanumeric() || c == '_' || c == '-')) {
        let n = tok.len();
        if (tok.starts_with("ghp_") || tok.starts_with("gho_") || tok.starts_with("ghs_") || tok.starts_with("ghu_") || tok.starts_with("github_pat_")) && n >= 20 {
            return Some("a GitHub token");
        }
        if tok.starts_with("sk-") && n >= 20 {
            return Some("an API key");
        }
        if tok.starts_with("xox") && n >= 15 && tok.as_bytes().get(3).is_some_and(|b| b"bpas".contains(b)) && tok.as_bytes().get(4) == Some(&b'-') {
            return Some("a Slack token");
        }
        if tok.starts_with("AKIA") && n == 20 && tok.chars().all(|c| c.is_ascii_uppercase() || c.is_ascii_digit()) {
            return Some("a cloud access key");
        }
        if tok.starts_with("AIza") && n >= 35 {
            return Some("an API key");
        }
        if tok.starts_with("eyJ") && n >= 20 {
            return Some("a signed token");
        }
    }
    let lower = line.to_ascii_lowercase();
    let named = ["password", "passwd", "secret", "api_key", "apikey", "api-key", "token", "auth_key"];
    if named.iter().any(|k| lower.contains(k)) {
        if let Some((_, value)) = line.split_once(['=', ':']) {
            let v = value.trim().trim_matches(|c| c == '"' || c == '\'' || c == '`' || c == ',').to_string();
            let vl = v.to_ascii_lowercase();
            let placeholder = v.starts_with(['$', '<', '{', '%', '[']) || ["your", "example", "xxx", "changeme", "placeholder", "..."].iter().any(|p| vl.contains(p));
            // A reference to a value (process.env.X1, os.getenv(KEY), a::b) is code, not the secret.
            let expression = v.contains(['.', '(', ')']) || v.contains("::") || v.contains("->");
            if v.len() >= 12
                && !expression
                && !v.contains(char::is_whitespace)
                && v.chars().any(|c| c.is_ascii_digit())
                && v.chars().any(|c| c.is_ascii_alphabetic())
                && !placeholder
            {
                return Some("a password or token");
            }
        }
    }
    None
}

/// The credential problem in a text, if any, naming the line and never the value. Used for every
/// file a person writes that steers an agent.
pub(crate) fn credential_problems(text: &str) -> Vec<String> {
    problems_of(text).into_iter().filter(|p| p.contains("credential")).collect()
}

/// Problems with a `SKILL.md`'s text.
pub(crate) fn problems_of(text: &str) -> Vec<String> {
    let mut out = vec![];
    let (name, description, body) = split(text);
    if name.is_none() {
        out.push("it has no name. Fix: add name: to the front matter at the top of SKILL.md.".to_string());
    }
    if description.is_none() {
        out.push("it has no description. Fix: add description: to the front matter, saying when to use it.".to_string());
    }
    if body.trim().is_empty() {
        out.push("its content is empty. Fix: write the instructions below the front matter.".to_string());
    }
    for (i, line) in text.lines().enumerate() {
        if let Some(kind) = credential_kind(line) {
            out.push(format!(
                "line {} looks like a credential ({kind}). Fix: remove it; keep secrets in the keychain or an environment variable, never in a file an agent reads.",
                i + 1
            ));
            break;
        }
    }
    out
}

impl Engine {
    /// The Project's skills, sorted by name, each with what is wrong with it. Empty when it has
    /// none. Reads only; the Project's workflow file is read to say which phases use each.
    pub fn skills(&self, repo: &str) -> Result<Vec<Skill>, EngineError> {
        let usage = self.skill_usage(repo);
        let mut names = self.ports.repo.list_dirs(repo, SKILLS_DIR)?;
        names.sort();
        let mut out = vec![];
        for name in names {
            let dir = format!("{SKILLS_DIR}/{name}");
            let text = self.ports.repo.read(repo, &path_of(&name))?;
            let mut files: Vec<String> = self.ports.repo.list(repo, &dir)?.into_iter().filter(|f| f != SKILL_FILE).collect();
            files.sort();
            let used_by = usage.iter().filter(|(s, _)| *s == name).map(|(_, p)| p.clone()).collect();
            out.push(match text {
                Some(content) => {
                    let (_, description, body) = split(&content);
                    Skill { name, description: description.unwrap_or_default(), body, problems: problems_of(&content), content, files, used_by }
                }
                None => Skill {
                    name,
                    files,
                    used_by,
                    problems: vec![format!("its folder has no {SKILL_FILE}. Fix: add a {SKILL_FILE} with a name, a description and the instructions.")],
                    ..Skill::default()
                },
            });
        }
        Ok(out)
    }

    /// `(skill, "workflow / phase")` for every agent phase that names a skill.
    fn skill_usage(&self, repo: &str) -> Vec<(String, String)> {
        let Ok(file) = self.project_workflows(repo) else { return vec![] };
        let mut out = vec![];
        for (wname, w) in &file.workflows {
            for p in &w.phases {
                let at = format!("{wname} / {}", p.name);
                for s in p.skills.iter().chain(p.skill.iter()) {
                    out.push((s.trim_start_matches('/').to_string(), at.clone()));
                }
            }
        }
        out
    }

    /// What stops a run that is given these skills, as plain sentences naming each skill. Empty
    /// when every one is in the Project, has its SKILL.md, is not empty and holds no credential.
    pub(crate) fn skill_blockers(&self, repo: &str, names: &[String]) -> Vec<String> {
        let mut out = vec![];
        for name in names {
            if !valid_name(name) {
                out.push(format!("the skill \"{name}\" is not a usable name. Fix: pick one of the Project's skills."));
                continue;
            }
            match self.ports.repo.exists(repo, &format!("{SKILLS_DIR}/{name}")) {
                Ok(true) => {}
                _ => {
                    out.push(format!("the skill \"{name}\" is not in this Project. Fix: write it on the Skills page, or pick another."));
                    continue;
                }
            }
            match self.ports.repo.read(repo, &path_of(name)) {
                Ok(Some(text)) => {
                    for p in problems_of(&text).into_iter().filter(|p| p.contains("credential") || p.contains("empty")) {
                        out.push(format!("the skill \"{name}\" {p}"));
                    }
                }
                _ => out.push(format!("the skill \"{name}\" has no {SKILL_FILE}. Fix: add a {SKILL_FILE} with the instructions.")),
            }
        }
        out
    }

    /// The skill as the Project has it now, when it can be used; none when missing or invalid.
    fn read_skill(&self, repo: &str, name: &str) -> Option<PinnedSkill> {
        if !self.skill_blockers(repo, &[name.to_string()]).is_empty() {
            return None;
        }
        let content = self.ports.repo.read(repo, &path_of(name)).ok().flatten()?;
        let mut files: Vec<String> = self.ports.repo.list(repo, &format!("{SKILLS_DIR}/{name}")).ok()?.into_iter().filter(|f| f != SKILL_FILE).collect();
        files.sort();
        Some(PinnedSkill { content, files })
    }

    /// The text of every usable skill the phases of a Workflow name, as the Project has it now.
    /// This is the skills half of a Workflow version; a skill that cannot be used is left out.
    pub(crate) fn current_skill_texts(&self, repo: &str, workflow: &crate::workflow::Workflow) -> SkillTexts {
        let mut out = SkillTexts::new();
        for name in workflow.phases.iter().flat_map(|p| p.skills.iter()) {
            if !out.contains_key(name) {
                if let Some(s) = valid_name(name).then(|| self.read_skill(repo, name)).flatten() {
                    out.insert(name.clone(), s);
                }
            }
        }
        out
    }

    /// The same, for a Card: its Workflow version's skill names and text when it has started, so
    /// an edit made since changes nothing for it; the Project's current skills in the Inbox. A
    /// skill the version never held (it was missing or invalid then) refuses the run, and the
    /// Card offers the newer version; it is never read from the Project afterwards.
    /// Returns the names the run was given with the text.
    pub(crate) fn skills_brief_for_card(
        &self,
        card: crate::CardId,
        repo: &str,
        phase: &str,
        current_names: &[String],
    ) -> Result<(Vec<String>, String), EngineError> {
        let placement = self.state.placements.get(&card).filter(|p| p.pinned.is_some());
        let names = placement
            .and_then(|p| p.pinned.as_ref())
            .and_then(|w| w.phase(phase))
            .map(|p| p.skills.clone())
            .unwrap_or_else(|| current_names.to_vec());
        let none = SkillTexts::new();
        let kept = placement.map(|p| &p.pinned_skills).unwrap_or(&none);
        let brief = self.skills_brief_from(repo, phase, &names, kept, placement.is_some_and(|p| p.skills_read))?;
        Ok((names, brief))
    }

    /// The text a run is given for these skills: each SKILL.md in full, and where its supporting
    /// files are, from `kept` when it holds the skill and else from the Project. Refused, naming
    /// the skill, when any is missing or invalid.
    fn skills_brief_from(&self, repo: &str, phase: &str, names: &[String], kept: &SkillTexts, started: bool) -> Result<String, EngineError> {
        if names.is_empty() {
            return Ok(String::new());
        }
        let missing: Vec<String> = names.iter().filter(|n| !kept.contains_key(*n)).cloned().collect();
        if started && !missing.is_empty() {
            let list = missing.iter().map(|n| format!("\"{n}\"")).collect::<Vec<_>>().join(", ");
            let mut why = self.skill_blockers(repo, &missing);
            if why.is_empty() {
                why.push("it was not usable when this card started.".into());
            }
            return Err(EngineError::Invalid(format!(
                "the phase \"{phase}\" cannot run: the skill(s) {list} were missing or invalid when this card started, so it does not take later edits. Fix: move the card to the newer version of its workflow, which holds the current text. {}",
                why.join(" ")
            )));
        }
        let blockers = self.skill_blockers(repo, &missing);
        if !blockers.is_empty() {
            return Err(EngineError::Invalid(format!("the phase \"{phase}\" cannot run: {}", blockers.join(" "))));
        }
        let mut out = String::from("How to do this work. Follow these skills as written:\n");
        for name in names {
            let skill = match kept.get(name) {
                Some(s) => s.clone(),
                None => self.read_skill(repo, name).unwrap_or_default(),
            };
            out.push_str(&format!("\n## Skill: {name}\n\n{}\n", skill.content.trim()));
            if !skill.files.is_empty() {
                let root = repo.trim_end_matches('/');
                let listed: Vec<String> = skill.files.iter().map(|f| format!("{root}/{SKILLS_DIR}/{name}/{f}")).collect();
                out.push_str(&format!("\nFiles of the skill \"{name}\", readable when it refers to them: {}\n", listed.join(", ")));
            }
        }
        Ok(out)
    }

    /// The folder names under the Project's skills folder; none when it cannot be read.
    pub(crate) fn project_skill_names(&self, repo: &str) -> Vec<String> {
        self.ports.repo.list_dirs(repo, SKILLS_DIR).unwrap_or_default()
    }

    /// The folder of a skill on this machine, for opening it in the person's own editor.
    pub fn skill_folder(&self, repo: &str, name: &str) -> Result<String, EngineError> {
        if !valid_name(name) {
            return Err(bad_name(name));
        }
        if !self.ports.repo.exists(repo, &format!("{SKILLS_DIR}/{name}"))? {
            return Err(EngineError::Invalid(format!("this Project has no skill \"{name}\". Fix: pick one from the Skills page.")));
        }
        Ok(format!("{}/{SKILLS_DIR}/{name}", repo.trim_end_matches('/')))
    }

    pub(crate) fn save_skill(&self, repo: &str, name: &str, text: &str, previous: Option<String>) -> Result<Vec<Event>, EngineError> {
        if !valid_name(name) {
            return Err(bad_name(name));
        }
        let path = path_of(name);
        let current = self.ports.repo.read(repo, &path)?;
        match &previous {
            None if self.ports.repo.exists(repo, &format!("{SKILLS_DIR}/{name}"))? => {
                return Err(EngineError::Invalid(format!(
                    "a skill named \"{name}\" already exists in this Project. Fix: choose another name, or edit that one; nothing was changed."
                )));
            }
            Some(p) if current.as_ref() != Some(p) => {
                return Err(EngineError::Invalid(format!(
                    "the skill \"{name}\" changed on disk since you opened it. Fix: reload it, then make your edit again."
                )));
            }
            _ => {}
        }
        let refused: Vec<String> = problems_of(text).into_iter().filter(|p| p.contains("credential") || p.contains("empty")).collect();
        if !refused.is_empty() {
            return Err(EngineError::Invalid(format!("the skill \"{name}\" was not saved: {}", refused.join(" "))));
        }
        self.ports.repo.write(repo, &path, text)?;
        Ok(vec![Event::SkillSaved { repo: repo.to_string(), name: name.to_string() }])
    }

    /// Write a Template's skills into the Project. A name the Project already has is kept as it
    /// is and reported; nothing existing is overwritten or merged.
    pub(crate) fn add_template_skills(&self, repo: &str, template: &str) -> Result<Vec<Event>, EngineError> {
        let t = crate::templates::ALL
            .iter()
            .find(|t| t.id == template)
            .ok_or_else(|| EngineError::Invalid(format!("there is no template \"{template}\".")))?;
        let (mut added, mut clashes) = (vec![], vec![]);
        for skill in t.skills {
            if self.ports.repo.exists(repo, &format!("{SKILLS_DIR}/{}", skill.name))? {
                clashes.push(skill.name.to_string());
                continue;
            }
            for (file, text) in skill.files {
                self.ports.repo.write(repo, &format!("{SKILLS_DIR}/{}/{file}", skill.name), text)?;
            }
            added.push(skill.name.to_string());
        }
        let mut events: Vec<Event> = added.iter().map(|name| Event::SkillSaved { repo: repo.to_string(), name: name.clone() }).collect();
        events.push(Event::TemplateSkillsAdded { repo: repo.to_string(), template: template.to_string(), added, clashes });
        Ok(events)
    }

    pub(crate) fn delete_skill(&self, repo: &str, name: &str, even_if_used: bool) -> Result<Vec<Event>, EngineError> {
        if !valid_name(name) {
            return Err(bad_name(name));
        }
        let dir = format!("{SKILLS_DIR}/{name}");
        if !self.ports.repo.exists(repo, &dir)? {
            return Err(EngineError::Invalid(format!("this Project has no skill \"{name}\". Fix: reload the Skills page.")));
        }
        let users: Vec<String> = self.skill_usage(repo).into_iter().filter(|(s, _)| s == name).map(|(_, p)| p).collect();
        if !users.is_empty() && !even_if_used {
            return Err(EngineError::Invalid(format!(
                "the skill \"{name}\" is used by {}. Fix: change those phases first, or delete it anyway; nothing was changed.",
                users.join(", ")
            )));
        }
        self.ports.repo.remove_dir(repo, &dir)?;
        Ok(vec![Event::SkillDeleted { repo: repo.to_string(), name: name.to_string() }])
    }
}
