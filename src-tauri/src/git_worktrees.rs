//! The real worktree adapter: `git worktree` for the card's folder and branch, `sh -c` for the
//! project's setup and teardown commands. Worktrees live beside the repo, never inside it:
//! `<parent>/<repo-name>-worktrees/card-<n>`, on branch `factory/card-<n>`.

use std::path::{Path, PathBuf};
use std::process::Command;

use factory_board_engine::ports::{WorktreeInfo, Worktrees};
use factory_board_engine::{CardId, EngineError};

pub struct GitWorktrees;

fn err(msg: impl Into<String>) -> EngineError {
    EngineError::Invalid(msg.into())
}

fn worktree_path(repo: &str, card: CardId) -> Result<PathBuf, EngineError> {
    let repo = Path::new(repo);
    let name = repo
        .file_name()
        .and_then(|n| n.to_str())
        .ok_or_else(|| err(format!("{} is not a repo folder", repo.display())))?;
    let parent = repo.parent().ok_or_else(|| err("the repo folder has no parent folder"))?;
    Ok(parent.join(format!("{name}-worktrees")).join(format!("card-{card}")))
}

fn git(repo: &str, args: &[&str]) -> Result<std::process::Output, EngineError> {
    Command::new("git")
        .arg("-C")
        .arg(repo)
        .args(args)
        .output()
        .map_err(|e| err(format!("could not run git: {e}")))
}

fn stderr(out: &std::process::Output) -> String {
    String::from_utf8_lossy(&out.stderr).trim().to_string()
}

impl Worktrees for GitWorktrees {
    fn create(&self, repo: &str, card: CardId, base_branch: &str) -> Result<WorktreeInfo, EngineError> {
        let path = worktree_path(repo, card)?;
        let branch = format!("factory/card-{card}");
        std::fs::create_dir_all(path.parent().unwrap_or(Path::new(".")))
            .map_err(|e| err(format!("could not create the worktrees folder: {e}")))?;
        let path_s = path.to_string_lossy().to_string();
        // A branch left from an earlier run is reused instead of failing.
        let exists = git(repo, &["rev-parse", "--verify", "--quiet", &format!("refs/heads/{branch}")])?
            .status
            .success();
        let out = if exists {
            git(repo, &["worktree", "add", &path_s, &branch])?
        } else {
            git(repo, &["worktree", "add", "-b", &branch, &path_s, base_branch])?
        };
        if !out.status.success() {
            return Err(err(stderr(&out)));
        }
        Ok(WorktreeInfo { path: path_s, branch })
    }

    fn run_command(&self, worktree: &str, command: &str, env: &[(String, String)]) -> Result<(), EngineError> {
        let out = Command::new("sh")
            .arg("-c")
            .arg(command)
            .current_dir(worktree)
            .envs(env.iter().map(|(k, v)| (k, v)))
            // Project commands run as the founder, but never see an API key meant for the agent.
            .env_remove("ANTHROPIC_API_KEY")
            .output()
            .map_err(|e| err(format!("could not run `{command}`: {e}")))?;
        if out.status.success() {
            return Ok(());
        }
        let text = String::from_utf8_lossy(&out.stderr);
        let tail: Vec<&str> = text.lines().rev().take(5).collect::<Vec<_>>().into_iter().rev().collect();
        Err(err(format!("exited with {}: {}", out.status, tail.join(" | "))))
    }

    fn changed_files(&self, worktree: &str, base_branch: &str) -> Result<Vec<String>, EngineError> {
        // Committed on the card's branch since it left the base, plus uncommitted and new files.
        let mut files: Vec<String> = vec![];
        let range = format!("{base_branch}...HEAD");
        for args in [
            vec!["diff", "--name-only", range.as_str()],
            vec!["diff", "--name-only", "HEAD"],
            vec!["ls-files", "--others", "--exclude-standard"],
        ] {
            let out = git(worktree, &args)?;
            if out.status.success() {
                for line in String::from_utf8_lossy(&out.stdout).lines() {
                    if !line.is_empty() && !files.iter().any(|f| f == line) {
                        files.push(line.to_string());
                    }
                }
            }
        }
        Ok(files)
    }

    fn remove(&self, repo: &str, worktree: &str) -> Result<(), EngineError> {
        let out = git(repo, &["worktree", "remove", "--force", worktree])?;
        if out.status.success() || !Path::new(worktree).exists() {
            let _ = git(repo, &["worktree", "prune"]);
            Ok(())
        } else {
            Err(err(stderr(&out)))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn worktrees_live_beside_the_repo_not_inside_it() {
        let p = worktree_path("/home/me/code/app", 12).unwrap();
        assert_eq!(p, PathBuf::from("/home/me/code/app-worktrees/card-12"));
    }

    #[test]
    fn a_failing_command_reports_its_status_and_output() {
        let dir = std::env::temp_dir();
        let e = GitWorktrees
            .run_command(dir.to_str().unwrap(), "echo nope >&2; exit 3", &[])
            .unwrap_err();
        assert!(e.to_string().contains("nope"), "{e}");
    }

    #[test]
    fn commands_see_the_card_variables() {
        let dir = std::env::temp_dir();
        GitWorktrees
            .run_command(
                dir.to_str().unwrap(),
                "test \"$FACTORY_DB_NAME\" = factory_card_3",
                &[("FACTORY_DB_NAME".into(), "factory_card_3".into())],
            )
            .unwrap();
    }
}
