//! The real worktree adapter: `git worktree` for the card's folder and branch, `sh -c` for the
//! project's setup and teardown commands. Worktrees live beside the repo, never inside it:
//! `<parent>/<repo-name>-worktrees/card-<n>`, on branch `factory/card-<n>`.

use std::path::{Path, PathBuf};
use std::process::Command;

use factory_board_engine::ports::{
    BranchState, CommandOutput, ScreenshotRequest, SeriesOutput, WorktreeInfo, Worktrees,
};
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

fn nanos() -> u128 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_nanos()).unwrap_or(0)
}

/// Bring `origin/<base>` up to date. Best effort: offline, or with no `origin`, the board works
/// with what the repo already has. It never prompts for a password.
fn fetch_base(dir: &str, base_branch: &str) {
    let _ = Command::new("git")
        .args(["-C", dir, "fetch", "--quiet", "origin", base_branch])
        .env("GIT_TERMINAL_PROMPT", "0")
        .env("GIT_SSH_COMMAND", "ssh -o BatchMode=yes -o ConnectTimeout=10")
        .output();
}

/// The commit a card is based on: `origin/<base>`, so a local branch nobody pulled does not make
/// cards start out of date. The local branch is used when there is no remote one, or when it only
/// adds commits on top of it (unpushed work).
fn base_ref(dir: &str, base_branch: &str) -> String {
    let remote = format!("origin/{base_branch}");
    let ok = |args: &[&str]| git(dir, args).is_ok_and(|o| o.status.success());
    if !ok(&["rev-parse", "--verify", "--quiet", &format!("refs/remotes/{remote}")]) {
        return base_branch.to_string();
    }
    if ok(&["merge-base", "--is-ancestor", &remote, base_branch]) {
        base_branch.to_string()
    } else {
        remote
    }
}

/// A throwaway checkout of `base_branch` outside the repo, removed when dropped. The card's
/// worktree is untouched.
struct BaseCheckout<'a> {
    worktree: &'a str,
    path: PathBuf,
}

/// A detached checkout of the latest `base_branch` in a new temporary folder.
fn add_base_checkout(dir: &str, base_branch: &str, label: &str) -> Result<PathBuf, EngineError> {
    let path = std::env::temp_dir().join(format!("factory-board-{label}-{}-{}", std::process::id(), nanos()));
    fetch_base(dir, base_branch);
    let base = base_ref(dir, base_branch);
    let out = git(dir, &["worktree", "add", "--detach", &path.to_string_lossy(), &base])?;
    if !out.status.success() {
        return Err(err(format!("could not check out {base_branch}: {}", stderr(&out))));
    }
    Ok(path)
}

fn drop_checkout(dir: &str, path: &str) {
    let _ = git(dir, &["worktree", "remove", "--force", path]);
    let _ = git(dir, &["worktree", "prune"]);
}

impl<'a> BaseCheckout<'a> {
    fn new(worktree: &'a str, base_branch: &str, label: &str) -> Result<Self, EngineError> {
        Ok(Self { worktree, path: add_base_checkout(worktree, base_branch, label)? })
    }

    fn dir(&self) -> String {
        self.path.to_string_lossy().into_owned()
    }

    /// Installed dependencies are not in git; borrow the card's so commands can run.
    fn borrow_modules(&self) {
        let modules = Path::new(self.worktree).join("node_modules");
        let to = self.path.join("node_modules");
        if modules.exists() && !to.exists() {
            #[cfg(unix)]
            let _ = std::os::unix::fs::symlink(&modules, to);
        }
    }
}

impl Drop for BaseCheckout<'_> {
    fn drop(&mut self) {
        drop_checkout(self.worktree, &self.dir());
    }
}

/// One project command. It runs as the founder, but never sees an API key meant for the agent.
fn shell(dir: &str, command: &str, env: &[(String, String)]) -> Result<std::process::Output, EngineError> {
    Command::new("sh")
        .arg("-c")
        .arg(command)
        .current_dir(dir)
        .envs(env.iter().map(|(k, v)| (k, v)))
        .env_remove("ANTHROPIC_API_KEY")
        .output()
        .map_err(|e| err(format!("could not run `{command}`: {e}")))
}

/// Run `sh -c` in a folder and return what it printed, whether it passed or not.
fn sh_output(dir: &str, command: &str, env: &[(String, String)]) -> Result<CommandOutput, EngineError> {
    let out = shell(dir, command, env)?;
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
            fetch_base(repo, base_branch);
            // `--no-track`: the card's branch must not push to, or pull from, the base.
            git(repo, &["worktree", "add", "--no-track", "-b", &branch, &path_s, &base_ref(repo, base_branch)])?
        };
        if !out.status.success() {
            return Err(err(stderr(&out)));
        }
        Ok(WorktreeInfo { path: path_s, branch })
    }

    fn run_command(&self, worktree: &str, command: &str, env: &[(String, String)]) -> Result<(), EngineError> {
        let out = shell(worktree, command, env)?;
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
        let range = format!("{}...HEAD", base_ref(worktree, base_branch));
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

    fn run_on_clean_base(
        &self,
        worktree: &str,
        base_branch: &str,
        command: &str,
        env: &[(String, String)],
    ) -> Result<CommandOutput, EngineError> {
        let base = BaseCheckout::new(worktree, base_branch, "clean")?;
        sh_output(&base.dir(), command, env)
    }

    fn run_on_base(
        &self,
        worktree: &str,
        base_branch: &str,
        overlay: &[String],
        command: &str,
        env: &[(String, String)],
    ) -> Result<CommandOutput, EngineError> {
        let base = BaseCheckout::new(worktree, base_branch, "base")?;
        for file in overlay {
            if file.starts_with('/') || file.split('/').any(|p| p == "..") {
                return Err(err(format!("{file} is outside the worktree")));
            }
            let to = base.path.join(file);
            if let Some(dir) = to.parent() {
                std::fs::create_dir_all(dir).map_err(|e| err(format!("could not copy {file}: {e}")))?;
            }
            std::fs::copy(Path::new(worktree).join(file), &to).map_err(|e| err(format!("could not copy {file}: {e}")))?;
        }
        base.borrow_modules();
        sh_output(&base.dir(), command, env)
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
        let base = BaseCheckout::new(worktree, base_branch, "perf")?;
        base.borrow_modules();
        let dir = base.dir();
        let built = sh_output(&dir, build, env)?;
        let mut runs = vec![];
        if built.success {
            for _ in 0..count {
                let one = sh_output(&dir, measure, env)?;
                let ok = one.success;
                runs.push(one);
                if !ok {
                    break;
                }
            }
        }
        Ok(SeriesOutput { build: built, runs })
    }

    fn branch_state(&self, worktree: &str, base_branch: &str) -> Result<BranchState, EngineError> {
        let status = git(worktree, &["status", "--porcelain"])?;
        if !status.status.success() {
            return Err(err(stderr(&status)));
        }
        let uncommitted = String::from_utf8_lossy(&status.stdout)
            .lines()
            .filter_map(|l| l.get(3..))
            .map(str::to_string)
            .collect();
        let range = format!("{}..HEAD", base_ref(worktree, base_branch));
        let count = git(worktree, &["rev-list", "--count", &range])?;
        if !count.status.success() {
            return Err(err(stderr(&count)));
        }
        let commits_ahead = String::from_utf8_lossy(&count.stdout)
            .trim()
            .parse()
            .map_err(|_| err("git did not count the branch's commits"))?;
        Ok(BranchState { uncommitted, commits_ahead })
    }

    fn merge_branch(&self, worktree: &str, branch: &str) -> Result<(), EngineError> {
        let out = git(worktree, &["merge", "--no-edit", branch])?;
        if out.status.success() {
            return Ok(());
        }
        let said = format!("{} {}", String::from_utf8_lossy(&out.stdout).trim(), stderr(&out));
        let _ = git(worktree, &["merge", "--abort"]);
        Err(err(format!("could not merge {branch} into this branch, so nothing was changed: {}", said.trim())))
    }

    fn checkout_base(&self, repo: &str, base_branch: &str) -> Result<String, EngineError> {
        Ok(add_base_checkout(repo, base_branch, "read")?.to_string_lossy().into_owned())
    }

    fn remove_checkout(&self, repo: &str, path: &str) {
        drop_checkout(repo, path);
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
        Ok((id(&base_ref(worktree, base_branch))?, id("HEAD")?))
    }

    fn capture_screenshot(
        &self,
        worktree: &str,
        base_branch: Option<&str>,
        shot: &ScreenshotRequest,
        env: &[(String, String)],
    ) -> Result<Vec<u8>, EngineError> {
        let out_file = std::env::temp_dir().join(format!("factory-board-shot-{}-{}.png", std::process::id(), nanos()));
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
                let base = BaseCheckout::new(worktree, base, "shotbase")?;
                base.borrow_modules();
                run(&base.dir())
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
    fn a_new_card_starts_from_origin_when_the_local_base_is_behind() {
        let root = std::env::temp_dir().join(format!("factory-board-test-{}-{}", std::process::id(), nanos()));
        std::fs::create_dir_all(&root).unwrap();
        let at = |name: &str| root.join(name).to_string_lossy().into_owned();
        let run = |dir: &str, args: &[&str]| {
            let mut all = vec!["-c", "user.name=t", "-c", "user.email=t@example.com", "-c", "commit.gpgsign=false"];
            all.extend_from_slice(args);
            let out = git(dir, &all).unwrap();
            assert!(out.status.success(), "{args:?}: {}", stderr(&out));
            String::from_utf8_lossy(&out.stdout).trim().to_string()
        };
        let (upstream, repo) = (at("upstream"), at("repo"));
        run(&at(""), &["init", "-q", "-b", "develop", &upstream]);
        run(&upstream, &["commit", "-q", "--allow-empty", "-m", "one"]);
        run(&at(""), &["clone", "-q", &upstream, &repo]);
        run(&upstream, &["commit", "-q", "--allow-empty", "-m", "two"]);

        let info = GitWorktrees.create(&repo, 1, "develop").unwrap();
        assert_eq!(run(&info.path, &["log", "-1", "--format=%s"]), "two");

        // Unpushed work on the local base is kept.
        run(&repo, &["merge", "-q", "--ff-only", "origin/develop"]);
        run(&repo, &["commit", "-q", "--allow-empty", "-m", "unpushed"]);
        let info = GitWorktrees.create(&repo, 2, "develop").unwrap();
        assert_eq!(run(&info.path, &["log", "-1", "--format=%s"]), "unpushed");
        let _ = std::fs::remove_dir_all(&root);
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
    fn branch_state_sees_uncommitted_files_and_commits() {
        let tmp = std::env::temp_dir().join(format!("fb-state-{}-{}", std::process::id(), nanos()));
        std::fs::create_dir_all(&tmp).unwrap();
        let dir = tmp.to_string_lossy().into_owned();
        let run = |c: &str| assert!(shell(&dir, c, &[]).unwrap().status.success(), "{c}");
        run("git init -q -b main && git config user.email t@t.test && git config user.name t");
        run("echo a > a && git add a && git commit -qm a && git checkout -qb work");
        run("echo b > b && git add b && git commit -qm b && echo c > c");
        let state = GitWorktrees.branch_state(&dir, "main").unwrap();
        assert_eq!(state, BranchState { uncommitted: vec!["c".into()], commits_ahead: 1 });
        std::fs::remove_dir_all(&tmp).unwrap();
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
