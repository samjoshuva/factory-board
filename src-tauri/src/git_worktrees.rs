//! The real worktree adapter: `git worktree` for the card's folder and branch, `sh -c` for the
//! project's setup and teardown commands. Worktrees live beside the repo, never inside it:
//! `<parent>/<repo-name>-worktrees/card-<n>`, on branch `factory/card-<n>`.

use std::path::{Path, PathBuf};
use std::process::Command;

use factory_board_engine::ports::{CommandOutput, ScreenshotRequest, SeriesOutput, WorktreeInfo, Worktrees};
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

/// Run `sh -c` in a folder and return what it printed, whether it passed or not.
fn sh_output(dir: &str, command: &str, env: &[(String, String)]) -> Result<CommandOutput, EngineError> {
    let out = Command::new("sh")
        .arg("-c")
        .arg(command)
        .current_dir(dir)
        .envs(env.iter().map(|(k, v)| (k, v)))
        .env_remove("ANTHROPIC_API_KEY")
        .output()
        .map_err(|e| err(format!("could not run `{command}`: {e}")))?;
    let mut text = String::from_utf8_lossy(&out.stdout).into_owned();
    text.push_str(&String::from_utf8_lossy(&out.stderr));
    Ok(CommandOutput { success: out.status.success(), output: text })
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

    fn run_check(&self, worktree: &str, command: &str, env: &[(String, String)]) -> Result<CommandOutput, EngineError> {
        sh_output(worktree, command, env)
    }

    fn run_on_base(
        &self,
        worktree: &str,
        base_branch: &str,
        overlay: &[String],
        command: &str,
        env: &[(String, String)],
    ) -> Result<CommandOutput, EngineError> {
        // A throwaway checkout of the base branch outside the repo; the card's worktree is untouched.
        let stamp = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0);
        let tmp = std::env::temp_dir().join(format!("factory-board-base-{}-{stamp}", std::process::id()));
        let tmp_s = tmp.to_string_lossy().to_string();
        let out = git(worktree, &["worktree", "add", "--detach", &tmp_s, base_branch])?;
        if !out.status.success() {
            return Err(err(format!("could not check out {base_branch}: {}", stderr(&out))));
        }
        let result = (|| {
            for file in overlay {
                if file.starts_with('/') || file.split('/').any(|p| p == "..") {
                    return Err(err(format!("{file} is outside the worktree")));
                }
                let to = tmp.join(file);
                if let Some(dir) = to.parent() {
                    std::fs::create_dir_all(dir).map_err(|e| err(format!("could not copy {file}: {e}")))?;
                }
                std::fs::copy(Path::new(worktree).join(file), &to)
                    .map_err(|e| err(format!("could not copy {file}: {e}")))?;
            }
            // Installed dependencies are not in git; borrow the card's so the test can run.
            let modules = Path::new(worktree).join("node_modules");
            if modules.exists() && !tmp.join("node_modules").exists() {
                #[cfg(unix)]
                let _ = std::os::unix::fs::symlink(&modules, tmp.join("node_modules"));
            }
            sh_output(&tmp_s, command, env)
        })();
        let _ = git(worktree, &["worktree", "remove", "--force", &tmp_s]);
        let _ = git(worktree, &["worktree", "prune"]);
        result
    }

    fn run_series_on_base(
        &self,
        worktree: &str,
        base_branch: &str,
        build: &str,
        measure: &str,
        count: u32,
        env: &[(String, String)],
    ) -> Result<SeriesOutput, EngineError> {
        let stamp = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0);
        let tmp = std::env::temp_dir().join(format!("factory-board-perf-{}-{stamp}", std::process::id()));
        let tmp_s = tmp.to_string_lossy().to_string();
        let out = git(worktree, &["worktree", "add", "--detach", &tmp_s, base_branch])?;
        if !out.status.success() {
            return Err(err(format!("could not check out {base_branch}: {}", stderr(&out))));
        }
        let result = (|| {
            let modules = Path::new(worktree).join("node_modules");
            if modules.exists() && !tmp.join("node_modules").exists() {
                #[cfg(unix)]
                let _ = std::os::unix::fs::symlink(&modules, tmp.join("node_modules"));
            }
            let built = sh_output(&tmp_s, build, env)?;
            let mut runs = vec![];
            if built.success {
                for _ in 0..count {
                    let one = sh_output(&tmp_s, measure, env)?;
                    let ok = one.success;
                    runs.push(one);
                    if !ok {
                        break;
                    }
                }
            }
            Ok(SeriesOutput { build: built, runs })
        })();
        let _ = git(worktree, &["worktree", "remove", "--force", &tmp_s]);
        let _ = git(worktree, &["worktree", "prune"]);
        result
    }

    fn commit_ids(&self, worktree: &str, base_branch: &str) -> Result<(String, String), EngineError> {
        let id = |rev: &str| -> Result<String, EngineError> {
            let out = git(worktree, &["rev-parse", "--short", rev])?;
            if out.status.success() {
                Ok(String::from_utf8_lossy(&out.stdout).trim().to_string())
            } else {
                Err(err(format!("could not read commit {rev}: {}", stderr(&out))))
            }
        };
        Ok((id(base_branch)?, id("HEAD")?))
    }

    fn capture_screenshot(
        &self,
        worktree: &str,
        base_branch: Option<&str>,
        shot: &ScreenshotRequest,
        env: &[(String, String)],
    ) -> Result<Vec<u8>, EngineError> {
        let stamp = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_nanos()).unwrap_or(0);
        let out_file = std::env::temp_dir().join(format!("factory-board-shot-{}-{stamp}.png", std::process::id()));
        let mut vars: Vec<(String, String)> = env.to_vec();
        vars.push(("FACTORY_SHOT_OUT".into(), out_file.to_string_lossy().into()));
        vars.push(("FACTORY_SHOT_URL".into(), shot.url.clone()));
        vars.push(("FACTORY_SHOT_VIEWPORT".into(), shot.viewport.clone()));
        vars.push(("FACTORY_SHOT_THEME".into(), shot.theme.clone()));
        vars.push(("FACTORY_SHOT_ROLE".into(), shot.role.clone()));
        if let Some(v) = &shot.serve {
            vars.push(("FACTORY_SHOT_SERVE".into(), v.clone()));
        }
        if let Some(v) = &shot.seed {
            vars.push(("FACTORY_SHOT_SEED".into(), v.clone()));
        }
        let run = |dir: &str| -> Result<Vec<u8>, EngineError> {
            let out = sh_output(dir, &shot.command, &vars)?;
            if !out.success {
                let lines: Vec<&str> = out.output.lines().filter(|l| !l.trim().is_empty()).collect();
                let tail = lines[lines.len().saturating_sub(5)..].join(" | ");
                return Err(err(format!("the capture command `{}` failed: {tail}", shot.command)));
            }
            std::fs::read(&out_file)
                .map_err(|_| err(format!("the capture command `{}` did not write $FACTORY_SHOT_OUT", shot.command)))
        };
        let result = match base_branch {
            None => run(worktree),
            Some(base) => {
                let tmp = std::env::temp_dir().join(format!("factory-board-shotbase-{}-{stamp}", std::process::id()));
                let tmp_s = tmp.to_string_lossy().to_string();
                let co = git(worktree, &["worktree", "add", "--detach", &tmp_s, base])?;
                if !co.status.success() {
                    return Err(err(format!("could not check out {base}: {}", stderr(&co))));
                }
                let modules = Path::new(worktree).join("node_modules");
                if modules.exists() {
                    #[cfg(unix)]
                    let _ = std::os::unix::fs::symlink(&modules, tmp.join("node_modules"));
                }
                let r = run(&tmp_s);
                let _ = git(worktree, &["worktree", "remove", "--force", &tmp_s]);
                let _ = git(worktree, &["worktree", "prune"]);
                r
            }
        };
        let _ = std::fs::remove_file(&out_file);
        result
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
    fn a_check_reports_its_output_and_failure_as_an_answer() {
        let dir = std::env::temp_dir();
        let out = GitWorktrees.run_check(dir.to_str().unwrap(), "echo hello; echo bad >&2; exit 2", &[]).unwrap();
        assert!(!out.success);
        assert!(out.output.contains("hello") && out.output.contains("bad"), "{}", out.output);
    }

    #[test]
    fn a_failing_capture_command_is_a_clear_error_and_a_working_one_returns_its_file() {
        let dir = std::env::temp_dir();
        let d = dir.to_str().unwrap();
        let shot = |command: &str| ScreenshotRequest {
            scenario: "home".into(),
            url: "http://localhost:1".into(),
            serve: None,
            seed: None,
            command: command.into(),
            viewport: "390x844".into(),
            theme: "dark".into(),
            role: "member".into(),
        };
        let e = GitWorktrees.capture_screenshot(d, None, &shot("echo playwright missing >&2; exit 1"), &[]).unwrap_err();
        assert!(e.to_string().contains("playwright missing"), "{e}");
        let bytes = GitWorktrees
            .capture_screenshot(d, None, &shot("printf \"$FACTORY_SHOT_THEME\" > \"$FACTORY_SHOT_OUT\""), &[])
            .unwrap();
        assert_eq!(bytes, b"dark");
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
