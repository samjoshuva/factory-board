//! Where a Factory's files are, for a draft of them: which file of the draft goes in which folder,
//! what is on disk there now, and what stops a draft being used. A draft is keyed by short paths
//! (`blueprint.toml`, `project.toml` or `codebase/<name>/project.toml` when there are several
//! Codebases, `.claude/...`), and only [`Place`] knows the folders behind them.

use std::sync::Arc;

use crate::blueprint::{self, BlueprintFile, BLUEPRINT_FILE};
use crate::factory_file::{FACTORY_BLUEPRINT_FILE, FACTORY_FILE};
use crate::ports::{RepoFiles, Worktrees};
use crate::{config, rubrics, skills, Codebase, EngineError};

use super::SetupFiles;

const CODEBASE_DIR: &str = "codebase";

/// Enough to judge a draft without holding the engine.
#[derive(Clone)]
pub(crate) struct Place {
    /// The folder that holds `.factory/`.
    pub home: String,
    /// Never empty.
    pub codebases: Vec<Codebase>,
    pub disk: Arc<dyn RepoFiles>,
    pub worktrees: Arc<dyn Worktrees>,
    /// The Factory is being made: its Blueprint goes to `.factory/`, and a skill or a Codebase file
    /// a Codebase already has is the person's.
    pub new: bool,
    /// Whether a Codebase file that exists may be drafted again: only once a change is asked for.
    pub may_change: bool,
}

/// One file as it would be written.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Write {
    pub folder: String,
    pub path: String,
    pub text: String,
}

impl Write {
    /// How the file is named beside others of the same path in other folders.
    pub fn at(&self) -> String {
        format!("{}/{}", self.folder, self.path)
    }
}

/// The Place's files with a draft's laid over them.
pub(crate) struct Overlay<'a> {
    place: &'a Place,
    files: &'a SetupFiles,
}

impl Overlay<'_> {
    fn under(&self, dir: &str) -> Vec<&str> {
        let prefix = format!("{dir}/");
        self.files.keys().filter_map(|k| k.strip_prefix(&prefix)).collect()
    }

    fn listed(&self, dir: &str, of: impl Fn(&dyn RepoFiles, &str, &str) -> Result<Vec<String>, EngineError>, mine: Vec<String>) -> Result<Vec<String>, EngineError> {
        let mut out = mine;
        for (folder, path) in self.place.routes(dir) {
            out.extend(of(self.place.disk.as_ref(), &folder, &path)?);
        }
        out.sort();
        out.dedup();
        Ok(out)
    }
}

/// Reads as a project's folder does, whichever `repo` is named: the callers that read a project
/// read a draft the same way.
impl RepoFiles for Overlay<'_> {
    fn exists(&self, _: &str, path: &str) -> Result<bool, EngineError> {
        let key = self.place.key_of(path);
        Ok(self.files.contains_key(&key) || !self.under(&key).is_empty() || self.place.on_disk(&key)?)
    }
    fn read(&self, _: &str, path: &str) -> Result<Option<String>, EngineError> {
        let key = self.place.key_of(path);
        match self.files.get(&key) {
            Some(text) => Ok(Some(text.clone())),
            None => self.place.now(&key),
        }
    }
    fn list(&self, _: &str, dir: &str) -> Result<Vec<String>, EngineError> {
        let mine = self.under(dir).into_iter().filter(|f| !f.contains('/')).map(String::from).collect();
        self.listed(dir, |d, folder, path| d.list(folder, path), mine)
    }
    fn list_dirs(&self, _: &str, dir: &str) -> Result<Vec<String>, EngineError> {
        let mine = self.under(dir).into_iter().filter_map(|f| f.split_once('/')).map(|(d, _)| d.to_string()).collect();
        self.listed(dir, |d, folder, path| d.list_dirs(folder, path), mine)
    }
    fn write(&self, _: &str, path: &str, _: &str) -> Result<(), EngineError> {
        Err(EngineError::Invalid(format!("{path} is part of a draft. Fix: accept the setup first.")))
    }
    fn remove_dir(&self, _: &str, path: &str) -> Result<(), EngineError> {
        self.write("", path, "")
    }
}

fn codebase_of(path: &str) -> Option<&str> {
    path.strip_prefix(CODEBASE_DIR)?.strip_prefix('/')?.strip_suffix(config::CONFIG_FILE)?.strip_suffix('/')
}

/// The skill a path belongs to, when it is a file in a skill's folder.
fn skill_of(path: &str) -> Option<&str> {
    let (name, file) = path.strip_prefix(skills::SKILLS_DIR)?.strip_prefix('/')?.split_once('/')?;
    let plain = !file.is_empty() && !file.contains(['/', '\\', '\0']) && !file.starts_with('.');
    (skills::valid_name(name) && plain).then_some(name)
}

impl Place {
    pub fn several(&self) -> bool {
        self.codebases.len() > 1
    }

    pub fn first(&self) -> &Codebase {
        &self.codebases[0]
    }

    /// The Codebase file in use, by its name in the Codebase's folder.
    fn config_path(&self, folder: &str) -> &'static str {
        config::path_of(self.disk.as_ref(), folder).unwrap_or(config::CONFIG_FILE)
    }

    /// A Codebase's file as the draft names it.
    pub fn config_key(&self, c: &Codebase) -> String {
        if self.several() {
            format!("{CODEBASE_DIR}/{}/{}", c.name, config::CONFIG_FILE)
        } else {
            self.config_path(&c.folder).to_string()
        }
    }

    /// Whatever a file of the draft was called, the draft's own name for it.
    pub fn key_of(&self, path: &str) -> String {
        if path == FACTORY_BLUEPRINT_FILE {
            BLUEPRINT_FILE.into()
        } else if config::is_file(path) || (!self.several() && codebase_of(path) == Some(self.first().name.as_str())) {
            self.config_key(self.first())
        } else {
            path.into()
        }
    }

    /// The Blueprint file's folder and path: where it is, else `.factory/` for a Factory that has a
    /// file of its own, else the old place at the root.
    fn blueprint_at(&self) -> (String, String) {
        let home = |p: &str| self.disk.exists(&self.home, p).unwrap_or(false);
        let root = self.disk.exists(&self.first().folder, BLUEPRINT_FILE).unwrap_or(false);
        if self.new || home(FACTORY_BLUEPRINT_FILE) || (!root && home(FACTORY_FILE)) {
            (self.home.clone(), FACTORY_BLUEPRINT_FILE.into())
        } else {
            (self.first().folder.clone(), BLUEPRINT_FILE.into())
        }
    }

    /// The Blueprint file by the path an agent and a person know it by.
    pub fn blueprint_path(&self) -> String {
        self.blueprint_at().1
    }

    /// Where a file of the draft is or may be, in the order to look.
    fn routes(&self, key: &str) -> Vec<(String, String)> {
        if key == BLUEPRINT_FILE {
            let at = self.blueprint_at();
            // A new Factory made over a project with a Blueprint at its root starts from that one.
            let root = (self.first().folder.clone(), BLUEPRINT_FILE.to_string());
            return if at == root { vec![at] } else { vec![at, root] };
        }
        if let Some(c) = self.codebases.iter().find(|c| self.config_key(c) == key) {
            return vec![(c.folder.clone(), self.config_path(&c.folder).into())];
        }
        if codebase_of(key).is_some() {
            return vec![];
        }
        self.codebases.iter().map(|c| (c.folder.clone(), key.to_string())).collect()
    }

    fn on_disk(&self, key: &str) -> Result<bool, EngineError> {
        for (folder, path) in self.routes(key) {
            if self.disk.exists(&folder, &path)? {
                return Ok(true);
            }
        }
        Ok(false)
    }

    fn now(&self, key: &str) -> Result<Option<String>, EngineError> {
        for (folder, path) in self.routes(key) {
            if let Some(text) = self.disk.read(&folder, &path)? {
                return Ok(Some(text));
            }
        }
        Ok(None)
    }

    /// Every file the draft writes, in every folder it goes to: the Blueprint in the home, a
    /// Codebase file in its Codebase, a skill or a rubric in each Codebase. What already holds
    /// exactly that is left out.
    pub fn writes(&self, files: &SetupFiles) -> Vec<Write> {
        let mut out = vec![];
        for (key, text) in files {
            let targets = if key == BLUEPRINT_FILE { vec![self.blueprint_at()] } else { self.routes(key) };
            for (folder, path) in targets {
                let theirs = self.new
                    && skill_of(&path).is_some_and(|s| self.disk.exists(&folder, &format!("{}/{s}", skills::SKILLS_DIR)).unwrap_or(false));
                let same = self.disk.read(&folder, &path).ok().flatten().is_some_and(|now| now.trim_end() == text.trim_end());
                if !theirs && !same {
                    out.push(Write { folder, path, text: text.clone() });
                }
            }
        }
        out
    }

    /// A file by the name a person reads it by.
    pub fn shown(&self, w: &Write) -> String {
        match self.codebases.iter().find(|c| c.folder == w.folder) {
            Some(c) if self.several() && w.path != self.blueprint_path() => format!("{}/{}", c.name, w.path),
            _ => w.path.clone(),
        }
    }

    pub fn over<'a>(&'a self, files: &'a SetupFiles) -> Overlay<'a> {
        Overlay { place: self, files }
    }

    pub fn read(&self, files: &SetupFiles, path: &str) -> Option<String> {
        self.over(files).read("", path).ok().flatten()
    }

    pub fn blueprints(&self, files: &SetupFiles) -> Option<BlueprintFile> {
        blueprint::read(&self.read(files, BLUEPRINT_FILE)?).ok().map(|(file, _)| file)
    }

    /// The answer as the draft keeps it: the skills a step names that ship with the board are
    /// added, skills no step names are left out, as is every file that changes nothing.
    pub fn settle(&self, files: SetupFiles) -> SetupFiles {
        let mut files: SetupFiles = files.into_iter().map(|(p, t)| (self.key_of(&p), t)).collect();
        if let Some(file) = self.blueprints(&files) {
            let named: Vec<String> = file.blueprints.values().flat_map(|w| &w.steps).flat_map(|s| s.skills.clone()).collect();
            files.retain(|path, _| skill_of(path).is_none_or(|s| named.iter().any(|n| n == s)));
            for skill in crate::templates::ALL.iter().flat_map(|t| t.skills).filter(|s| named.iter().any(|n| n == s.name)) {
                let dir = format!("{}/{}", skills::SKILLS_DIR, skill.name);
                let there = |c: &Codebase| self.disk.exists(&c.folder, &dir).unwrap_or(true);
                if self.over(&files).under(&dir).is_empty() && !self.codebases.iter().all(there) {
                    files.extend(skill.files.iter().map(|(f, text)| (format!("{dir}/{f}"), text.to_string())));
                }
            }
        }
        if !self.may_change {
            let theirs: Vec<String> = self.codebases.iter().map(|c| self.config_key(c)).filter(|k| self.on_disk(k).unwrap_or(false)).collect();
            files.retain(|path, _| !theirs.contains(path));
        }
        // What is a problem stays, to be said.
        files.retain(|path, text| self.routes(path).is_empty() || !self.writes(&SetupFiles::from([(path.clone(), text.clone())])).is_empty());
        files
    }

    /// Everything that stops the draft being used.
    pub fn problems(&self, files: &SetupFiles) -> Vec<String> {
        let mut out = vec![];
        let configs: Vec<String> = self.codebases.iter().map(|c| self.config_key(c)).collect();
        let names: Vec<&str> = self.codebases.iter().map(|c| c.name.as_str()).collect();
        for (path, text) in files {
            if rubrics::RubricKind::of_path(path).is_some() {
                out.extend(rubrics::problems_of(path, text));
            } else if path != BLUEPRINT_FILE && !configs.contains(path) && skill_of(path).is_none() {
                out.push(match codebase_of(path) {
                    Some(_) => format!("\"{path}\" is for a Codebase this Factory does not have. Fix: use one of {}.", names.join(", ")),
                    None => format!(
                        "a setup may not write \"{path}\". Fix: it holds {}, {}, .claude/skills/<name>/<file> and .claude/rubrics/<reviewer|retro>.md.",
                        self.blueprint_path(),
                        if self.several() { "codebase/<name>/project.toml" } else { config::CONFIG_FILE }
                    ),
                });
            }
            out.extend(skills::credential_problems(text).into_iter().map(|p| format!("{path}: {p}")));
        }
        for (c, key) in self.codebases.iter().zip(&configs) {
            let Some(text) = self.read(files, key) else {
                if c.git {
                    out.push(format!("Codebase \"{}\" is a Git project and needs a project.toml. Fix: write {key}.", c.name));
                }
                continue;
            };
            match config::parse(&text) {
                Ok(settings) if c.git => {
                    let base = settings.repo.base_branch;
                    let there = self.worktrees.branches(&c.folder).unwrap_or_default();
                    if !there.is_empty() && !there.contains(&base) {
                        let main = self.worktrees.main_branch(&c.folder).ok().flatten().unwrap_or_else(|| there[0].clone());
                        out.push(format!("{key}: there is no branch \"{base}\" here, so no work could start. Fix: set base_branch to \"{main}\"."));
                    }
                }
                Ok(_) => {}
                Err(problems) => out.extend(problems.iter().map(|p| format!("{key}, {p}"))),
            }
        }
        self.blueprint_problems(files, &mut out);
        out.dedup();
        out
    }

    /// What is wrong with the Blueprint and the skills its steps name.
    fn blueprint_problems(&self, files: &SetupFiles, out: &mut Vec<String>) {
        let text = self.read(files, BLUEPRINT_FILE).unwrap_or_else(|| blueprint::DEFAULT_BLUEPRINT.into());
        let file = match blueprint::read(&text) {
            Ok((file, problems)) => {
                out.extend(problems);
                file
            }
            Err(problems) => return out.extend(problems.into_iter().map(|p| format!("{BLUEPRINT_FILE}, {p}"))),
        };
        let over = self.over(files);
        for (name, w) in &file.blueprints {
            for step in &w.steps {
                let blockers = skills::blockers(&over, "", &step.skills);
                out.extend(blockers.iter().map(|p| format!("blueprint \"{name}\", step \"{}\": {p}", step.name)));
            }
            if w.pull_request() && !self.codebases.iter().any(|c| c.git) {
                out.push(format!("blueprint \"{name}\", deliver: this folder has no Git, so there is no pull request. Fix: write deliver = \"folder\"."));
            }
        }
    }
}
