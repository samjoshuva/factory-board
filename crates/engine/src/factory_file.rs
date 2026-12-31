//! The Factory file, `.factory/factory.toml` in a Factory's home: its name and description, its
//! Codebases (folder, optional repo, what each owns), its Source, the Orchestrator's permissions
//! and the default Blueprint. Reading says what is wrong in plain words, with the line; writing
//! renders the same file. Blueprints and Orchestrator instructions sit beside it in `.factory/`.
//! The Codebase file (`factory.toml` in a Codebase) is a different file (`docs/adr/0016`).

use serde::{Deserialize, Serialize};

use crate::config::AutopilotSection;
use crate::SourceChoice;

/// Where the Factory file is, relative to the home.
pub const FACTORY_FILE: &str = ".factory/factory.toml";
/// Where the Blueprints file is, relative to the home. The old place (`blueprint.toml` at the root) is still read.
pub const FACTORY_BLUEPRINT_FILE: &str = ".factory/blueprint.toml";
/// Where Orchestrator instructions are. The old place (`.claude/orchestrator`) is still read.
pub const FACTORY_INSTRUCTIONS_DIR: &str = ".factory/orchestrator";

/// One Codebase as the Factory file lists it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct FactoryCodebase {
    pub name: String,
    pub folder: String,
    /// `owner/name` on GitHub, when it has one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub repo: Option<String>,
    /// One sentence on what it owns.
    #[serde(default)]
    pub owns: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct FactoryFile {
    pub name: String,
    #[serde(default)]
    pub description: String,
    /// The Blueprint a new Card starts in. Unset: the first.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub default_blueprint: Option<String>,
    /// A repo that holds only issues, read beside each Codebase's repo by the GitHub issues Source.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub issues_repo: Option<String>,
    #[serde(default, rename = "codebase")]
    pub codebases: Vec<FactoryCodebase>,
    /// No longer used: every part of a bigger piece of work is reviewed on its own. Read so that
    /// a file that has it still opens, and left out when the file is written again.
    #[serde(default, skip_serializing)]
    pub review_children: bool,
    /// Unset: the board's own choice stays.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub source: Option<SourceChoice>,
    /// What the Orchestrator may do. Unset: the Codebase file says, as before Factory files.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub orchestrator: Option<AutopilotSection>,
}

/// Read the text. Every problem found names its line when it has one.
pub fn parse(text: &str) -> Result<FactoryFile, String> {
    let text = &*crate::schema::without_extensions(text);
    let file: FactoryFile = toml::from_str(text).map_err(|e| {
        let line = e.span().map(|s| text[..s.start.min(text.len())].matches('\n').count() + 1);
        let at = line.map(|l| format!("line {l}: ")).unwrap_or_default();
        let key = line
            .and_then(|l| text.lines().nth(l - 1))
            .and_then(|l| l.split('=').next())
            .map(|k| k.trim().to_string())
            .filter(|k| !k.is_empty() && !k.starts_with('[') && !k.starts_with('#'));
        let key = key.map(|k| format!(" (setting `{k}`)")).unwrap_or_default();
        format!(
            "{FACTORY_FILE}, {at}{}{key}. Fix: check the spelling and type of this entry; the Factory file holds name, description, default_blueprint, issues_repo, [[codebase]], [source] and [orchestrator].",
            e.message().trim_end_matches('.')
        )
    })?;
    let problems = problems(&file, text);
    if problems.is_empty() {
        Ok(file)
    } else {
        Err(problems.join("\n"))
    }
}

/// What is wrong with a file's values, in words, each with its line when it can be found.
pub fn problems(file: &FactoryFile, text: &str) -> Vec<String> {
    let line_of = |needle: &str| {
        text.lines().position(|l| l.contains(needle)).map(|i| format!("line {}: ", i + 1)).unwrap_or_default()
    };
    let mut out = vec![];
    if file.name.trim().is_empty() {
        out.push(format!("{FACTORY_FILE}, {}the Factory's name is empty. Fix: give it a name after its scope of work, for example \"Issue tracker factory\".", line_of("name")));
    }
    let mut seen = std::collections::BTreeSet::new();
    let entry_lines: Vec<usize> =
        text.lines().enumerate().filter(|(_, l)| l.trim() == "[[codebase]]").map(|(i, _)| i + 1).collect();
    for (n, c) in file.codebases.iter().enumerate() {
        if c.name.trim().is_empty() || c.folder.trim().is_empty() {
            let at = entry_lines.get(n).map(|l| format!("line {l}: ")).unwrap_or_default();
            out.push(format!("{FACTORY_FILE}, {at}a [[codebase]] needs a name and a folder. Fix: fill both in or remove the entry."));
        } else if !seen.insert(c.name.trim().to_string()) {
            out.push(format!(
                "{FACTORY_FILE}, {}two Codebases are called \"{}\". Fix: give each its own name.",
                line_of(&format!("\"{}\"", c.name)),
                c.name
            ));
        }
    }
    out
}

/// The file as text. The same checks as reading, so nothing is written that could not be read back.
pub fn render(file: &FactoryFile) -> Result<String, String> {
    let text = toml::to_string_pretty(file).map_err(|e| format!("the Factory file could not be written: {e}"))?;
    parse(&text)?;
    Ok(text)
}

impl crate::Engine {
    /// Set where the Factory's files are. Not saved with the board: `Factories` says it when it
    /// opens the Factory. Unset, a Codebase's folder stands in, so an old board keeps working.
    pub(crate) fn set_factory_home(&mut self, home: Option<String>) {
        self.factory_home = home;
    }

    fn home_for<'a>(&'a self, repo: &'a str) -> &'a str {
        self.factory_home.as_deref().unwrap_or(repo)
    }

    /// The Factory file in the home, or none when there is not one. A bad file is an error.
    pub(crate) fn read_factory_file(&self, repo: &str) -> Result<Option<FactoryFile>, crate::EngineError> {
        match self.ports.repo.read(self.home_for(repo), FACTORY_FILE)? {
            Some(text) => parse(&text).map(Some).map_err(crate::EngineError::Invalid),
            None => Ok(None),
        }
    }

    /// What the Orchestrator may do: the Factory file's word where it gives one, else the
    /// Codebase file's (a board made before Factory files). A Factory file that cannot be read
    /// gives nothing: the Orchestrator does nothing on its own until it is mended.
    pub(crate) fn orchestrator_permissions(&self, repo: &str) -> AutopilotSection {
        match self.read_factory_file(repo) {
            Ok(Some(FactoryFile { orchestrator: Some(own), .. })) => own,
            Ok(_) => self.project_config(repo).map(|c| c.autopilot).unwrap_or_default(),
            Err(_) => AutopilotSection::default(),
        }
    }

    /// The Blueprints file as it is now: the Factory's own (`.factory/blueprint.toml`), else the
    /// old place at the root.
    pub(crate) fn read_blueprint_text(&self, repo: &str) -> Result<Option<String>, crate::EngineError> {
        match self.ports.repo.read(self.home_for(repo), FACTORY_BLUEPRINT_FILE)? {
            Some(t) => return Ok(Some(t)),
            None => {}
        }
        if let Some(t) = self.ports.repo.read(repo, crate::blueprint::BLUEPRINT_FILE)? {
            return Ok(Some(t));
        }
        // The name the file had before Blueprints were called that: said, never passed over.
        let home = self.home_for(repo);
        for old in [".factory/workflow.toml", "workflow.toml"] {
            if self.ports.repo.exists(home, old)? {
                return Err(crate::EngineError::Invalid(format!("{old}: {}", crate::blueprint::OLD_FORMAT)));
            }
        }
        Ok(None)
    }

    /// Where a change to the Blueprints file goes: where it is now, else `.factory/` once the
    /// Factory has a file of its own, else the old place.
    pub(crate) fn blueprint_path(&self, repo: &str) -> &'static str {
        let home = self.home_for(repo);
        let there = |p: &str| self.ports.repo.exists(home, p).unwrap_or(false);
        if there(FACTORY_BLUEPRINT_FILE) || (!there(crate::blueprint::BLUEPRINT_FILE) && there(FACTORY_FILE)) {
            FACTORY_BLUEPRINT_FILE
        } else {
            crate::blueprint::BLUEPRINT_FILE
        }
    }

    /// The Orchestrator instructions of a Blueprint: `.factory/orchestrator/`, else the old folder.
    pub(crate) fn read_instructions_text(&self, repo: &str, blueprint: &str) -> Result<Option<String>, crate::EngineError> {
        let name = crate::orchestrator::instructions::file_name(blueprint);
        match self.ports.repo.read(self.home_for(repo), &format!("{FACTORY_INSTRUCTIONS_DIR}/{name}"))? {
            Some(t) => Ok(Some(t)),
            None => self.ports.repo.read(repo, &crate::orchestrator::instructions::path_for(blueprint)),
        }
    }

    /// Where a change to a Blueprint's instructions goes; the same rule as [`Self::blueprint_path`].
    pub(crate) fn instructions_path(&self, repo: &str, blueprint: &str) -> String {
        let name = crate::orchestrator::instructions::file_name(blueprint);
        let new = format!("{FACTORY_INSTRUCTIONS_DIR}/{name}");
        let old = crate::orchestrator::instructions::path_for(blueprint);
        let home = self.home_for(repo);
        let there = |p: &str| self.ports.repo.exists(home, p).unwrap_or(false);
        if there(&new) || (!there(&old) && there(FACTORY_FILE)) {
            new
        } else {
            old
        }
    }
}
