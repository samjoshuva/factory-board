//! A Blueprint was called a Workflow. Files written then still work: `workflow.toml` is read and
//! written where `blueprint.toml` is not there, and its `[workflows.*]` tables are read as
//! `[blueprints.*]`. The file keeps its name; its tables take the new one when it is next written.

use std::sync::Arc;

use crate::ports::RepoFiles;
use crate::EngineError;

pub const OLD_BLUEPRINT_FILE: &str = "workflow.toml";
pub const OLD_FACTORY_BLUEPRINT_FILE: &str = ".factory/workflow.toml";

/// The old path of a Blueprints file, when `path` is the new one.
fn old(path: &str) -> Option<&'static str> {
    match path {
        crate::blueprint::BLUEPRINT_FILE => Some(OLD_BLUEPRINT_FILE),
        crate::factory_file::FACTORY_BLUEPRINT_FILE => Some(OLD_FACTORY_BLUEPRINT_FILE),
        _ => None,
    }
}

fn holds_blueprints(path: &str) -> bool {
    old(path).is_some() || path == OLD_BLUEPRINT_FILE || path == OLD_FACTORY_BLUEPRINT_FILE
}

/// The text with old table headers renamed. Comments and everything else are left as they are.
pub(crate) fn upgrade(text: &str) -> String {
    text.split('\n')
        .map(|line| {
            let head = line.trim_start();
            for brackets in ["[[", "["] {
                if let Some(rest) = head.strip_prefix(brackets).and_then(|r| r.strip_prefix("workflows.")) {
                    return format!("{}{brackets}blueprints.{rest}", &line[..line.len() - head.len()]);
                }
            }
            line.to_string()
        })
        .collect::<Vec<_>>()
        .join("\n")
}

/// Project files, with a Blueprints file under its old name still found.
pub(crate) struct OldNames(pub Arc<dyn RepoFiles>);

impl OldNames {
    fn at<'a>(&self, repo: &str, path: &'a str) -> Result<&'a str, EngineError> {
        match old(path) {
            Some(before) if !self.0.exists(repo, path)? && self.0.exists(repo, before)? => Ok(before),
            _ => Ok(path),
        }
    }
}

impl RepoFiles for OldNames {
    fn exists(&self, repo: &str, path: &str) -> Result<bool, EngineError> {
        self.0.exists(repo, self.at(repo, path)?)
    }
    fn read(&self, repo: &str, path: &str) -> Result<Option<String>, EngineError> {
        let text = self.0.read(repo, self.at(repo, path)?)?;
        Ok(if holds_blueprints(path) { text.map(|t| upgrade(&t)) } else { text })
    }
    fn list(&self, repo: &str, dir: &str) -> Result<Vec<String>, EngineError> {
        self.0.list(repo, dir)
    }
    fn write(&self, repo: &str, path: &str, text: &str) -> Result<(), EngineError> {
        self.0.write(repo, self.at(repo, path)?, text)
    }
    fn list_dirs(&self, repo: &str, dir: &str) -> Result<Vec<String>, EngineError> {
        self.0.list_dirs(repo, dir)
    }
    fn remove_dir(&self, repo: &str, path: &str) -> Result<(), EngineError> {
        self.0.remove_dir(repo, path)
    }
}
