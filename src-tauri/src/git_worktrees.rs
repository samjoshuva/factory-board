//! The real worktree adapter: `git worktree` for the card's folder and branch, `sh -c` for the
//! project's setup and teardown commands. Worktrees live beside the repo, never inside it:
//! `<parent>/<repo-name>-worktrees/card-<n>`, on branch `factory/card-<n>`.

use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicU64, Ordering};

use factory_board_engine::ports::{
    BranchState, CommandEnv, CommandOutput, Sandbox, ScreenshotRequest, SeriesOutput, WorktreeInfo, Worktrees,
};
use factory_board_engine::config::MergeMethod;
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

/// Run git and give back what it printed, or what it complained of.
fn said(dir: &str, args: &[&str]) -> Result<String, EngineError> {
    let out = git(dir, args)?;
    let stdout = String::from_utf8_lossy(&out.stdout).trim().to_string();
    if out.status.success() {
        return Ok(stdout);
    }
    Err(err(format!("{stdout} {}", stderr(&out)).trim().to_string()))
}

/// Put each branch on top of the checkout's HEAD and return the commit that results.
fn merge_each(dir: &str, branches: &[(String, String)], method: MergeMethod) -> Result<String, EngineError> {
    for (branch, message) in branches {
        let done = match method {
            MergeMethod::Merge => said(dir, &["merge", "--no-ff", "-m", message, branch]),
            MergeMethod::Squash => said(dir, &["merge", "--squash", branch]).and_then(|_| {
                // A branch that changes nothing leaves nothing to commit.
                match said(dir, &["diff", "--cached", "--quiet"]) {
                    Ok(out) => Ok(out),
                    Err(_) => said(dir, &["commit", "-m", message]),
                }
            }),
            MergeMethod::Rebase => said(dir, &["rev-parse", "HEAD"]).and_then(|head| {
                let tip = said(dir, &["rev-parse", "--verify", branch])?;
                said(dir, &["rebase", &head, &tip])
            }),
        };
        done.map_err(|e| err(format!("{branch} does not merge cleanly: {e}")))?;
    }
    said(dir, &["rev-parse", "HEAD"])
}

/// The folder that has this branch checked out, if any.
fn checked_out_at(repo: &str, branch_ref: &str) -> Result<Option<String>, EngineError> {
    let list = said(repo, &["worktree", "list", "--porcelain"])?;
    let mut folder = None;
    for line in list.lines() {
        if let Some(path) = line.strip_prefix("worktree ") {
            folder = Some(path.to_string());
        } else if line.strip_prefix("branch ") == Some(branch_ref) {
            return Ok(folder);
        }
    }
    Ok(None)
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
/// The `sandbox-runtime` program. `FACTORY_BOARD_SRT` points at a copy that is not on the PATH.
fn srt_program() -> std::ffi::OsString {
    std::env::var_os("FACTORY_BOARD_SRT").unwrap_or_else(|| "srt".into())
}

/// A process with only the environment `env` allows.
fn in_env(program: impl AsRef<std::ffi::OsStr>, dir: &str, env: &CommandEnv) -> Command {
    let mut process = Command::new(program);
    process
        .current_dir(dir)
        .env_clear()
        .envs(env.inherit.iter().filter_map(|name| std::env::var_os(name).map(|v| (name, v))))
        .envs(env.vars.iter().map(|(k, v)| (k, v)));
    process
}

/// What one sandboxed command needs on disk: its settings, where it cannot change them, and a
/// temporary folder of its own. Removed when dropped.
struct SandboxFiles {
    settings: PathBuf,
    tmp: PathBuf,
}

impl SandboxFiles {
    fn new(dir: &str, sandbox: &Sandbox) -> Result<Self, EngineError> {
        let failed = |e: std::io::Error| err(format!("could not prepare the sandbox: {e}"));
        // Short: tools put Unix sockets in a temp folder, and those paths have a small limit.
        static NEXT: AtomicU64 = AtomicU64::new(0);
        let name = format!("fbs-{}-{}", std::process::id(), NEXT.fetch_add(1, Ordering::Relaxed));
        // The system's temp folder is a link on macOS, and the sandbox matches real paths.
        let base = std::env::temp_dir().canonicalize().map_err(failed)?;
        let files = Self { settings: base.join(format!("{name}.json")), tmp: base.join(name) };
        std::fs::create_dir_all(&files.tmp).map_err(failed)?;
        let own = Path::new(dir).canonicalize().map_err(failed)?;
        let mut write = vec![own.to_string_lossy().into_owned(), files.tmp.to_string_lossy().into_owned()];
        write.extend(sandbox.write.iter().cloned());
        let settings = serde_json::json!({
            "network": {
                "allowedDomains": sandbox.domains,
                "deniedDomains": [],
                "allowLocalBinding": true,
                "allowUnixSockets": sandbox.unix_sockets,
            },
            "filesystem": {
                "denyRead": sandbox.deny_read,
                "allowWrite": write,
                // The board runs git here unsandboxed, so a command may not repoint it.
                "denyWrite": [own.join(".git")],
            },
        });
        std::fs::write(&files.settings, settings.to_string()).map_err(failed)?;
        Ok(files)
    }

    fn command(&self, dir: &str, command: &str, env: &CommandEnv) -> Command {
        let mut process = in_env(srt_program(), dir, env);
        // Set inside the sandbox: `srt` itself keeps the usual folder for its own sockets.
        let tmp = self.tmp.to_string_lossy().replace('\'', "'\\''");
        process.arg("--settings").arg(&self.settings).arg("-c").arg(format!("export TMPDIR='{tmp}'\n{command}"));
        process
    }
}

impl Drop for SandboxFiles {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.settings);
        let _ = std::fs::remove_dir_all(&self.tmp);
    }
}

fn shell(dir: &str, command: &str, env: &CommandEnv) -> Result<std::process::Output, EngineError> {
    let failed = |e: std::io::Error| EngineError::Environment(format!("could not run `{command}`: {e}."));
    let Some(sandbox) = env.sandbox_for(command) else {
        return in_env("sh", dir, env).arg("-c").arg(command).output().map_err(failed);
    };
    let files = SandboxFiles::new(dir, sandbox)?;
    // Told apart from the command's own failure: a sandbox that cannot start runs nothing.
    let cannot = |why: String| {
        EngineError::Environment(format!(
            "the sandbox could not start, so `{command}` was not run: {why}. Fix: npm install -g @anthropic-ai/sandbox-runtime@0.0.83"
        ))
    };
    let probe = files.command(dir, "true", env).output().map_err(|e| cannot(e.to_string()))?;
    if !probe.status.success() {
        return Err(cannot(stderr(&probe)));
    }
    files.command(dir, command, env).output().map_err(failed)
}

/// Whether anything answers HTTP at `url` (any status counts: the app is up).
fn answers(url: &str) -> bool {
    match ureq::get(url).timeout(std::time::Duration::from_secs(2)).call() {
        Ok(_) | Err(ureq::Error::Status(..)) => true,
        Err(_) => false,
    }
}

/// Stop a server and everything it started: the whole process group, whatever state it is in.
struct ServerGroup(std::process::Child);

impl Drop for ServerGroup {
    fn drop(&mut self) {
        let _ = Command::new("kill").args(["-KILL", &format!("-{}", self.0.id())]).output();
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

/// Start `serve` in `dir` (sandboxed like any command, in its own process group), wait for
/// `ready_url`, call `run`, and stop the group on every path.
fn serve_and_run(
    dir: &str,
    serve: &str,
    ready_url: &str,
    timeout_secs: u64,
    env: &CommandEnv,
    run: &mut dyn FnMut(&str) -> Result<(), EngineError>,
) -> Result<(), EngineError> {
    use std::os::unix::process::CommandExt;
    let log_path = std::env::temp_dir().join(format!("factory-board-serve-{}-{}.log", std::process::id(), nanos()));
    let log = std::fs::File::create(&log_path).map_err(|e| err(format!("could not keep the server's output: {e}")))?;
    let log_err = log.try_clone().map_err(|e| err(format!("could not keep the server's output: {e}")))?;
    let failed = |e: std::io::Error| EngineError::Environment(format!("could not start `{serve}`: {e}."));
    // Held until the server is stopped: it removes the sandbox's files when dropped.
    let files;
    let mut process = match env.sandbox_for(serve) {
        None => {
            let mut p = in_env("sh", dir, env);
            p.arg("-c").arg(serve);
            p
        }
        Some(sandbox) => {
            files = SandboxFiles::new(dir, sandbox)?;
            files.command(dir, serve, env)
        }
    };
    process.stdout(log).stderr(log_err).process_group(0);
    let mut child = ServerGroup(process.spawn().map_err(failed)?);
    let tail = || {
        let text = std::fs::read_to_string(&log_path).unwrap_or_default();
        let lines: Vec<&str> = text.lines().filter(|l| !l.trim().is_empty()).collect();
        lines[lines.len().saturating_sub(3)..].iter().map(|l| l.trim().chars().take(240).collect::<String>()).collect::<Vec<_>>().join(" | ")
    };
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(timeout_secs);
    let result = loop {
        if answers(ready_url) {
            break run(dir);
        }
        match child.0.try_wait() {
            Ok(Some(status)) => {
                break Err(EngineError::Environment(format!(
                    "`{serve}` ended ({status}) before {ready_url} answered: {}. Fix: make `serve` start the app and keep it running.",
                    tail()
                )))
            }
            Ok(None) => {}
            Err(e) => break Err(failed(e)),
        }
        if std::time::Instant::now() >= deadline {
            break Err(EngineError::Environment(format!(
                "{ready_url} did not answer within {timeout_secs} seconds after `{serve}`: {}. Fix: check that `serve` starts the app and that `ready_url` is the address it listens on, or raise `ready_timeout_secs`.",
                tail()
            )));
        }
        std::thread::sleep(std::time::Duration::from_millis(400));
    };
    drop(child);
    let _ = std::fs::remove_file(&log_path);
    result
}

/// Run `sh -c` in a folder and return what it printed, whether it passed or not.
fn sh_output(dir: &str, command: &str, env: &CommandEnv) -> Result<CommandOutput, EngineError> {
    let out = shell(dir, command, env)?;
    // The shell's own "command not found" (127) and "not executable" (126): the program is not
    // installed or cannot be run, which no rebuild fixes.
    let not_run = match out.status.code() {
        Some(127) => Some("ended with command not found"),
        Some(126) => Some("could not be executed"),
        _ => None,
    };
    if let Some(how) = not_run {
        return Err(EngineError::Environment(format!("`{command}` {how}: {}.", stderr(&out))));
    }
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
        // A run the app lost may have left its worktree behind, unrecorded: use it again.
        let _ = git(repo, &["worktree", "prune"]);
        if Path::new(&path_s).join(".git").exists() {
            let head = git(&path_s, &["symbolic-ref", "--quiet", "--short", "HEAD"])?;
            if head.status.success() && String::from_utf8_lossy(&head.stdout).trim() == branch {
                return Ok(WorktreeInfo { path: path_s, branch });
            }
        }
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

    fn run_command(&self, worktree: &str, command: &str, env: &CommandEnv) -> Result<(), EngineError> {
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

    fn run_check(&self, worktree: &str, command: &str, env: &CommandEnv) -> Result<CommandOutput, EngineError> {
        sh_output(worktree, command, env)
    }

    fn run_on_clean_base(
        &self,
        worktree: &str,
        base_branch: &str,
        command: &str,
        env: &CommandEnv,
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
        env: &CommandEnv,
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
        env: &CommandEnv,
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

    fn diff(&self, worktree: &str, base_branch: &str) -> Result<String, EngineError> {
        // The branch's own git settings must not hide or rewrite what it changed.
        let range = format!("{}...HEAD", base_ref(worktree, base_branch));
        let out = git(worktree, &["diff", "--no-ext-diff", "--no-textconv", "--no-color", "--text", &range])?;
        if !out.status.success() {
            return Err(err(stderr(&out)));
        }
        Ok(String::from_utf8_lossy(&out.stdout).into_owned())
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

    fn merge_into_base(
        &self,
        repo: &str,
        base_branch: &str,
        branches: &[(String, String)],
        method: MergeMethod,
    ) -> Result<(), EngineError> {
        let local = format!("refs/heads/{base_branch}");
        let old = said(repo, &["rev-parse", "--verify", &local])?;
        // Built in a checkout of its own, so a conflict leaves the founder's folder untouched.
        let checkout = add_base_checkout(repo, base_branch, "merge")?.to_string_lossy().into_owned();
        let merged = merge_each(&checkout, branches, method);
        drop_checkout(repo, &checkout);
        let new = merged?;
        if said(repo, &["merge-base", "--is-ancestor", &old, &new]).is_err() {
            return Err(err(format!(
                "your local {base_branch} and origin/{base_branch} have diverged. Fix: bring them together, then merge."
            )));
        }
        match checked_out_at(repo, &local)? {
            // Fast-forward only: git refuses rather than overwrite uncommitted work.
            Some(folder) => said(&folder, &["merge", "--ff-only", "--quiet", &new])
                .map_err(|e| err(format!("could not move {base_branch} in {folder}: {e}")))?,
            None => said(repo, &["update-ref", &local, &new, &old])?,
        };
        Ok(())
    }

    fn main_branch(&self, repo: &str) -> Result<Option<String>, EngineError> {
        let name = |args: &[&str]| said(repo, args).ok().filter(|s| !s.is_empty());
        let remote = name(&["symbolic-ref", "--short", "refs/remotes/origin/HEAD"]);
        Ok(remote
            .and_then(|r| r.strip_prefix("origin/").map(String::from))
            .or_else(|| name(&["symbolic-ref", "--short", "HEAD"])))
    }

    fn branches(&self, repo: &str) -> Result<Vec<String>, EngineError> {
        let all = said(repo, &["for-each-ref", "--format=%(refname)", "refs/heads", "refs/remotes/origin"])?;
        let name = |r: &str| r.strip_prefix("refs/heads/").or_else(|| r.strip_prefix("refs/remotes/origin/")).map(String::from);
        Ok(all.lines().filter_map(name).filter(|b| b != "HEAD").collect())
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
        env: &CommandEnv,
    ) -> Result<Vec<u8>, EngineError> {
        let out_dir = std::env::temp_dir().join(format!("factory-board-shot-{}-{}", std::process::id(), nanos()));
        std::fs::create_dir_all(&out_dir).map_err(|e| err(format!("could not make a folder for the capture: {e}")))?;
        let out_dir = out_dir.canonicalize().map_err(|e| err(format!("could not make a folder for the capture: {e}")))?;
        let out_file = out_dir.join("shot.png");
        let mut vars = env.clone();
        if let Some(sandbox) = &mut vars.sandbox {
            // The capture writes its picture here, so give it a folder of its own to write.
            sandbox.write.push(out_dir.to_string_lossy().into_owned());
        }
        vars.vars.push(("FACTORY_SHOT_OUT".into(), out_file.to_string_lossy().into()));
        vars.vars.push(("FACTORY_SHOT_URL".into(), shot.url.clone()));
        vars.vars.push(("FACTORY_SHOT_VIEWPORT".into(), shot.viewport.clone()));
        vars.vars.push(("FACTORY_SHOT_THEME".into(), shot.theme.clone()));
        vars.vars.push(("FACTORY_SHOT_ROLE".into(), shot.role.clone()));
        if let Some(v) = &shot.serve {
            vars.vars.push(("FACTORY_SHOT_SERVE".into(), v.clone()));
        }
        if let Some(v) = &shot.seed {
            vars.vars.push(("FACTORY_SHOT_SEED".into(), v.clone()));
        }
        let run = |dir: &str| -> Result<Vec<u8>, EngineError> {
            let out = sh_output(dir, &shot.command, &vars)?;
            if !out.success {
                let lines: Vec<&str> = out.output.lines().filter(|l| !l.trim().is_empty()).collect();
                // The cause is usually the first error line, and the last lines hold the exit detail.
                // Keep both, each line cut short, so a long object dump cannot hide the cause.
                let short = |l: &str| l.trim().chars().take(240).collect::<String>();
                let shown = if lines.len() > 8 {
                    let head = lines[..3].iter().map(|l| short(l));
                    let tail = lines[lines.len() - 3..].iter().map(|l| short(l));
                    head.chain(std::iter::once("...".to_string())).chain(tail).collect::<Vec<_>>()
                } else {
                    lines.iter().map(|l| short(l)).collect()
                };
                return Err(err(format!("the capture command `{}` failed: {}", shot.command, shown.join(" | "))));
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
        let _ = std::fs::remove_dir_all(&out_dir);
        result
    }

    fn with_served_app(
        &self,
        worktree: &str,
        base_branch: Option<&str>,
        serve: &str,
        ready_url: &str,
        timeout_secs: u64,
        env: &CommandEnv,
        run: &mut dyn FnMut(&str) -> Result<(), EngineError>,
    ) -> Result<(), EngineError> {
        match base_branch {
            None => serve_and_run(worktree, serve, ready_url, timeout_secs, env, run),
            Some(base) => {
                let base = BaseCheckout::new(worktree, base, "serve")?;
                base.borrow_modules();
                serve_and_run(&base.dir(), serve, ready_url, timeout_secs, env, run)
            }
        }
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

    fn test_env() -> CommandEnv {
        CommandEnv { inherit: vec!["PATH".into(), "HOME".into()], ..Default::default() }
    }

    #[test]
    fn a_served_app_is_waited_for_used_and_always_stopped() {
        let dir = std::env::temp_dir().join(format!("fb-serve-{}", nanos()));
        std::fs::create_dir_all(&dir).unwrap();
        let d = dir.to_str().unwrap();
        let port = 20000 + (nanos() % 20000) as u16;
        let url = format!("http://127.0.0.1:{port}/");
        let mut seen = false;
        serve_and_run(d, &format!("python3 -m http.server {port} --bind 127.0.0.1"), &url, 20, &test_env(), &mut |_| {
            seen = answers(&url);
            Err(err("run failed"))
        })
        .unwrap_err();
        assert!(seen, "the server answered while run was called");
        std::thread::sleep(std::time::Duration::from_millis(300));
        assert!(!answers(&url), "the server was stopped even though run failed");
        let e = serve_and_run(d, "sleep 30", "http://127.0.0.1:1/", 1, &test_env(), &mut |_| Ok(())).unwrap_err();
        assert!(matches!(e, EngineError::Environment(_)) && e.to_string().contains("Fix:"), "{e}");
        let _ = std::fs::remove_dir_all(dir);
    }

    /// Needs the real `sandbox-runtime`: `FACTORY_BOARD_SRT=<path to srt> cargo test -- --ignored`.
    #[test]
    #[ignore]
    fn a_sandboxed_command_stays_in_its_folder() {
        let home = std::env::var("HOME").unwrap();
        let root = Path::new(&home).join(format!(".factory-board-test-{}-{}", std::process::id(), nanos()));
        std::fs::create_dir_all(root.join("card")).unwrap();
        let dir = root.join("card").to_string_lossy().into_owned();
        let mut env = test_env();
        env.sandbox = Some(Sandbox { deny_read: vec!["~/.ssh".into()], ..Default::default() });

        let out = GitWorktrees
            .run_check(
                &dir,
                "echo ok > in && cat in; echo x > ../out || echo no-write; ls ~/.ssh >/dev/null || echo no-ssh; \
                 curl -sm5 https://example.com >/dev/null || echo no-net; echo t > \"$TMPDIR/t\" && echo tmp; exit 3",
                &env,
            )
            .unwrap();
        for word in ["ok", "no-write", "no-ssh", "no-net", "tmp"] {
            assert!(out.output.lines().any(|l| l == word), "{word} missing: {}", out.output);
        }
        assert!(!out.success, "the command's exit code is kept");
        assert!(!root.join("out").exists());

        env.sandbox.as_mut().unwrap().unsandboxed = vec!["echo x > ../out".into()];
        assert!(GitWorktrees.run_check(&dir, "echo x > ../out", &env).unwrap().success);
        assert!(root.join("out").exists());

        env.sandbox.as_mut().unwrap().domains = vec!["not a domain".into()];
        let e = GitWorktrees.run_check(&dir, "echo hi", &env).unwrap_err();
        assert!(e.to_string().contains("sandbox could not start"), "{e}");
        std::fs::remove_dir_all(&root).unwrap();
    }

    #[test]
    fn a_command_sees_only_the_variables_it_is_given() {
        // Cargo sets this for the test process, so the board's environment has it.
        let name = "CARGO_MANIFEST_DIR";
        let dir = std::env::temp_dir();
        let dir = dir.to_str().unwrap();
        let ask = format!("echo \"[${name}]\"");
        let without = GitWorktrees.run_check(dir, &ask, &test_env()).unwrap();
        assert_eq!(without.output.trim(), "[]");
        let mut env = test_env();
        env.inherit.push(name.into());
        let with = GitWorktrees.run_check(dir, &ask, &env).unwrap();
        assert_ne!(with.output.trim(), "[]");
    }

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
    fn a_worktree_left_by_a_lost_run_is_used_again_and_a_deleted_one_is_remade() {
        let root = std::env::temp_dir().join(format!("fb-reuse-{}-{}", std::process::id(), nanos()));
        let repo = root.join("repo");
        std::fs::create_dir_all(&repo).unwrap();
        let repo = repo.to_string_lossy().into_owned();
        let run = |c: &str| assert!(shell(&repo, c, &test_env()).unwrap().status.success(), "{c}");
        run("git init -q -b main && git config user.email t@t.test && git config user.name t && git commit -q --allow-empty -m a");

        let first = GitWorktrees.create(&repo, 5, "main").unwrap();
        std::fs::write(Path::new(&first.path).join("wip"), "half done").unwrap();
        // The app closed before recording it: the folder and its work are still there.
        assert_eq!(GitWorktrees.create(&repo, 5, "main").unwrap().path, first.path);
        assert!(Path::new(&first.path).join("wip").exists());

        // Someone deleted the folder by hand: git still lists it, which must not block.
        std::fs::remove_dir_all(&first.path).unwrap();
        assert!(Path::new(&GitWorktrees.create(&repo, 5, "main").unwrap().path).join(".git").exists());
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn a_failing_command_reports_its_status_and_output() {
        let dir = std::env::temp_dir();
        let e = GitWorktrees
            .run_command(dir.to_str().unwrap(), "echo nope >&2; exit 3", &test_env())
            .unwrap_err();
        assert!(e.to_string().contains("nope"), "{e}");
    }

    #[test]
    fn a_check_reports_its_output_and_failure_as_an_answer() {
        let dir = std::env::temp_dir();
        let out = GitWorktrees.run_check(dir.to_str().unwrap(), "echo hello; echo bad >&2; exit 2", &test_env()).unwrap();
        assert!(!out.success);
        assert!(out.output.contains("hello") && out.output.contains("bad"), "{}", out.output);
    }

    #[test]
    fn a_command_the_shell_cannot_execute_could_not_start() {
        let dir = std::env::temp_dir().join(format!("factory-board-noexec-{}-{}", std::process::id(), nanos()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("e2e.sh"), "#!/bin/sh\nexit 0\n").unwrap();

        let e = GitWorktrees.run_check(dir.to_str().unwrap(), "./e2e.sh", &test_env()).unwrap_err();

        assert!(matches!(e, EngineError::Environment(_)), "{e:?}");
        assert!(e.to_string().contains("could not be executed"), "{e}");
        std::fs::remove_dir_all(&dir).unwrap();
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
        let e = GitWorktrees.capture_screenshot(d, None, &shot("echo playwright missing >&2; exit 1"), &test_env()).unwrap_err();
        assert!(e.to_string().contains("playwright missing"), "{e}");
        let bytes = GitWorktrees
            .capture_screenshot(d, None, &shot("printf \"$FACTORY_SHOT_THEME\" > \"$FACTORY_SHOT_OUT\""), &test_env())
            .unwrap();
        assert_eq!(bytes, b"dark");
    }

    #[test]
    fn merging_into_the_base_moves_it_or_changes_nothing() {
        for (method, checked_out) in [MergeMethod::Squash, MergeMethod::Merge, MergeMethod::Rebase]
            .into_iter()
            .flat_map(|m| [(m, true), (m, false)])
        {
            let tmp = std::env::temp_dir().join(format!("fb-merge-{}-{}", std::process::id(), nanos()));
            std::fs::create_dir_all(&tmp).unwrap();
            let dir = tmp.to_string_lossy().into_owned();
            let run = |c: &str| assert!(shell(&dir, c, &test_env()).unwrap().status.success(), "{c}");
            run("git init -q -b main && git config user.email t@t.test && git config user.name t");
            run("echo a > a && git add a && git commit -qm a");
            run("git checkout -qb work && echo b > b && git add b && git commit -qm b");
            run("git checkout -qb clash main && echo other > b && git add b && git commit -qm clash");
            run(if checked_out { "git checkout -q main && echo loose > loose" } else { "git checkout -q work" });
            let on_main = |file: &str| said(&dir, &["show", &format!("main:{file}")]);
            let branches = |b: &str| [(b.to_string(), "Land it".to_string())];

            GitWorktrees.merge_into_base(&dir, "main", &branches("work"), method).unwrap();
            assert_eq!(on_main("b").unwrap(), "b", "{method:?} {checked_out}");
            let after = said(&dir, &["rev-parse", "main"]).unwrap();

            assert!(GitWorktrees.merge_into_base(&dir, "main", &branches("clash"), method).is_err());
            assert_eq!(said(&dir, &["rev-parse", "main"]).unwrap(), after, "a conflict moves nothing");
            if checked_out {
                assert!(tmp.join("b").exists() && tmp.join("loose").exists(), "the folder follows and keeps its own work");
                assert_eq!(said(&dir, &["status", "--porcelain"]).unwrap(), "?? loose");
            }
            std::fs::remove_dir_all(&tmp).unwrap();
        }
    }

    #[test]
    fn branch_state_sees_uncommitted_files_and_commits() {
        let tmp = std::env::temp_dir().join(format!("fb-state-{}-{}", std::process::id(), nanos()));
        std::fs::create_dir_all(&tmp).unwrap();
        let dir = tmp.to_string_lossy().into_owned();
        let run = |c: &str| assert!(shell(&dir, c, &test_env()).unwrap().status.success(), "{c}");
        run("git init -q -b main && git config user.email t@t.test && git config user.name t");
        run("echo a > a && git add a && git commit -qm a && git checkout -qb work");
        run("echo b > b && git add b && git commit -qm b && echo c > c");
        let state = GitWorktrees.branch_state(&dir, "main").unwrap();
        assert_eq!(state, BranchState { uncommitted: vec!["c".into()], commits_ahead: 1 });
        std::fs::remove_dir_all(&tmp).unwrap();
    }

    #[test]
    fn the_diff_shows_committed_work_even_when_the_branch_marks_it_binary() {
        let tmp = std::env::temp_dir().join(format!("fb-diff-{}-{}", std::process::id(), nanos()));
        std::fs::create_dir_all(&tmp).unwrap();
        let dir = tmp.to_string_lossy().into_owned();
        let run = |c: &str| assert!(shell(&dir, c, &test_env()).unwrap().status.success(), "{c}");
        run("git init -q -b main && git config user.email t@t.test && git config user.name t");
        run("echo a > a && git add a && git commit -qm a && git checkout -qb work");
        run("printf '* -diff\\n' > .gitattributes && echo hidden-line > b && git add . && git commit -qm b && echo loose > c");
        let patch = GitWorktrees.diff(&dir, "main").unwrap();
        assert!(patch.contains("+hidden-line"), "{patch}");
        assert!(!patch.contains("loose"), "only commits reach the pull request: {patch}");
        std::fs::remove_dir_all(&tmp).unwrap();
    }

    #[test]
    fn commands_see_the_card_variables() {
        let dir = std::env::temp_dir();
        GitWorktrees
            .run_command(
                dir.to_str().unwrap(),
                "test \"$FACTORY_DB_NAME\" = factory_card_3",
                &CommandEnv { vars: vec![("FACTORY_DB_NAME".into(), "factory_card_3".into())], ..test_env() },
            )
            .unwrap();
    }
}
