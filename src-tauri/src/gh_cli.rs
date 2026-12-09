//! The real GitHub adapter: shells out to the `gh` CLI under the founder's existing login.
//! No token is read, stored or passed. Tests for sync use the engine's fake GitHub; the
//! unit tests here only cover parsing of `gh` output.

use std::process::Command;
use std::sync::Mutex;

use factory_board_engine::config::MergeMethod;
use factory_board_engine::ports::{GitHub, IssueList, PrOutcome, PrSpec, RemoteIssue, NOT_SIGNED_IN};
use factory_board_engine::{CardId, EngineError, IssueState};
use serde_json::Value;

use crate::file_store::LocalIssues;

pub struct GhCli {
    repo: Mutex<Option<String>>,
    /// Used for new Ideas while no repo is connected.
    local: LocalIssues,
}

impl GhCli {
    pub fn new(local: LocalIssues) -> Self {
        Self { repo: Mutex::new(None), local }
    }

    fn repo(&self) -> Result<String, EngineError> {
        self.repo.lock().unwrap().clone().ok_or_else(|| gh_err("no repo connected"))
    }

    fn run(args: &[&str], stdin_free: bool) -> Result<std::process::Output, EngineError> {
        let _ = stdin_free;
        Command::new("gh").args(args).output().map_err(|e| {
            if e.kind() == std::io::ErrorKind::NotFound {
                gh_err("the GitHub CLI (`gh`) is not installed. Install it from https://cli.github.com, then run `gh auth login`.")
            } else {
                gh_err(&e.to_string())
            }
        })
    }

    fn ok(args: &[&str]) -> Result<String, EngineError> {
        let out = Self::run(args, true)?;
        if out.status.success() {
            Ok(String::from_utf8_lossy(&out.stdout).into_owned())
        } else {
            Err(gh_err(String::from_utf8_lossy(&out.stderr).trim()))
        }
    }
}

fn gh_err(msg: &str) -> EngineError {
    EngineError::GitHub(msg.to_string())
}

impl GitHub for GhCli {
    fn connect(&self, repo: &str) -> Result<(), EngineError> {
        let out = Self::run(&["auth", "status"], true)?;
        if !out.status.success() {
            return Err(gh_err(NOT_SIGNED_IN));
        }
        Self::ok(&["repo", "view", repo, "--json", "nameWithOwner"])
            .map_err(|e| gh_err(&format!("cannot open {repo} with your gh login ({e})")))?;
        *self.repo.lock().unwrap() = Some(repo.to_string());
        Ok(())
    }

    fn create_issue(&self, title: &str) -> Result<CardId, EngineError> {
        let Ok(repo) = self.repo() else {
            return self.local.create_issue(title);
        };
        let out = Self::ok(&[
            "api", "--method", "POST", &format!("repos/{repo}/issues"), "-f",
            &format!("title={title}"),
        ])?;
        parse_issue_number(&out)
    }

    fn list_issues(&self, etag: Option<&str>) -> Result<IssueList, EngineError> {
        let repo = self.repo()?;
        let url = format!("repos/{repo}/issues?state=all&per_page=100&sort=updated&direction=desc");
        let header = etag.map(|e| format!("If-None-Match: {e}"));
        let mut args = vec!["api", "-i"];
        if let Some(h) = &header {
            args.extend(["-H", h]);
        }
        args.push(&url);
        let out = Self::run(&args, true)?;
        let text = String::from_utf8_lossy(&out.stdout).into_owned();
        // `gh api` exits non-zero on 304 but still prints the headers.
        if text.starts_with("HTTP/") && text.lines().next().is_some_and(|l| l.contains(" 304")) {
            return Ok(IssueList::NotModified);
        }
        if !out.status.success() {
            return Err(gh_err(String::from_utf8_lossy(&out.stderr).trim()));
        }
        let mut list = parse_list_response(&text)?;
        // The list only carries a blocker count, so read blockers for issues that have some.
        if let IssueList::Modified { issues, .. } = &mut list {
            let counts = blocker_counts(&text);
            for issue in issues.iter_mut().filter(|i| counts.get(&i.number).copied().unwrap_or(0) > 0) {
                let url = format!("repos/{repo}/issues/{}/dependencies/blocked_by", issue.number);
                issue.blocked_by = parse_numbers(&Self::ok(&["api", &url])?);
            }
        }
        Ok(list)
    }

    fn add_sub_issue(&self, parent: CardId, child_id: u64) -> Result<(), EngineError> {
        let repo = self.repo()?;
        Self::ok(&[
            "api", "--method", "POST", &format!("repos/{repo}/issues/{parent}/sub_issues"), "-F",
            &format!("sub_issue_id={child_id}"),
        ])
        .map(|_| ())
    }

    fn add_blocked_by(&self, issue: CardId, blocker_id: u64) -> Result<(), EngineError> {
        let repo = self.repo()?;
        Self::ok(&[
            "api", "--method", "POST",
            &format!("repos/{repo}/issues/{issue}/dependencies/blocked_by"), "-F",
            &format!("issue_id={blocker_id}"),
        ])
        .map(|_| ())
    }

    fn add_label(&self, issue: CardId, label: &str) -> Result<(), EngineError> {
        let repo = self.repo()?;
        Self::ok(&[
            "api", "--method", "POST", &format!("repos/{repo}/issues/{issue}/labels"), "-f",
            &format!("labels[]={label}"),
        ])
        .map(|_| ())
    }

    fn remove_label(&self, issue: CardId, label: &str) -> Result<(), EngineError> {
        let repo = self.repo()?;
        match Self::ok(&[
            "api", "--method", "DELETE", &format!("repos/{repo}/issues/{issue}/labels/{label}"),
        ]) {
            // Already gone is fine.
            Err(EngineError::GitHub(m)) if m.contains("404") => Ok(()),
            other => other.map(|_| ()),
        }
    }

    fn set_body(&self, issue: CardId, body: &str) -> Result<(), EngineError> {
        let repo = self.repo()?;
        Self::ok(&[
            "api", "--method", "PATCH", &format!("repos/{repo}/issues/{issue}"), "-f",
            &format!("body={body}"),
        ])
        .map(|_| ())
    }

    fn push_branch(&self, worktree: &str, branch: &str) -> Result<(), EngineError> {
        // The board pushes with the founder's own git and `gh` credentials, never the agent's.
        let out = Command::new("git")
            .args(["-C", worktree, "push", "--set-upstream", "origin", branch])
            .output()
            .map_err(|e| gh_err(&format!("could not run git: {e}")))?;
        if out.status.success() {
            Ok(())
        } else {
            Err(gh_err(&format!("could not push {branch}: {}", String::from_utf8_lossy(&out.stderr).trim())))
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
        work.run(&args, spec)
    }

    fn update_pr(&self, number: u64, spec: &PrSpec) -> Result<PrOutcome, EngineError> {
        let repo = self.repo()?;
        let work = PrWork::new(spec)?;
        let mut args: Vec<String> = ["pr", "edit", &number.to_string(), "--repo", &repo, "--body-file", "body.md"]
            .iter()
            .map(|s| s.to_string())
            .collect();
        args.extend(work.attach_args(spec));
        work.run(&args, spec)
    }

    fn merge_pr(&self, number: u64, method: MergeMethod) -> Result<(), EngineError> {
        let repo = self.repo()?;
        let n = number.to_string();
        // The board opens pull requests as drafts and GitHub will not merge a draft. The
        // founder's click is the decision that it is ready; a PR that is already ready is fine.
        Self::ok(&["pr", "ready", &n, "--repo", &repo])?;
        // GitHub's own refusal (branch protection, a failing check) is passed up as it came.
        Self::ok(&["pr", "merge", &n, "--repo", &repo, &merge_flag(method)]).map(|_| ())
    }

    fn close_issue(&self, issue: CardId) -> Result<(), EngineError> {
        let repo = self.repo()?;
        Self::ok(&["issue", "close", &issue.to_string(), "--repo", &repo]).map(|_| ())
    }
}

/// The `gh pr merge` flag for a method: `--squash`, `--merge` or `--rebase`.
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
    fn run(&self, args: &[String], spec: &PrSpec) -> Result<PrOutcome, EngineError> {
        let out = Command::new("gh")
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
            _ => Err(gh_err(String::from_utf8_lossy(&out.stderr).trim())),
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
            })
        })
        .collect();
    Ok(IssueList::Modified { etag, issues })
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
    use factory_board_engine::ports::PrAttachment;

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
    fn each_merge_method_is_passed_to_gh_as_its_own_flag() {
        assert_eq!(merge_flag(MergeMethod::Squash), "--squash");
        assert_eq!(merge_flag(MergeMethod::Merge), "--merge");
        assert_eq!(merge_flag(MergeMethod::Rebase), "--rebase");
    }

    #[test]
    fn parses_a_list_reply_with_etag_skipping_pull_requests() {
        let text = "HTTP/2.0 200 OK\nEtag: W/\"abc\"\nContent-Type: application/json\n\n[\
            {\"number\":3,\"title\":\"Idea\",\"body\":null,\"state\":\"closed\",\"labels\":[{\"name\":\"inbox\"}]},\
            {\"number\":4,\"title\":\"A PR\",\"body\":\"x\",\"state\":\"open\",\"labels\":[],\"pull_request\":{}}]";
        let IssueList::Modified { etag, issues } = parse_list_response(text).unwrap() else {
            panic!("expected data")
        };
        assert_eq!(etag.as_deref(), Some("W/\"abc\""));
        assert_eq!(issues.len(), 1);
        assert_eq!(issues[0].labels, vec!["inbox".to_string()]);
        assert_eq!(issues[0].state, IssueState::Closed);
        assert_eq!(issues[0].body, "");
    }

    #[test]
    fn reads_database_id_and_parent_from_a_list_reply() {
        let text = "HTTP/2.0 200 OK\nEtag: \"e\"\n\n[{\"number\":7,\"id\":991,\"title\":\"T\",\"body\":\"\",\"state\":\"open\",\"labels\":[],\"parent_issue_url\":\"https://api.github.com/repos/o/r/issues/5\",\"issue_dependencies_summary\":{\"blocked_by\":2}}]";
        let IssueList::Modified { issues, .. } = parse_list_response(text).unwrap() else { panic!() };
        assert_eq!((issues[0].id, issues[0].parent), (991, Some(5)));
        assert_eq!(blocker_counts(text)[&7], 2);
    }
}
