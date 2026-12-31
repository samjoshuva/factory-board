//! The real worktree adapter: `git worktree` for the card's folder and branch, `sh -c` for the
//! project's setup and teardown commands. Worktrees live beside the repo, never inside it:
//! `<parent>/<repo-name>-worktrees/card-<n>`, on branch `factory/card-<n>`.

use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicU64, Ordering};

use factory_board_engine::ports::{
    BranchState, CommandEnv, CommandOutput, Sandbox, ScreenshotRequest, WorktreeInfo, Worktrees,
};
use factory_board_engine::config::{MergeMethod, Service};
use factory_board_engine::{CardId, EngineError};

pub struct GitWorktrees;

fn err(msg: impl Into<String>) -> EngineError {
    EngineError::Invalid(msg.into())
}

fn worktree_path(repo: &str, name_of_card: &str) -> Result<PathBuf, EngineError> {
    let repo = Path::new(repo);
    let name = repo
        .file_name()
        .and_then(|n| n.to_str())
        .ok_or_else(|| err(format!("{} is not a repo folder", repo.display())))?;
    let parent = repo.parent().ok_or_else(|| err("the repo folder has no parent folder"))?;
    Ok(parent.join(format!("{name}-worktrees")).join(format!("card-{name_of_card}")))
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

    /// Installed dependencies are not in git, so copy the card's for commands to run. A copy and
    /// not a link: in a monorepo `node_modules` links to the repo's own packages by relative path,
    /// and through a link those would be the card's changed ones, not the base branch's.
    fn copy_modules(&self) {
        for dir in module_folders(Path::new(self.worktree)) {
            let to = self.path.join(&dir);
            if !to.exists() && to.parent().is_some_and(Path::exists) {
                copy_tree(&Path::new(self.worktree).join(&dir), &to);
            }
        }
    }
}

/// Every `node_modules` of a repo, relative to it: its own and its packages'.
fn module_folders(root: &Path) -> Vec<PathBuf> {
    fn look(root: &Path, at: &Path, depth: u32, out: &mut Vec<PathBuf>) {
        let Ok(entries) = std::fs::read_dir(root.join(at)) else { return };
        for entry in entries.flatten().filter(|e| e.file_type().is_ok_and(|t| t.is_dir())) {
            let name = entry.file_name();
            if name == "node_modules" {
                out.push(at.join(name));
            } else if depth > 0 && name != "target" && !name.to_string_lossy().starts_with('.') {
                look(root, &at.join(name), depth - 1, out);
            }
        }
    }
    let mut out = vec![];
    look(root, Path::new(""), 3, &mut out);
    out
}

/// Copy a folder as it is, links included. Copy-on-write where the disk can, so it costs little.
fn copy_tree(from: &Path, to: &Path) {
    #[cfg(target_os = "macos")]
    {
        use std::os::unix::ffi::OsStrExt;
        let c = |p: &Path| std::ffi::CString::new(p.as_os_str().as_bytes());
        if let (Ok(from), Ok(to)) = (c(from), c(to)) {
            // SAFETY: both are valid C strings for the length of the call.
            if unsafe { libc::clonefile(from.as_ptr(), to.as_ptr(), 0) } == 0 {
                return;
            }
        }
    }
    #[cfg(unix)]
    {
        let mut cp = Command::new("cp");
        cp.arg("-R");
        if cfg!(target_os = "linux") {
            cp.arg("--reflink=auto");
        }
        let _ = cp.arg(from).arg(to).output();
    }
    #[cfg(windows)]
    copy_files(from, to);
}

/// Links are copied as what they point to, and a loop of them ends where the path gets too long.
#[cfg(windows)]
fn copy_files(from: &Path, to: &Path) {
    if from.is_dir() {
        let _ = std::fs::create_dir_all(to);
        for entry in std::fs::read_dir(from).into_iter().flatten().flatten() {
            copy_files(&entry.path(), &to.join(entry.file_name()));
        }
    } else {
        let _ = std::fs::copy(from, to);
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
    let mut process = Command::new(crate::platform::program(program));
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

/// How long the output of an ended command may stay open before what still holds it is stopped.
const OUTPUT_GRACE: std::time::Duration = std::time::Duration::from_secs(10);

/// Run a process to its end and capture what it printed, as `Command::output` does, but in its
/// own group and for no longer than `env` allows: past that the whole group is stopped.
fn output_in_time(mut process: Command, command: &str, env: &CommandEnv) -> Result<std::process::Output, EngineError> {
    use std::io::Read;
    use std::process::Stdio;
    use std::sync::{Arc, Mutex};
    use std::time::Instant;

    let failed = |e: std::io::Error| EngineError::Environment(format!("could not run `{command}`: {e}."));
    crate::platform::own_group(&mut process).stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::piped());
    let mut child = process.spawn().map_err(failed)?;

    // Read while it runs: a full pipe would stall it, and a time-out reports what it had said.
    let (done, ended) = std::sync::mpsc::channel();
    let collect = |mut pipe: Box<dyn Read + Send>| {
        let text = Arc::new(Mutex::new(Vec::new()));
        let (into, done) = (text.clone(), done.clone());
        std::thread::spawn(move || {
            let mut chunk = [0u8; 8192];
            while let Ok(n @ 1..) = pipe.read(&mut chunk) {
                into.lock().unwrap_or_else(|e| e.into_inner()).extend_from_slice(&chunk[..n]);
            }
            let _ = done.send(());
        });
        text
    };
    let stdout = collect(Box::new(child.stdout.take().expect("piped")));
    let stderr = collect(Box::new(child.stderr.take().expect("piped")));

    let deadline = env.time_limit.map(|limit| Instant::now() + limit);
    let mut group = ServerGroup::new(child);
    let mut exited: Option<(std::process::ExitStatus, Instant)> = None;
    let mut open = 2;
    let status = loop {
        if exited.is_none() {
            exited = group.0.try_wait().map_err(failed)?.map(|status| (status, Instant::now()));
        }
        if ended.recv_timeout(std::time::Duration::from_millis(20)).is_ok() {
            open -= 1;
        }
        match exited {
            Some((status, _)) if open == 0 => break Some(status),
            // Something it left running holds the output open.
            Some((status, at)) if at.elapsed() >= OUTPUT_GRACE => break Some(status),
            _ if deadline.is_some_and(|d| Instant::now() >= d) => break exited.map(|(status, _)| status),
            _ => {}
        }
    };
    if open == 0 {
        // Ended by itself: what it started in the background, with its output elsewhere, stays.
        // Already waited on, its pipes taken: nothing is left to free.
        std::mem::forget(group);
    } else {
        drop(group);
    }

    let take = |text: Arc<Mutex<Vec<u8>>>| std::mem::take(&mut *text.lock().unwrap_or_else(|e| e.into_inner()));
    let (stdout, stderr) = (take(stdout), take(stderr));
    let Some(status) = status else {
        let limit = env.time_limit.unwrap_or_default().as_secs();
        let limit = if limit % 60 == 0 { format!("{} minutes", limit / 60) } else { format!("{limit} seconds") };
        let mut said = String::from_utf8_lossy(&stdout).into_owned();
        said.push_str(&String::from_utf8_lossy(&stderr));
        let lines: Vec<&str> = said.lines().filter(|l| !l.trim().is_empty()).collect();
        let last: String = lines[lines.len().saturating_sub(3)..].iter().map(|l| l.trim().chars().take(240).collect::<String>()).collect::<Vec<_>>().join(" | ");
        let last = if last.is_empty() { "It printed nothing.".to_string() } else { format!("Last output: {last}.") };
        return Err(EngineError::TimedOut(format!(
            "`{command}` ran longer than {limit} and was stopped. {last} Fix: find why it does not end, or raise command_minutes under [limits] in the Codebase file."
        )));
    };
    Ok(std::process::Output { status, stdout, stderr })
}

fn shell(dir: &str, command: &str, env: &CommandEnv) -> Result<std::process::Output, EngineError> {
    let Some(sandbox) = env.sandbox_for(command) else {
        let mut process = in_env("sh", dir, env);
        process.arg("-c").arg(command);
        return output_in_time(process, command, env);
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
    output_in_time(files.command(dir, command, env), command, env)
}

/// Whether anything answers HTTP at `url` (any status counts: the app is up).
fn answers(url: &str) -> bool {
    match ureq::get(url).timeout(std::time::Duration::from_secs(2)).call() {
        Ok(_) | Err(ureq::Error::Status(..)) => true,
        Err(_) => false,
    }
}

/// Stop a server and everything it started: the whole process group, whatever state it is in.
struct ServerGroup(std::process::Child, crate::platform::Group);

impl ServerGroup {
    fn new(child: std::process::Child) -> Self {
        let group = crate::platform::Group::of(&child);
        ServerGroup(child, group)
    }
}

impl Drop for ServerGroup {
    fn drop(&mut self) {
        self.1.kill();
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

/// Run a `ready` command and say whether it succeeded. One that hangs counts as not ready.
fn is_ready(dir: &str, ready: &str, env: &CommandEnv) -> Result<bool, EngineError> {
    use std::process::Stdio;
    let failed = |e: std::io::Error| EngineError::Environment(format!("could not run `{ready}`: {e}."));
    let mut process = in_env("sh", dir, env);
    crate::platform::own_group(&mut process).arg("-c").arg(ready).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null());
    let mut child = ServerGroup::new(process.spawn().map_err(failed)?);
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(10);
    while std::time::Instant::now() < deadline {
        if let Some(status) = child.0.try_wait().map_err(failed)? {
            return match status.code() {
                Some(127) => Err(EngineError::Environment(format!(
                    "`{ready}` ended with command not found. Fix: install the program it runs, or write `ready` with one that is installed."
                ))),
                _ => Ok(status.success()),
            };
        }
        std::thread::sleep(std::time::Duration::from_millis(50));
    }
    Ok(false)
}

/// Start a service that is not up and wait until it is. It outlives this call, and the app.
fn start_service(dir: &str, service: &Service, env: &CommandEnv) -> Result<(), EngineError> {
    // Two cards must not both start it: the second finds it up.
    static ONE_AT_A_TIME: std::sync::Mutex<()> = std::sync::Mutex::new(());
    let _turn = ONE_AT_A_TIME.lock().unwrap_or_else(|e| e.into_inner());
    if is_ready(dir, &service.ready, env)? {
        return Ok(());
    }
    let start = &service.start;
    let log_path = std::env::temp_dir().join(format!("factory-board-service-{}-{}.log", std::process::id(), nanos()));
    let no_log = |e: std::io::Error| err(format!("could not keep the service's output: {e}"));
    let log = std::fs::File::create(&log_path).map_err(no_log)?;
    let log_err = log.try_clone().map_err(no_log)?;
    let failed = |e: std::io::Error| EngineError::Environment(format!("could not run `{start}`: {e}."));
    let mut process = in_env("sh", dir, env);
    crate::platform::own_group(&mut process).arg("-c").arg(start).stdin(std::process::Stdio::null()).stdout(log).stderr(log_err);
    let mut child = process.spawn().map_err(failed)?;
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(service.ready_timeout_secs);
    let why = loop {
        // Asked before `ready`, so a `start` that has ended still gets one last look.
        let ended = child.try_wait().map_err(failed)?;
        if is_ready(dir, &service.ready, env)? {
            // A service in the foreground keeps running; this only collects it when it ends.
            std::thread::spawn(move || child.wait());
            let _ = std::fs::remove_file(&log_path);
            return Ok(());
        }
        if let Some(status) = ended.filter(|s| !s.success()) {
            break format!("`{start}` failed ({status})");
        }
        if std::time::Instant::now() >= deadline {
            break format!("`{}` did not succeed within {} seconds after `{start}`", service.ready, service.ready_timeout_secs);
        }
        std::thread::sleep(std::time::Duration::from_millis(400));
    };
    if matches!(child.try_wait(), Ok(None)) {
        drop(ServerGroup::new(child));
    }
    let said = last_lines_of(&log_path);
    let _ = std::fs::remove_file(&log_path);
    let said = if said.is_empty() { String::new() } else { format!(": {said}") };
    Err(EngineError::Environment(format!(
        "{why}{said}. Fix: run that command yourself to see why, then correct `start` or `ready` of \"{}\" in the Codebase file.",
        service.name
    )))
}

/// The end of a log, short enough for a card.
fn last_lines_of(path: &Path) -> String {
    let text = std::fs::read_to_string(path).unwrap_or_default();
    let lines: Vec<&str> = text.lines().filter(|l| !l.trim().is_empty()).collect();
    lines[lines.len().saturating_sub(3)..].iter().map(|l| l.trim().chars().take(240).collect::<String>()).collect::<Vec<_>>().join(" | ")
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
    // Whatever answers now is not this card's app, and its pages would prove nothing.
    if answers(ready_url) {
        return Err(EngineError::Environment(format!(
            "something else already answers at {ready_url}, so the card's own app could not be told from it. Fix: stop it, or use {{port}} in `serve`, `url` and `ready_url` so each card gets its own port."
        )));
    }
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
    crate::platform::own_group(&mut process).stdout(log).stderr(log_err);
    let mut child = ServerGroup::new(process.spawn().map_err(failed)?);
    let tail = || last_lines_of(&log_path);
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
    fn create(&self, repo: &str, _card: CardId, name: &str, base_branch: &str) -> Result<WorktreeInfo, EngineError> {
        let path = worktree_path(repo, name)?;
        let branch = format!("factory/card-{name}");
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
        base.copy_modules();
        sh_output(&base.dir(), command, env)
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

    fn head(&self, worktree: &str) -> Result<String, EngineError> {
        said(worktree, &["rev-parse", "HEAD"])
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

    fn update_base(&self, worktree: &str, base_branch: &str) -> Result<String, EngineError> {
        fetch_base(worktree, base_branch);
        Ok(base_ref(worktree, base_branch))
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
                base.copy_modules();
                run(&base.dir())
            }
        };
        let _ = std::fs::remove_dir_all(&out_dir);
        result
    }

    fn ensure_service(&self, dir: &str, service: &Service, env: &CommandEnv) -> Result<(), EngineError> {
        start_service(dir, service, env)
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
                base.copy_modules();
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

#[cfg(all(test, unix))]
mod tests {
    use super::*;

    fn test_env() -> CommandEnv {
        CommandEnv { inherit: vec!["PATH".into(), "HOME".into()], ..Default::default() }
    }

    /// The whole of Proving with real git and real commands: a plan's proof is tried on the base
    /// branch, then each criterion's own test and command are run on both sides of the change.
    #[test]
    fn a_plan_is_tried_and_each_criterion_proved_with_real_git() {
        use factory_board_engine::fakes::{Fakes, ScriptedRun};
        use factory_board_engine::{Card, Command as Do, CriterionPlan, Engine, Mover, Phase, PlanDraft, ProofKind, Status, Verdict};
        let root = std::env::temp_dir().join(format!("fb-proof-{}/repo", nanos()));
        std::fs::create_dir_all(root.join("tests")).unwrap();
        let d = root.to_str().unwrap().to_string();
        let write = |dir: &str, name: &str, text: &str| std::fs::write(Path::new(dir).join(name), text).unwrap();
        let git = |dir: &str, args: &[&str]| assert!(Command::new("git").arg("-C").arg(dir).args(args).output().unwrap().status.success(), "git {args:?}");
        write(&d, "say.sh", "echo hello\n");
        write(&d, "tests/hello.test.sh", "says_hello() { sh say.sh | grep -q hello; }\n");
        write(&d, "tests/run.sh", ". \"./$1\"\n[ -z \"$2\" ] || \"$2\"\n");
        git(&d, &["init", "-q", "-b", "main"]);
        git(&d, &["config", "user.email", "t@example.com"]);
        git(&d, &["config", "user.name", "T"]);
        git(&d, &["add", "."]);
        git(&d, &["commit", "-qm", "base"]);

        let fakes = Fakes::new();
        let file = "[repo]\nbase_branch = \"main\"\n\n[proof.behaviour]\ntest = \"sh tests/run.sh {file} {name}\"\ntest_paths = [\"tests/*.test.sh\"]\n";
        fakes.repo.put("factory.toml", file);
        {
            let mut state = fakes.store.saved.lock().unwrap();
            state.cards.push(Card { id: 7, title: "Say bye".into(), phase: Phase::new("Plan"), waiting: false, status: Status::Idle, kind: Default::default(), created_at: 0, origin: Default::default() });
            state.github.issues.entry(7).or_default().body = "## Acceptance criteria\n\n1. It says bye\n2. It still says hello first\n3. It prints two lines\n".into();
        }
        let test = |number, name: &str| CriterionPlan { number, proof: ProofKind::BehaviourOrData, test_file: Some("tests/bye.test.sh".into()), test_name: Some(name.into()), ..Default::default() };
        let command = CriterionPlan { number: 3, proof: ProofKind::Command, command: Some("sh say.sh".into()), expect: Some("two lines".into()), ..Default::default() };
        let draft = PlanDraft { summary: "Say bye too".into(), criteria: vec![test(1, "says_bye"), test(2, "says_hello_then_bye"), command], ..Default::default() };
        let seen = [(1, Verdict::Shown, "yes"), (2, Verdict::Shown, "yes"), (3, Verdict::Shown, "yes")];
        fakes.agent.scripted.lock().unwrap().extend([ScriptedRun::planning("plan", draft), ScriptedRun::clean("build", &["Built"], 0.1, 1), ScriptedRun::judging(&seen, 0.0)]);
        let mut ports = fakes.ports(100);
        ports.worktrees = std::sync::Arc::new(GitWorktrees);
        ports.folders = std::sync::Arc::new(crate::card_folders::FsCardFolders);
        ports.try_plans = true;
        let mut engine = Engine::new(ports).unwrap();

        engine.dispatch(Do::PlanCard { card: 7, repo: d.clone() }).unwrap();
        for job in engine.take_ready_jobs().jobs {
            let report = job.execute(&mut |_| {}, &mut |_| vec![]);
            engine.finish_job_alone(&job, report).unwrap();
        }
        let tried = engine.card_page(7).unwrap().plan_try.unwrap();
        assert!(!tried.trying && tried.stops.is_empty() && tried.shown.is_empty(), "{tried:?}");
        engine.dispatch(Do::ApprovePlan { card: 7 }).unwrap();
        engine.dispatch(Do::StartRun { card: 7, repo: d.clone(), prompt: None }).unwrap();
        let worktree = engine.state().runs[&7].worktree.clone().unwrap();
        write(&worktree, "say.sh", "echo hello\necho bye\n");
        write(&worktree, "tests/bye.test.sh", "says_bye() { sh say.sh | grep -q bye; }\nsays_hello_then_bye() { [ \"$(sh say.sh | tr '\\n' ' ')\" = 'hello bye ' ]; }\n");
        git(&worktree, &["add", "."]);
        git(&worktree, &["commit", "-qm", "say bye"]);
        engine.dispatch(Do::MoveCard { card: 7, to: Phase::new("Checks"), by: Mover::Agent }).unwrap();
        engine.dispatch(Do::RunProving { card: 7, repo: d.clone() }).unwrap();

        let run = engine.card_page(7).unwrap().proving.unwrap().runs[0].clone();
        assert!(run.passed, "{:?} {:?}", run.explanation, run.proofs);
        assert_eq!(run.proofs.len(), 3);
        let first = fakes.proof.text(7, 1, "behaviour/criterion-1-before.log").unwrap();
        assert!(first.contains("'tests/bye.test.sh' 'says_bye'") && first.contains("[failed]"), "{first}");
        assert!(fakes.proof.text(7, 1, "command/criterion-3.txt").unwrap().contains("hello\nbye"));
        std::fs::remove_dir_all(root.parent().unwrap()).unwrap();
    }

    /// What a person approves in a Retro is committed on a branch of its own, as it was approved.
    #[test]
    fn an_approved_retro_change_is_committed_as_it_was_shown_with_real_git() {
        use factory_board_engine::fakes::{Fakes, ScriptedRun};
        use factory_board_engine::{Card, Command as Do, Engine, Phase, RunState, TimelineEntry, TimelineKind};
        const SKILL: &str = ".claude/skills/build/SKILL.md";
        let root = std::env::temp_dir().join(format!("fb-retro-{}/repo", nanos()));
        std::fs::create_dir_all(root.join(".claude/skills/build")).unwrap();
        let d = root.to_str().unwrap().to_string();
        let git = |dir: &str, args: &[&str]| {
            let out = Command::new("git").arg("-C").arg(dir).args(args).output().unwrap();
            assert!(out.status.success(), "git {args:?}");
            String::from_utf8(out.stdout).unwrap()
        };
        let before = "---\nname: build\ndescription: How to build.\n---\nWrite the code.\n";
        let after = format!("{before}Say what the empty state shows, for example `No cards \"yet\"`.\n");
        std::fs::write(root.join(SKILL), before).unwrap();
        std::fs::write(root.join("factory.toml"), "[repo]\nbase_branch = \"main\"\n").unwrap();
        git(&d, &["init", "-q", "-b", "main"]);
        git(&d, &["config", "user.email", "t@example.com"]);
        git(&d, &["config", "user.name", "T"]);
        git(&d, &["add", "."]);
        git(&d, &["commit", "-qm", "base"]);

        let fakes = Fakes::new();
        {
            let mut state = fakes.store.saved.lock().unwrap();
            for id in [7, 8] {
                state.cards.push(Card { id, title: "List".into(), phase: Phase::new("Plan"), ..Default::default() });
                let denied = TimelineEntry { at: 90, kind: TimelineKind::PlanDenied, text: "You sent the plan back: no empty state".into(), delivered: true };
                state.timelines.insert(id, vec![denied]);
            }
        }
        let said = format!("=== factory setup ===\n=== file: summary.md ===\nPlans forget the empty state.\n=== file: why.md ===\nNothing asks for it.\n=== file: {SKILL} ===\n{after}=== end of setup ===\n");
        fakes.agent.scripted.lock().unwrap().push(ScriptedRun::setting_up("retro", &said, 0.1));
        let mut ports = fakes.ports(100);
        ports.worktrees = std::sync::Arc::new(GitWorktrees);
        ports.folders = std::sync::Arc::new(crate::card_folders::FsCardFolders);
        ports.repo = std::sync::Arc::new(crate::repo_files::FsRepoFiles);
        let mut engine = Engine::new(ports).unwrap();
        engine.dispatch(Do::Tick { repo: d.clone() }).unwrap();
        let retro = *engine.state().retros.keys().next().expect("a Retro");

        engine.dispatch(Do::ApproveRetro { retro }).unwrap();

        let ticket = engine.state().retros[&retro].carried_by.unwrap();
        let run = engine.state().runs[&ticket].clone();
        assert_eq!(run.state, RunState::Completed, "{:?}", run.reason);
        let worktree = run.worktree.unwrap();
        assert_eq!(git(&worktree, &["show", &format!("HEAD:{SKILL}")]), after);
        assert_eq!(git(&worktree, &["diff", "--name-only", "main", "HEAD"]).trim(), SKILL);
        assert_eq!(git(&worktree, &["status", "--porcelain"]), "");
        assert_eq!(std::fs::read_to_string(root.join(SKILL)).unwrap(), before, "your own folder is left alone");
        std::fs::remove_dir_all(root.parent().unwrap()).unwrap();
    }

    #[test]
    fn a_base_checkout_uses_its_own_packages_and_not_the_cards() {
        let root = std::env::temp_dir().join(format!("fb-mono-{}", nanos()));
        std::fs::create_dir_all(root.join("packages/tools")).unwrap();
        let d = root.to_str().unwrap();
        let write = |name: &str, text: &str| std::fs::write(root.join(name), text).unwrap();
        write(".gitignore", "node_modules\n");
        write("packages/tools/value", "before");
        for args in [
            vec!["init", "-q", "-b", "main"],
            vec!["add", "."],
            vec!["-c", "user.name=t", "-c", "user.email=t@t", "commit", "-qm", "base"],
        ] {
            assert!(git(d, &args).unwrap().status.success(), "{args:?}");
        }
        // Installed after the checkout, as a setup command does.
        std::fs::create_dir_all(root.join("node_modules/left-pad")).unwrap();
        write("node_modules/left-pad/index", "installed");
        std::os::unix::fs::symlink("../packages/tools", root.join("node_modules/tools")).unwrap();
        std::fs::create_dir_all(root.join("packages/tools/node_modules/own")).unwrap();
        write("packages/tools/value", "after");

        let read = "cat node_modules/tools/value node_modules/left-pad/index; ls packages/tools/node_modules; echo x > node_modules/left-pad/index";
        let out = GitWorktrees.run_on_base(d, "main", &[], read, &test_env()).unwrap();
        assert_eq!(out.output, "beforeinstalledown\n");
        assert_eq!(std::fs::read_to_string(root.join("node_modules/left-pad/index")).unwrap(), "installed", "the card's copy was changed");
        let _ = std::fs::remove_dir_all(root);
    }

    fn service(ready: &str, start: &str, secs: u64) -> Service {
        Service { name: "db".into(), ready: ready.into(), start: start.into(), ready_timeout_secs: secs }
    }

    #[test]
    fn a_service_that_is_down_is_started_once_and_left_running() {
        let dir = std::env::temp_dir().join(format!("fb-service-{}", nanos()));
        std::fs::create_dir_all(&dir).unwrap();
        let d = dir.to_str().unwrap();
        // In the foreground, as `redis-server` would be. It ends by itself.
        let s = service("test -f up", "echo x >> starts; sleep 1; touch up; sleep 3; touch survived", 20);
        GitWorktrees.ensure_service(d, &s, &test_env()).unwrap();
        GitWorktrees.ensure_service(d, &s, &test_env()).unwrap();
        assert_eq!(std::fs::read_to_string(dir.join("starts")).unwrap(), "x\n");
        std::thread::sleep(std::time::Duration::from_secs(4));
        assert!(dir.join("survived").exists(), "the service was stopped");
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn a_service_that_does_not_come_up_says_why_as_an_environment_problem() {
        let d = std::env::temp_dir().to_string_lossy().into_owned();
        let of = |s: Service| match GitWorktrees.ensure_service(&d, &s, &test_env()) {
            Err(EngineError::Environment(why)) => why,
            other => panic!("{other:?}"),
        };
        let failed = of(service("false", "echo no docker daemon >&2; exit 1", 20));
        assert!(failed.contains("no docker daemon") && failed.contains("Fix:"), "{failed}");
        let silent = of(service("false", "true", 1));
        assert!(silent.contains("within 1 seconds"), "{silent}");
        let missing = of(service("no-such-program-fb", "true", 1));
        assert!(missing.contains("command not found"), "{missing}");
    }

    #[test]
    fn an_app_already_on_the_port_is_never_taken_for_the_cards() {
        let server = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let url = format!("http://127.0.0.1:{}/", server.local_addr().unwrap().port());
        std::thread::spawn(move || {
            use std::io::{Read, Write};
            for stream in server.incoming() {
                let mut s = stream.unwrap();
                let _ = s.read(&mut [0; 1024]);
                let _ = s.write_all(b"HTTP/1.1 200 OK\r\nContent-Length: 0\r\nConnection: close\r\n\r\n");
            }
        });
        let d = std::env::temp_dir().to_string_lossy().into_owned();
        let e = serve_and_run(&d, "sleep 5", &url, 5, &test_env(), &mut |_| panic!("used another app")).unwrap_err();
        assert!(matches!(&e, EngineError::Environment(w) if w.contains("already answers")), "{e}");
    }

    #[test]
    fn a_served_app_is_waited_for_used_and_always_stopped() {
        let dir = std::env::temp_dir().join(format!("fb-serve-{}", nanos()));
        std::fs::create_dir_all(&dir).unwrap();
        let d = dir.to_str().unwrap();
        let port = 20000 + (nanos() % 20000) as u16;
        let url = format!("http://127.0.0.1:{port}/");
        let mut seen = false;
        // Not `python3 -m http.server`: it looks up the machine's name first, which can take longer
        // than the wait on a Mac with no name of its own, such as GitHub's.
        let serve = format!("python3 -c 'import http.server as h, socketserver as s; s.TCPServer((\"127.0.0.1\", {port}), h.SimpleHTTPRequestHandler).serve_forever()'");
        let e = serve_and_run(d, &serve, &url, 20, &test_env(), &mut |_| {
            seen = answers(&url);
            Err(err("run failed"))
        })
        .unwrap_err();
        assert!(e.to_string().contains("run failed"), "run was not reached: {e}");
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
    fn a_command_past_its_time_limit_is_stopped_with_everything_it_started() {
        let dir = std::env::temp_dir().join(format!("fb-limit-{}-{}", std::process::id(), nanos()));
        std::fs::create_dir_all(&dir).unwrap();
        let env = CommandEnv { time_limit: Some(std::time::Duration::from_secs(1)), ..test_env() };
        let began = std::time::Instant::now();
        let e = GitWorktrees
            .run_check(dir.to_str().unwrap(), "echo started; (sleep 3; touch survived) & sleep 60", &env)
            .unwrap_err();
        assert!(began.elapsed() < std::time::Duration::from_secs(5));
        assert!(matches!(&e, EngineError::TimedOut(w) if w.contains("1 seconds") && w.contains("started")), "{e:?}");
        std::thread::sleep(std::time::Duration::from_secs(4));
        assert!(!dir.join("survived").exists(), "what it started is stopped too");
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn a_command_that_leaves_something_running_keeps_its_answer() {
        let dir = std::env::temp_dir();
        let dir = dir.to_str().unwrap();
        // The leftover holds the output open: the answer comes when the limit is reached.
        let env = CommandEnv { time_limit: Some(std::time::Duration::from_secs(2)), ..test_env() };
        let out = GitWorktrees.run_check(dir, "echo done; sleep 60 &", &env).unwrap();
        assert!(out.success && out.output.contains("done"), "{}", out.output);
    }

    #[test]
    fn a_command_may_print_more_than_a_pipe_holds() {
        let dir = std::env::temp_dir();
        let env = CommandEnv { time_limit: Some(std::time::Duration::from_secs(30)), ..test_env() };
        let out = GitWorktrees.run_check(dir.to_str().unwrap(), "yes | head -c 1000000", &env).unwrap();
        assert_eq!(out.output.len(), 1_000_000);
    }

    #[test]
    fn worktrees_live_beside_the_repo_not_inside_it() {
        let p = worktree_path("/home/me/code/app", "12").unwrap();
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

        let info = GitWorktrees.create(&repo, 1, "1", "develop").unwrap();
        assert_eq!(run(&info.path, &["log", "-1", "--format=%s"]), "two");

        // Unpushed work on the local base is kept.
        run(&repo, &["merge", "-q", "--ff-only", "origin/develop"]);
        run(&repo, &["commit", "-q", "--allow-empty", "-m", "unpushed"]);
        let info = GitWorktrees.create(&repo, 2, "2", "develop").unwrap();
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

        let first = GitWorktrees.create(&repo, 5, "5", "main").unwrap();
        std::fs::write(Path::new(&first.path).join("wip"), "half done").unwrap();
        // The app closed before recording it: the folder and its work are still there.
        assert_eq!(GitWorktrees.create(&repo, 5, "5", "main").unwrap().path, first.path);
        assert!(Path::new(&first.path).join("wip").exists());

        // Someone deleted the folder by hand: git still lists it, which must not block.
        std::fs::remove_dir_all(&first.path).unwrap();
        assert!(Path::new(&GitWorktrees.create(&repo, 5, "5", "main").unwrap().path).join(".git").exists());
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
