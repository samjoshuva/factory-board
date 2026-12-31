//! Who the board acts as on GitHub: the `gh` CLI's own login. The board holds no GitHub token.

use serde::{Deserialize, Serialize};

use crate::ports::GitHub;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AuthVia {
    GhCli,
    SignedOut,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct GithubAuthStatus {
    pub via: AuthVia,
    pub login: Option<String>,
    /// One plain line for a chip or tooltip, such as "Signed in as @octocat via the gh CLI".
    pub summary: String,
}

/// Asks `gh`, so call it without holding the engine.
pub fn status(github: &dyn GitHub) -> GithubAuthStatus {
    match github.cli_login() {
        Some(login) => GithubAuthStatus { via: AuthVia::GhCli, summary: format!("Signed in as @{login} via the gh CLI"), login: Some(login) },
        None => GithubAuthStatus { via: AuthVia::SignedOut, login: None, summary: "Not signed in to GitHub".into() },
    }
}
