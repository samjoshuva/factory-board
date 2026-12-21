//! Feedback about Factory itself, filed as an issue on its public repo as the person who wrote it.
//! Nothing is sent until they press Send; the text is shown to them first. Any key-shaped word is
//! removed before it leaves, and no card, path, token or board content is added.

use serde::{Deserialize, Serialize};

use crate::ports::GitHub;
use crate::EngineError;

/// Where feedback about Factory goes.
pub const FEEDBACK_REPO: &str = "samjoshuva/factory-board";
const MIN: usize = 10;
const MAX: usize = 2000;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FeedbackKind {
    Bug,
    Idea,
    Other,
}

impl FeedbackKind {
    fn name(self) -> &'static str {
        match self {
            Self::Bug => "Bug",
            Self::Idea => "Idea",
            Self::Other => "Feedback",
        }
    }
}

/// The issue that would be filed.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FeedbackIssue {
    pub repo: String,
    pub title: String,
    pub body: String,
}

/// What would be filed, so the person sees it before it goes.
pub fn compose(kind: FeedbackKind, message: &str, version: &str) -> Result<FeedbackIssue, EngineError> {
    let message = message.trim();
    let length = message.chars().count();
    if length < MIN {
        return Err(EngineError::Invalid(format!("say a little more: at least {MIN} characters. Fix: describe what you saw or want.")));
    }
    if length > MAX {
        return Err(EngineError::Invalid(format!("that is too long: {MAX} characters at most ({length} now). Fix: shorten it.")));
    }
    let message = remove_keys(message);
    let first = message.lines().find(|l| !l.trim().is_empty()).unwrap_or_default().trim();
    let headline: String = first.chars().take(60).collect();
    let version: String = version.chars().filter(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '+')).take(40).collect();
    let mut body = format!("{message}\n\n---\nFiled from Factory");
    if !version.is_empty() {
        body.push_str(&format!(" {version}"));
    }
    body.push('.');
    Ok(FeedbackIssue { repo: FEEDBACK_REPO.into(), title: format!("[{}] {headline}", kind.name()), body })
}

/// Words that look like a key or token, shown as removed. Feedback never needs one.
fn remove_keys(text: &str) -> String {
    const PREFIXES: [&str; 8] = ["sk-", "ghp_", "gho_", "ghs_", "ghu_", "github_pat_", "xoxb-", "dpw_mcp_"];
    text.split_inclusive(char::is_whitespace)
        .map(|part| {
            let word = part.trim_end();
            let key = (word.len() >= 20 && PREFIXES.iter().any(|p| word.starts_with(p)))
                || (word.len() == 20 && word.starts_with("AKIA") && word.chars().all(|c| c.is_ascii_uppercase() || c.is_ascii_digit()))
                || word.starts_with("Bearer-")
                || word.contains("-----BEGIN");
            if key { format!("[removed]{}", &part[word.len()..]) } else { part.to_string() }
        })
        .collect()
}

/// File it. Returns the issue's address. `github` acts as the person: their OAuth sign-in or `gh` login.
/// The engine is not involved, so nothing is held while GitHub answers.
pub fn file(github: &dyn GitHub, kind: FeedbackKind, message: &str, version: &str) -> Result<String, EngineError> {
    let issue = compose(kind, message, version)?;
    let repo = github.for_repo(&issue.repo)?;
    let number = repo.create_issue(&issue.title)?;
    // The issue exists now; a body that does not land is said, not hidden.
    repo.set_body(number, &issue.body).map_err(|e| {
        EngineError::GitHub(format!("The issue was filed (#{number}) but its text could not be added: {e}. Open https://github.com/{}/issues/{number} to add it.", issue.repo))
    })?;
    Ok(format!("https://github.com/{}/issues/{number}", issue.repo))
}
