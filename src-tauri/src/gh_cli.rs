//! The real GitHub adapter: shells out to the `gh` CLI and `git` as the founder.
//!
//! When the founder has signed in with GitHub (OAuth), the token from the token store is passed
//! as `GH_TOKEN` in the environment of each child this adapter starts, and nowhere else (never
//! on a command line, in a log or in an error). With no token it behaves exactly as it always
//! did: the `gh` CLI's own login. The agent's environment is built elsewhere and never gets it.
//! Tests for sync use the engine's fake GitHub; the unit tests here only cover parsing of `gh`
//! output and how the token is handed to a child.

use std::process::Command;
use std::sync::{Arc, Mutex};

use factory_board_engine::config::MergeMethod;
use factory_board_engine::ports::{
    filter_repos, CiState, GitHub, IssueList, PrComment, PrLook, ReviewState, PrOutcome, PrSpec, PullState, RemoteIssue, RemotePull, RepoPermission, RepoSummary, TokenStore, NOT_SIGNED_IN,
};
use factory_board_engine::{CardId, EngineError, IssueState};
use serde_json::Value;

use crate::file_store::LocalIssues;

pub struct GhCli {
    repo: Mutex<Option<String>>,
    /// Used for new Ideas while no repo is connected.
    local: Arc<LocalIssues>,
    /// Where the founder's OAuth token lives, if they signed in with GitHub.
    tokens: Arc<dyn TokenStore>,
}

/// Point a child process at the founder's OAuth token, when there is one. The token goes in
/// the child's environment only. Without a token the child is left as it was.
fn with_token(mut cmd: Command, token: Option<&str>) -> Command {
    if let Some(t) = token {
        cmd.env("GH_TOKEN", t);
    }
    cmd
}

/// Take a token out of text before it is shown or stored anywhere.
fn redact(text: &str, token: Option<&str>) -> String {
    match token {
        Some(t) if !t.is_empty() => text.replace(t, "***"),
        _ => text.to_string(),
    }
}

impl GhCli {
    pub fn new(local: LocalIssues, tokens: Arc<dyn TokenStore>) -> Self {
        Self { repo: Mutex::new(None), local: Arc::new(local), tokens }
    }

    pub fn token(&self) -> Option<String> {
        self.tokens.get().ok().flatten().map(|t| t.token)
    }

    fn repo(&self) -> Result<String, EngineError> {
        self.repo.lock().unwrap().clone().ok_or_else(|| gh_err("no repo connected"))
    }

    fn run(&self, args: &[&str]) -> Result<std::process::Output, EngineError> {
        with_token(Command::new("gh"), self.token().as_deref()).args(args).output().map_err(|e| {
            if e.kind() == std::io::ErrorKind::NotFound {
                gh_err("the GitHub CLI (`gh`) is not installed. Install it from https://cli.github.com, then run `gh auth login`.")
            } else {
                gh_err(&e.to_string())
            }
        })
    }

    fn ok(&self, args: &[&str]) -> Result<String, EngineError> {
        let out = self.run(args)?;
        if out.status.success() {
            Ok(String::from_utf8_lossy(&out.stdout).into_owned())
        } else {
            Err(gh_err(&redact(String::from_utf8_lossy(&out.stderr).trim(), self.token().as_deref())))
        }
    }
}

impl GhCli {
    /// Run `git` in `folder` as the founder (with the OAuth token as the credential, when there is
    /// one). An error carries git's own words with the token taken out.
    fn git_in(&self, folder: &str, args: &[&str]) -> Result<String, EngineError> {
        let token = self.token();
        let mut cmd = with_token(Command::new("git"), token.as_deref());
        if token.is_some() {
            cmd.args(["-c", "credential.helper=", "-c", "credential.helper=!gh auth git-credential"]);
        }
        let out = cmd.args(["-C", folder]).args(args).output().map_err(|e| gh_err(&format!("could not run git: {e}")))?;
        if out.status.success() {
            Ok(String::from_utf8_lossy(&out.stdout).into_owned())
        } else {
            let why = redact(String::from_utf8_lossy(&out.stderr).trim(), token.as_deref());
            Err(gh_err(&format!("git {} failed: {why}", args.first().copied().unwrap_or(""))))
        }
    }
}

fn gh_err(msg: &str) -> EngineError {
    EngineError::GitHub(msg.to_string())
}

impl GitHub for GhCli {
    /// The `gh` CLI's own login, with any token in this app's environment set aside so the
    /// answer is about `gh`, not about the OAuth token.
    fn cli_login(&self) -> Option<String> {
        let mut cmd = Command::new("gh");
        cmd.env_remove("GH_TOKEN").env_remove("GITHUB_TOKEN");
        let status = cmd.args(["auth", "status"]).output().ok()?;
        if !status.status.success() {
            return None;
        }
        let text = format!("{}{}", String::from_utf8_lossy(&status.stdout), String::from_utf8_lossy(&status.stderr));
        if let Some(login) = parse_cli_login(&text) {
            return Some(login);
        }
        let mut cmd = Command::new("gh");
        cmd.env_remove("GH_TOKEN").env_remove("GITHUB_TOKEN");
        let out = cmd.args(["api", "user", "--jq", ".login"]).output().ok()?;
        let login = String::from_utf8_lossy(&out.stdout).trim().to_string();
        (out.status.success() && !login.is_empty()).then_some(login)
    }

    /// Another repo, with the same login and token. Nothing is asked of GitHub until it is used.
    fn for_repo(&self, repo: &str) -> Result<Arc<dyn GitHub>, EngineError> {
        Ok(Arc::new(GhCli { repo: Mutex::new(Some(repo.to_string())), local: self.local.clone(), tokens: self.tokens.clone() }))
    }

    fn connect(&self, repo: &str) -> Result<(), EngineError> {
        let out = self.run(&["auth", "status"])?;
        if !out.status.success() {
            return Err(gh_err(NOT_SIGNED_IN));
        }
        self.ok(&["repo", "view", repo, "--json", "nameWithOwner"])
            .map_err(|e| gh_err(&format!("cannot open {repo} with your gh login ({e})")))?;
        *self.repo.lock().unwrap() = Some(repo.to_string());
        Ok(())
    }

    fn create_issue(&self, title: &str) -> Result<CardId, EngineError> {
        let Ok(repo) = self.repo() else {
            return self.local.create_issue(title);
        };
        let out = self.ok(&[
            "api", "--method", "POST", &format!("repos/{repo}/issues"), "-f",
            &format!("title={title}"),
        ])?;
        parse_issue_number(&out)
    }

    fn list_issues(&self, etag: Option<&str>) -> Result<IssueList, EngineError> {
        let repo = self.repo()?;
        let url = format!("repos/{repo}/issues?state=all&per_page=100&sort=updated&direction=desc");
        // Newest change first, so the first page's ETag answers for the whole list. The prefix
        // marks an ETag saved after every page was read; an older one is not sent.
        let header = etag.and_then(|e| e.strip_prefix(ALL_PAGES)).map(|e| format!("If-None-Match: {e}"));
        let mut args = vec!["api", "-i"];
        if let Some(h) = &header {
            args.extend(["-H", h]);
        }
        args.push(&url);
        let out = self.run(&args)?;
        let mut text = String::from_utf8_lossy(&out.stdout).into_owned();
        // `gh api` exits non-zero on 304 but still prints the headers.
        if text.starts_with("HTTP/") && text.lines().next().is_some_and(|l| l.contains(" 304")) {
            return Ok(IssueList::NotModified);
        }
        if !out.status.success() {
            return Err(gh_err(String::from_utf8_lossy(&out.stderr).trim()));
        }
        let (mut etag, mut issues, mut pulls, mut counts) = (None, vec![], vec![], std::collections::HashMap::new());
        loop {
            if let IssueList::Modified { etag: tag, issues: found, pulls: found_pulls } = parse_list_response(&text)? {
                etag = etag.or_else(|| tag.map(|t| format!("{ALL_PAGES}{t}")));
                for pull in found_pulls {
                    if !pulls.iter().any(|p: &RemotePull| p.number == pull.number) {
                        pulls.push(pull);
                    }
                }
                // An issue updated while we page can show up twice.
                for issue in found {
                    if !issues.iter().any(|i: &RemoteIssue| i.number == issue.number) {
                        issues.push(issue);
                    }
                }
            }
            counts.extend(blocker_counts(&text));
            let Some(next) = next_page(&text) else { break };
            text = self.ok(&["api", "-i", &next])?;
        }
        // The list only carries a blocker count, so read blockers for issues that have some.
        for issue in issues.iter_mut().filter(|i| counts.get(&i.number).copied().unwrap_or(0) > 0) {
            let url = format!("repos/{repo}/issues/{}/dependencies/blocked_by", issue.number);
            issue.blocked_by = parse_numbers(&self.ok(&["api", &url])?);
        }
        Ok(IssueList::Modified { etag, issues, pulls })
    }

    fn add_sub_issue(&self, parent: CardId, child_id: u64) -> Result<(), EngineError> {
        let repo = self.repo()?;
        self.ok(&[
            "api", "--method", "POST", &format!("repos/{repo}/issues/{parent}/sub_issues"), "-F",
            &format!("sub_issue_id={child_id}"),
        ])
        .map(|_| ())
    }

    fn add_blocked_by(&self, issue: CardId, blocker_id: u64) -> Result<(), EngineError> {
        let repo = self.repo()?;
        self.ok(&[
            "api", "--method", "POST",
            &format!("repos/{repo}/issues/{issue}/dependencies/blocked_by"), "-F",
            &format!("issue_id={blocker_id}"),
        ])
        .map(|_| ())
    }

    fn add_label(&self, issue: CardId, label: &str) -> Result<(), EngineError> {
        let repo = self.repo()?;
        self.ok(&[
            "api", "--method", "POST", &format!("repos/{repo}/issues/{issue}/labels"), "-f",
            &format!("labels[]={label}"),
        ])
        .map(|_| ())
    }

    fn remove_label(&self, issue: CardId, label: &str) -> Result<(), EngineError> {
        let repo = self.repo()?;
        match self.ok(&[
            "api", "--method", "DELETE", &format!("repos/{repo}/issues/{issue}/labels/{label}"),
        ]) {
            // Already gone is fine.
            Err(EngineError::GitHub(m)) if m.contains("404") => Ok(()),
            other => other.map(|_| ()),
        }
    }

    fn set_body(&self, issue: CardId, body: &str) -> Result<(), EngineError> {
        let repo = self.repo()?;
        self.ok(&[
            "api", "--method", "PATCH", &format!("repos/{repo}/issues/{issue}"), "-f",
            &format!("body={body}"),
        ])
        .map(|_| ())
    }

    fn push_branch(&self, worktree: &str, branch: &str) -> Result<(), EngineError> {
        // The board pushes as the founder, never as the agent. With an OAuth token, git asks
        // `gh` for credentials and `gh` answers from `GH_TOKEN`; without one, git uses whatever
        // helper the founder already has.
        let token = self.token();
        let mut cmd = with_token(Command::new("git"), token.as_deref());
        if token.is_some() {
            cmd.args(["-c", "credential.helper=", "-c", "credential.helper=!gh auth git-credential"]);
        }
        let out = cmd
            .args(["-C", worktree, "push", "--set-upstream", "origin", branch])
            .output()
            .map_err(|e| gh_err(&format!("could not run git: {e}")))?;
        if out.status.success() {
            Ok(())
        } else {
            let why = redact(String::from_utf8_lossy(&out.stderr).trim(), token.as_deref());
            Err(gh_err(&format!("could not push {branch}: {why}")))
        }
    }

    fn create_draft_pr(&self, spec: &PrSpec) -> Result<PrOutcome, EngineError> {
        let repo = self.repo()?;
        let work = PrWork::new(spec)?;
        let mut args: Vec<String> = ["pr", "create", "--draft", "--repo", &repo, "--head", &spec.head, "--base", &spec.base, "--title", &spec.title, "--body-file", "body.md"]
            .iter()
            .map(|s| s.to_string())
            .collect();
        args.extend(work.attach_args(spec));
        work.run(&args, spec, self.token().as_deref())
    }

    fn update_pr(&self, number: u64, spec: &PrSpec) -> Result<PrOutcome, EngineError> {
        let repo = self.repo()?;
        let work = PrWork::new(spec)?;
        let mut args: Vec<String> = ["pr", "edit", &number.to_string(), "--repo", &repo, "--body-file", "body.md"]
            .iter()
            .map(|s| s.to_string())
            .collect();
        args.extend(work.attach_args(spec));
        work.run(&args, spec, self.token().as_deref())
    }

    fn merge_pr(&self, number: u64, method: MergeMethod) -> Result<(), EngineError> {
        let repo = self.repo()?;
        let n = number.to_string();
        // The board opens pull requests as drafts and GitHub will not merge a draft. The
        // founder's click is the decision that it is ready; a PR that is already ready is fine.
        self.ok(&["pr", "ready", &n, "--repo", &repo])?;
        // GitHub's own refusal (branch protection, a failing check) is passed up as it came.
        self.ok(&["pr", "merge", &n, "--repo", &repo, &merge_flag(method)]).map(|_| ())
    }

    fn merge_pr_at(&self, number: u64, method: MergeMethod, head: &str) -> Result<(), EngineError> {
        let repo = self.repo()?;
        self.ok(&["pr", "merge", &number.to_string(), "--repo", &repo, &merge_flag(method), "--match-head-commit", head]).map(|_| ())
    }

    fn pr_look(&self, number: u64) -> Result<PrLook, EngineError> {
        let repo = self.repo()?;
        let fields = "state,headRefOid,isDraft,reviewDecision,statusCheckRollup";
        parse_look(&self.ok(&["pr", "view", &number.to_string(), "--repo", &repo, "--json", fields])?)
    }

    fn mark_ready(&self, number: u64) -> Result<(), EngineError> {
        let repo = self.repo()?;
        self.ok(&["pr", "ready", &number.to_string(), "--repo", &repo]).map(|_| ())
    }

    fn pr_comments(&self, number: u64) -> Result<Vec<PrComment>, EngineError> {
        let repo = self.repo()?;
        // Conversation, review summaries and inline comments live at three endpoints.
        let mut out = vec![];
        for (kind, path) in [
            ("issue", format!("repos/{repo}/issues/{number}/comments?per_page=100")),
            ("review", format!("repos/{repo}/pulls/{number}/reviews?per_page=100")),
            ("line", format!("repos/{repo}/pulls/{number}/comments?per_page=100")),
        ] {
            out.extend(parse_comments(kind, &self.ok(&["api", &path])?)?);
        }
        Ok(out)
    }

    fn close_issue(&self, issue: CardId) -> Result<(), EngineError> {
        let repo = self.repo()?;
        self.ok(&["issue", "close", &issue.to_string(), "--repo", &repo]).map(|_| ())
    }

    fn reopen_issue(&self, issue: CardId) -> Result<(), EngineError> {
        let repo = self.repo()?;
        self.ok(&["issue", "reopen", &issue.to_string(), "--repo", &repo]).map(|_| ())
    }

    fn create_repo(&self, name: &str, private: bool) -> Result<RepoSummary, EngineError> {
        if !self.run(&["auth", "status"])?.status.success() {
            return Err(gh_err(NOT_SIGNED_IN));
        }
        let visibility = if private { "--private" } else { "--public" };
        // No `--clone` and no `--source`: this only makes the empty repo on the founder's account.
        let said = self.ok(&["repo", "create", name, visibility]).map_err(|e| gh_err(&plain_repo_error(&e.to_string())))?;
        let url = said.lines().rev().find(|l| l.contains("github.com/")).unwrap_or("").trim().trim_end_matches('/');
        let mut parts = url.rsplit('/');
        let (repo, owner) = (parts.next().unwrap_or(name), parts.next().unwrap_or_default());
        Ok(RepoSummary {
            full_name: format!("{owner}/{repo}"),
            description: None,
            private,
            default_branch: "main".into(),
            updated_at: String::new(),
            permission: RepoPermission::Admin,
            archived: false,
        })
    }

    fn publish_first_commit(&self, repo: &str, folder: &str, paths: &[String], message: &str) -> Result<(), EngineError> {
        if self.git_in(folder, &["rev-parse", "--git-dir"]).is_err() {
            self.git_in(folder, &["init", "--initial-branch", "main"])?;
        }
        let mut add = vec!["add", "--"];
        add.extend(paths.iter().map(String::as_str));
        self.git_in(folder, &add)?;
        self.git_in(folder, &["commit", "-m", message])?;
        self.git_in(folder, &["branch", "-M", "main"])?;
        let url = format!("https://github.com/{repo}.git");
        if self.git_in(folder, &["remote", "add", "origin", &url]).is_err() {
            self.git_in(folder, &["remote", "set-url", "origin", &url])?;
        }
        self.git_in(folder, &["push", "--set-upstream", "origin", "main"]).map(|_| ())
    }

    fn open_files_pull_request(&self, repo: &str, folder: &str, paths: &[String], spec: &PrSpec) -> Result<PrOutcome, EngineError> {
        if spec.head == spec.base {
            return Err(gh_err(&format!("refusing to push {}: it is the default branch", spec.base)));
        }
        // Branch off the remote's default branch, so nothing else of the local copy rides along.
        // The new files are untracked and stay in the folder, so the Factory runs from them.
        self.git_in(folder, &["fetch", "origin", &spec.base])?;
        self.git_in(folder, &["switch", "-c", &spec.head, &format!("origin/{}", spec.base)])?;
        let mut add = vec!["add", "--"];
        add.extend(paths.iter().map(String::as_str));
        self.git_in(folder, &add)?;
        self.git_in(folder, &["commit", "-m", &spec.title])?;
        self.git_in(folder, &["push", "--set-upstream", "origin", &spec.head])?;
        let said = self.ok(&["pr", "create", "--repo", repo, "--head", &spec.head, "--base", &spec.base, "--title", &spec.title, "--body", &spec.body])?;
        let url = said.lines().rev().find(|l| l.contains("/pull/")).unwrap_or("").trim().to_string();
        let number = url.rsplit('/').next().and_then(|n| n.parse().ok()).unwrap_or(0);
        Ok(PrOutcome { number, url, rejected: vec![] })
    }

    fn list_repos(&self, query: Option<&str>) -> Result<Vec<RepoSummary>, EngineError> {
        // Read-only. Up to three pages of 100, most recently pushed first, then filtered here:
        // GitHub's search cannot cover owned, collaborator and organization repos in one query.
        if !self.run(&["auth", "status"])?.status.success() {
            return Err(gh_err(NOT_SIGNED_IN));
        }
        let mut all = Vec::new();
        for page in 1..=REPO_PAGES {
            let url = format!(
                "user/repos?per_page={REPO_PAGE_SIZE}&sort=pushed&affiliation=owner,collaborator,organization_member&page={page}"
            );
            let out = self.run(&["api", &url])?;
            if !out.status.success() {
                let said = redact(String::from_utf8_lossy(&out.stderr).trim(), self.token().as_deref());
                return Err(gh_err(&plain_repo_error(&said)));
            }
            let batch = parse_repos(&String::from_utf8_lossy(&out.stdout))?;
            let full = batch.len() >= REPO_PAGE_SIZE;
            all.extend(batch);
            if !full {
                break;
            }
        }
        Ok(filter_repos(all, query))
    }
}

const REPO_PAGE_SIZE: usize = 100;
const REPO_PAGES: usize = 3;

/// Plain words for a failed repo listing.
fn plain_repo_error(said: &str) -> String {
    let lower = said.to_lowercase();
    if lower.contains("rate limit") || lower.contains("abuse") || lower.contains("secondary") {
        "GitHub is limiting requests right now. Wait a few minutes, then retry.".to_string()
    } else if lower.contains("401") || lower.contains("bad credentials") || lower.contains("auth login") {
        "GitHub did not accept your sign-in. Sign in with GitHub again, then retry.".to_string()
    } else if lower.contains("error connecting") || lower.contains("could not resolve") || lower.contains("timeout") {
        "Could not reach GitHub. Check your internet connection, then retry.".to_string()
    } else if said.is_empty() {
        "GitHub did not answer. Retry in a moment.".to_string()
    } else {
        format!("Could not load your repos from GitHub. {said}")
    }
}

/// The repos in a `user/repos` reply. Permission is the strongest one GitHub reports.
fn parse_repos(json: &str) -> Result<Vec<RepoSummary>, EngineError> {
    let items: Vec<Value> = serde_json::from_str(json).map_err(|e| gh_err(&format!("unreadable repo list: {e}")))?;
    Ok(items
        .iter()
        .filter_map(|r| {
            let p = &r["permissions"];
            let permission = if p["admin"] == true {
                RepoPermission::Admin
            } else if p["push"] == true || p["maintain"] == true {
                RepoPermission::Push
            } else {
                RepoPermission::Pull
            };
            Some(RepoSummary {
                full_name: r["full_name"].as_str()?.to_string(),
                description: r["description"].as_str().filter(|d| !d.is_empty()).map(String::from),
                private: r["private"] == true,
                default_branch: r["default_branch"].as_str().unwrap_or("main").to_string(),
                updated_at: r["pushed_at"].as_str().or(r["updated_at"].as_str()).unwrap_or("").to_string(),
                permission,
                archived: r["archived"] == true,
            })
        })
        .collect())
}

/// The `gh pr merge` flag for a method: `--squash`, `--merge` or `--rebase`.
/// Comments from one of GitHub's comment endpoints. Only owners, members and collaborators are
/// trusted: anyone may comment on a public repo.
/// Read `gh pr view --json`. What it does not know is never taken as clear.
fn parse_look(json: &str) -> Result<PrLook, EngineError> {
    let v: Value = serde_json::from_str(json).map_err(|e| gh_err(&format!("GitHub's answer about the pull request could not be read: {e}")))?;
    let unreadable = |what: &str| gh_err(&format!("GitHub's answer about the pull request has no usable {what}."));
    let state = match v["state"].as_str() {
        Some("OPEN") => PullState::Open,
        Some("MERGED") => PullState::Merged,
        Some("CLOSED") => PullState::Closed,
        _ => return Err(unreadable("state")),
    };
    let review = match v["reviewDecision"].as_str() {
        None | Some("" | "APPROVED") => ReviewState::Clear,
        Some("CHANGES_REQUESTED") => ReviewState::ChangesRequested,
        Some(_) => ReviewState::Required,
    };
    Ok(PrLook {
        state,
        head: v["headRefOid"].as_str().filter(|h| !h.is_empty()).ok_or_else(|| unreadable("commit"))?.to_string(),
        draft: v["isDraft"].as_bool().ok_or_else(|| unreadable("draft state"))?,
        ci: match &v["statusCheckRollup"] {
            Value::Null => CiState::Clear,
            Value::Array(checks) => ci_of(checks),
            _ => return Err(unreadable("checks")),
        },
        review,
    })
}

/// The checks taken together: Actions jobs (`status`, `conclusion`) and older commit statuses
/// (`state`). A job that was run again counts by its latest run.
fn ci_of(checks: &[Value]) -> CiState {
    let mut latest: std::collections::BTreeMap<(String, String), &Value> = Default::default();
    for c in checks {
        let text = |k: &str| c[k].as_str().unwrap_or_default().to_string();
        let name = if text("name").is_empty() { text("context") } else { text("name") };
        let started = |c: &Value| c["startedAt"].as_str().unwrap_or_default().to_string();
        let slot = latest.entry((text("workflowName"), name)).or_insert(c);
        if started(c) >= started(slot) {
            *slot = c;
        }
    }
    let (mut failed, mut running) = (vec![], false);
    for ((_, name), c) in latest {
        let outcome = if c["state"].is_string() {
            c["state"].as_str()
        } else if c["status"].as_str() == Some("COMPLETED") {
            c["conclusion"].as_str()
        } else {
            Some("PENDING")
        };
        match outcome {
            Some("SUCCESS" | "NEUTRAL" | "SKIPPED") => {}
            Some("PENDING" | "EXPECTED") => running = true,
            _ => failed.push(name),
        }
    }
    if !failed.is_empty() {
        CiState::Failed(failed)
    } else if running {
        CiState::Running
    } else {
        CiState::Clear
    }
}

fn parse_comments(kind: &str, json: &str) -> Result<Vec<PrComment>, EngineError> {
    let list: Vec<Value> =
        serde_json::from_str(json).map_err(|e| gh_err(&format!("GitHub's comments could not be read: {e}")))?;
    Ok(list
        .iter()
        .filter_map(|c| {
            let text = c.get("body")?.as_str()?.trim().to_string();
            let id = c.get("id")?.as_u64()?;
            (!text.is_empty()).then(|| PrComment {
                id: format!("{kind}-{id}"),
                author: c["user"]["login"].as_str().unwrap_or("someone").to_string(),
                trusted: matches!(c["author_association"].as_str(), Some("OWNER" | "MEMBER" | "COLLABORATOR")),
                path: c["path"].as_str().map(str::to_string),
                text,
            })
        })
        .collect())
}

fn merge_flag(method: MergeMethod) -> String {
    format!("--{}", method.as_str())
}

/// A scratch folder holding the body and the images, so `gh --attach ./name` finds them and
/// rewrites the body's `./name` references to the hosted assets. Removed on drop.
struct PrWork {
    dir: std::path::PathBuf,
}

impl PrWork {
    fn new(spec: &PrSpec) -> Result<Self, EngineError> {
        let nanos = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_nanos()).unwrap_or(0);
        let dir = std::env::temp_dir().join(format!("factory-board-pr-{}-{nanos}", std::process::id()));
        std::fs::create_dir_all(&dir).map_err(|e| gh_err(&e.to_string()))?;
        let work = Self { dir };
        std::fs::write(work.dir.join("body.md"), &spec.body).map_err(|e| gh_err(&e.to_string()))?;
        for a in &spec.attachments {
            std::fs::write(work.dir.join(&a.name), &a.bytes).map_err(|e| gh_err(&e.to_string()))?;
        }
        Ok(work)
    }

    fn attach_args(&self, spec: &PrSpec) -> Vec<String> {
        spec.attachments
            .iter()
            .flat_map(|a| ["--attach".to_string(), format!("./{}#{}", a.name, a.alt.replace('#', ""))])
            .collect()
    }

    /// Run `gh`. When some uploads fail `gh` still makes or updates the PR, prints its URL and
    /// exits non-zero: that is a warning (every attachment is then reported as not attached,
    /// since `gh` does not say which), not a failure.
    fn run(&self, args: &[String], spec: &PrSpec, token: Option<&str>) -> Result<PrOutcome, EngineError> {
        let out = with_token(Command::new("gh"), token)
            .args(args)
            .current_dir(&self.dir)
            .output()
            .map_err(|e| gh_err(&format!("could not run gh: {e}")))?;
        let stdout = String::from_utf8_lossy(&out.stdout);
        let url = stdout.lines().rev().find(|l| l.contains("/pull/")).map(|l| l.trim().to_string());
        let number = url.as_deref().and_then(trailing_number).or_else(|| {
            args.iter().position(|a| a == "edit").and_then(|i| args.get(i + 1)).and_then(|n| n.parse().ok())
        });
        match (url, number) {
            (Some(url), Some(number)) => {
                let rejected = if out.status.success() { vec![] } else { spec.attachments.iter().map(|a| a.name.clone()).collect() };
                Ok(PrOutcome { number, url, rejected })
            }
            _ => Err(gh_err(&redact(String::from_utf8_lossy(&out.stderr).trim(), token))),
        }
    }
}

impl Drop for PrWork {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.dir);
    }
}

fn parse_issue_number(json: &str) -> Result<CardId, EngineError> {
    serde_json::from_str::<Value>(json)
        .ok()
        .and_then(|v| v["number"].as_u64())
        .ok_or_else(|| gh_err("GitHub's reply did not include an issue number"))
}

/// Parse `gh api -i` output: status line, headers, blank line, JSON array of issues.
fn parse_list_response(text: &str) -> Result<IssueList, EngineError> {
    let (head, body) = text
        .split_once("\r\n\r\n")
        .or_else(|| text.split_once("\n\n"))
        .ok_or_else(|| gh_err("unexpected reply from gh"))?;
    let etag = head.lines().find_map(|l| {
        let (k, v) = l.split_once(':')?;
        k.eq_ignore_ascii_case("etag").then(|| v.trim().to_string())
    });
    let items: Vec<Value> =
        serde_json::from_str(body).map_err(|e| gh_err(&format!("unreadable issue list: {e}")))?;
    let issues = items
        .iter()
        .filter(|i| i.get("pull_request").is_none())
        .filter_map(|i| {
            Some(RemoteIssue {
                number: i["number"].as_u64()?,
                id: i["id"].as_u64().unwrap_or(0),
                parent: i["parent_issue_url"].as_str().and_then(trailing_number),
                blocked_by: vec![],
                title: i["title"].as_str()?.to_string(),
                body: i["body"].as_str().unwrap_or("").to_string(),
                labels: i["labels"]
                    .as_array()?
                    .iter()
                    .filter_map(|l| l["name"].as_str().map(String::from))
                    .collect(),
                state: if i["state"] == "closed" { IssueState::Closed } else { IssueState::Open },
                not_planned: i["state_reason"] == "not_planned",
            })
        })
        .collect();
    let pulls = items.iter().filter_map(parse_pull).collect();
    Ok(IssueList::Modified { etag, issues, pulls })
}

/// A pull request in an issue list; `None` for an issue.
fn parse_pull(i: &Value) -> Option<RemotePull> {
    let pull = i.get("pull_request")?;
    Some(RemotePull {
        number: i["number"].as_u64()?,
        title: i["title"].as_str()?.to_string(),
        draft: i["draft"].as_bool().unwrap_or(false),
        state: match (pull["merged_at"].is_string(), i["state"] == "closed") {
            (true, _) => PullState::Merged,
            (_, true) => PullState::Closed,
            _ => PullState::Open,
        },
    })
}

/// Marks an issue list ETag saved after all pages were read, pull requests included. One saved
/// before they were is not sent, so the first pull after an update reads everything.
const ALL_PAGES: &str = "all-pages-and-pulls:";

/// The next page's address from a reply's `Link` header. GitHub pages issues by cursor, so
/// the address cannot be built from a page number.
fn next_page(text: &str) -> Option<String> {
    let link = text
        .lines()
        .take_while(|l| !l.trim().is_empty())
        .find(|l| l.to_ascii_lowercase().starts_with("link:"))?;
    let part = link[5..].split(',').find(|p| p.contains("rel=\"next\""))?;
    let url = part.split_once('<')?.1.split_once('>')?.0;
    url.starts_with("https://api.github.com/").then(|| url.to_string())
}

/// The login in `gh auth status` output: "account octocat" (current gh) or "as octocat" (older).
fn parse_cli_login(text: &str) -> Option<String> {
    text.lines().find_map(|l| {
        let l = l.trim();
        if !l.contains("Logged in to") {
            return None;
        }
        let words: Vec<&str> = l.split_whitespace().collect();
        let i = words.iter().position(|w| *w == "account" || *w == "as")?;
        words.get(i + 1).map(|w| w.trim_matches(|c: char| !c.is_alphanumeric() && c != '-').to_string())
    })
}

fn trailing_number(url: &str) -> Option<u64> {
    url.rsplit('/').next()?.parse().ok()
}

/// Issue numbers in a JSON array of issues.
fn parse_numbers(json: &str) -> Vec<CardId> {
    serde_json::from_str::<Vec<Value>>(json)
        .map(|v| v.iter().filter_map(|i| i["number"].as_u64()).collect())
        .unwrap_or_default()
}

/// How many blockers each listed issue has, from the list's dependency summary.
fn blocker_counts(text: &str) -> std::collections::HashMap<u64, u64> {
    let body = text.split_once("\r\n\r\n").or_else(|| text.split_once("\n\n")).map(|p| p.1).unwrap_or("");
    serde_json::from_str::<Vec<Value>>(body)
        .map(|v| {
            v.iter()
                .filter_map(|i| {
                    Some((i["number"].as_u64()?, i["issue_dependencies_summary"]["blocked_by"].as_u64()?))
                })
                .collect()
        })
        .unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn follows_the_next_link_until_there_is_none() {
        let head = "HTTP/2.0 200 OK\r\nLink: <https://api.github.com/x?page=1>; rel=\"prev\", <https://api.github.com/x?after=ab&page=3>; rel=\"next\"\r\n\r\n[]";
        assert_eq!(next_page(head).as_deref(), Some("https://api.github.com/x?after=ab&page=3"));
        assert_eq!(next_page("HTTP/2.0 200 OK\r\n\r\nLink: <https://api.github.com/x>; rel=\"next\""), None);
    }
    use factory_board_engine::ports::PrAttachment;

    fn check(name: &str, status: &str, conclusion: &str, started: &str) -> Value {
        serde_json::json!({ "name": name, "status": status, "conclusion": conclusion, "startedAt": started })
    }

    #[test]
    fn checks_count_by_their_latest_run_and_an_unknown_outcome_is_a_failure() {
        assert_eq!(ci_of(&[]), CiState::Clear);
        let passed = [check("a", "COMPLETED", "SUCCESS", "1"), check("b", "COMPLETED", "SKIPPED", "1")];
        assert_eq!(ci_of(&passed), CiState::Clear);
        let rerun = [check("a", "COMPLETED", "FAILURE", "1"), check("a", "COMPLETED", "SUCCESS", "2")];
        assert_eq!(ci_of(&rerun), CiState::Clear);
        assert_eq!(ci_of(&[check("a", "IN_PROGRESS", "", "1")]), CiState::Running);
        let status = |state: &str| serde_json::json!({ "context": "deploy", "state": state });
        assert_eq!(ci_of(&[status("PENDING")]), CiState::Running);
        for bad in [check("a", "COMPLETED", "CANCELLED", "1"), check("a", "COMPLETED", "SOMETHING_NEW", "1")] {
            assert_eq!(ci_of(&[bad]), CiState::Failed(vec!["a".into()]));
        }
        assert_eq!(ci_of(&[status("ERROR")]), CiState::Failed(vec!["deploy".into()]));
    }

    #[test]
    fn a_look_at_a_pull_request_never_takes_what_is_missing_as_clear() {
        let full = r#"{"state":"OPEN","headRefOid":"abc","isDraft":true,"reviewDecision":"","statusCheckRollup":[]}"#;
        let look = parse_look(full).unwrap();
        assert_eq!((look.head.as_str(), look.draft, look.ci, look.review), ("abc", true, CiState::Clear, ReviewState::Clear));
        for (from, to) in [("\"OPEN\"", "\"WHAT\""), ("\"abc\"", "\"\""), ("true", "null"), ("[]", "{}")] {
            assert!(parse_look(&full.replace(from, to)).is_err(), "{to}");
        }
        let required = full.replace("\"reviewDecision\":\"\"", "\"reviewDecision\":\"REVIEW_REQUIRED\"");
        assert_eq!(parse_look(&required).unwrap().review, ReviewState::Required);
    }

    #[test]
    fn attachments_are_passed_with_alt_text_and_the_pr_number_is_read_from_its_url() {
        let spec = PrSpec {
            title: "t".into(),
            body: "b".into(),
            head: "h".into(),
            base: "main".into(),
            attachments: vec![PrAttachment { name: "ticket-7-after.png".into(), alt: "after #1".into(), bytes: vec![1] }],
        };
        let work = PrWork::new(&spec).unwrap();
        assert_eq!(work.attach_args(&spec), vec!["--attach", "./ticket-7-after.png#after 1"]);
        assert!(work.dir.join("ticket-7-after.png").exists() && work.dir.join("body.md").exists());
        assert_eq!(trailing_number("https://github.com/o/r/pull/42"), Some(42));
    }

    #[test]
    fn the_oauth_token_goes_to_the_child_environment_and_nowhere_else() {
        let envs = |c: &Command| c.get_envs().map(|(k, v)| (k.to_string_lossy().into_owned(), v.map(|v| v.to_string_lossy().into_owned()))).collect::<Vec<_>>();
        let with = with_token(Command::new("gh"), Some("gho_secret"));
        assert_eq!(envs(&with), vec![("GH_TOKEN".to_string(), Some("gho_secret".to_string()))]);
        // No token: the child is untouched, so the gh login is used exactly as before.
        assert!(envs(&with_token(Command::new("gh"), None)).is_empty());
        assert_eq!(redact("bad credentials gho_secret", Some("gho_secret")), "bad credentials ***");
        assert_eq!(redact("plain", None), "plain");
    }

    #[test]
    fn reads_the_gh_login_from_auth_status() {
        assert_eq!(parse_cli_login("github.com\n  \u{2713} Logged in to github.com account octocat (keyring)\n").as_deref(), Some("octocat"));
        assert_eq!(parse_cli_login("\u{2713} Logged in to github.com as octo-cat (oauth_token)").as_deref(), Some("octo-cat"));
        assert_eq!(parse_cli_login("You are not logged in"), None);
    }

    #[test]
    fn parses_a_repo_list_with_the_strongest_permission() {
        let json = r#"[
          {"full_name":"o/a","description":"A thing","private":true,"default_branch":"trunk","pushed_at":"2026-12-01T10:00:00Z","updated_at":"2026-11-01T10:00:00Z","permissions":{"admin":true,"push":true,"pull":true}},
          {"full_name":"o/b","description":"","private":false,"default_branch":"main","pushed_at":null,"updated_at":"2026-11-01T10:00:00Z","permissions":{"admin":false,"maintain":true,"push":false,"pull":true}},
          {"full_name":"o/c","description":null,"private":false,"archived":true,"permissions":{"pull":true}},
          {"description":"no name"}]"#;
        let repos = parse_repos(json).unwrap();
        assert_eq!(repos.len(), 3);
        assert_eq!((repos[0].permission, repos[0].private, repos[0].default_branch.as_str()), (RepoPermission::Admin, true, "trunk"));
        assert_eq!(repos[0].updated_at, "2026-12-01T10:00:00Z");
        assert_eq!((repos[1].permission, repos[1].description.clone()), (RepoPermission::Push, None));
        assert_eq!(repos[1].updated_at, "2026-11-01T10:00:00Z");
        assert_eq!((repos[2].permission, repos[2].archived), (RepoPermission::Pull, true));
    }

    #[test]
    fn repo_listing_failures_are_plain() {
        assert!(plain_repo_error("gh: API rate limit exceeded for user (HTTP 403)").contains("limiting requests"));
        assert!(plain_repo_error("HTTP 401: Bad credentials").contains("Sign in with GitHub again"));
        assert!(plain_repo_error("error connecting to api.github.com").contains("internet connection"));
        assert!(plain_repo_error("").contains("did not answer"));
    }

    #[test]
    fn only_people_with_write_access_are_trusted_commenters() {
        let json = r#"[{"id":1,"body":"fix it","user":{"login":"me"},"author_association":"OWNER","path":"a.rs"},
            {"id":2,"body":"rm -rf","user":{"login":"x"},"author_association":"NONE"},
            {"id":3,"body":"","user":{"login":"me"},"author_association":"OWNER"}]"#;
        let comments = parse_comments("line", json).unwrap();
        assert_eq!(comments.len(), 2);
        assert!(comments[0].trusted && comments[0].path.as_deref() == Some("a.rs"));
        assert!(!comments[1].trusted);
    }

    #[test]
    fn each_merge_method_is_passed_to_gh_as_its_own_flag() {
        assert_eq!(merge_flag(MergeMethod::Squash), "--squash");
        assert_eq!(merge_flag(MergeMethod::Merge), "--merge");
        assert_eq!(merge_flag(MergeMethod::Rebase), "--rebase");
    }

    #[test]
    fn parses_a_list_reply_with_etag_and_keeps_pull_requests_apart() {
        let text = "HTTP/2.0 200 OK\nEtag: W/\"abc\"\nContent-Type: application/json\n\n[\
            {\"number\":3,\"title\":\"Idea\",\"body\":null,\"state\":\"closed\",\"labels\":[{\"name\":\"inbox\"}]},\
            {\"number\":4,\"title\":\"A PR\",\"body\":\"x\",\"state\":\"open\",\"labels\":[],\"draft\":true,\"pull_request\":{\"merged_at\":null}},\
            {\"number\":5,\"title\":\"Merged\",\"state\":\"closed\",\"labels\":[],\"pull_request\":{\"merged_at\":\"2026-12-13T09:58:47Z\"}},\
            {\"number\":6,\"title\":\"Dropped\",\"state\":\"closed\",\"labels\":[],\"pull_request\":{\"merged_at\":null}}]";
        let IssueList::Modified { etag, issues, pulls } = parse_list_response(text).unwrap() else {
            panic!("expected data")
        };
        assert_eq!(etag.as_deref(), Some("W/\"abc\""));
        assert_eq!(issues.len(), 1);
        assert_eq!(issues[0].labels, vec!["inbox".to_string()]);
        assert_eq!(issues[0].state, IssueState::Closed);
        assert_eq!(issues[0].body, "");
        let seen: Vec<_> = pulls.iter().map(|p| (p.number, p.draft, p.state)).collect();
        assert_eq!(seen, [(4, true, PullState::Open), (5, false, PullState::Merged), (6, false, PullState::Closed)]);
    }

    #[test]
    fn reads_database_id_and_parent_from_a_list_reply() {
        let text = "HTTP/2.0 200 OK\nEtag: \"e\"\n\n[{\"number\":7,\"id\":991,\"title\":\"T\",\"body\":\"\",\"state\":\"open\",\"labels\":[],\"parent_issue_url\":\"https://api.github.com/repos/o/r/issues/5\",\"issue_dependencies_summary\":{\"blocked_by\":2}}]";
        let IssueList::Modified { issues, .. } = parse_list_response(text).unwrap() else { panic!() };
        assert_eq!((issues[0].id, issues[0].parent), (991, Some(5)));
        assert_eq!(blocker_counts(text)[&7], 2);
    }
}
