//! The repo picker's read model: a GitHub repo plus whether the board can work in it.

use serde::Serialize;

use crate::ports::{GitHub, RepoPermission, RepoSummary};
use crate::EngineError;

/// The repos the founder can pick, each marked connectable or not. Read-only.
pub fn repo_choices(github: &dyn GitHub, query: Option<&str>) -> Result<Vec<RepoChoice>, EngineError> {
    Ok(github.list_repos(query)?.into_iter().map(RepoChoice::from_summary).collect())
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct RepoChoice {
    #[serde(flatten)]
    pub repo: RepoSummary,
    pub connectable: bool,
    /// Plain words, set when `connectable` is false.
    pub reason: Option<String>,
}

impl RepoChoice {
    fn from_summary(repo: RepoSummary) -> Self {
        let reason = if repo.archived {
            Some("This repo is archived on GitHub, so nothing can be pushed to it.".to_string())
        } else if repo.permission == RepoPermission::Pull {
            Some(
                "You only have read access to this repo. The board pushes branches and opens pull requests as you, so it needs write access."
                    .to_string(),
            )
        } else {
            None
        };
        Self { connectable: reason.is_none(), reason, repo }
    }
}
