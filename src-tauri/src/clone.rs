//! Clone a GitHub repo as the founder, in the background, with progress and cancel.
//!
//! Runs `gh repo clone`, which asks `gh` for git credentials. The OAuth token (when the founder
//! signed in with GitHub) goes into the child's environment only: never on a command line, in a
//! log, in an event or in an error. Everything shown to the founder is redacted first.

use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

/// A safe `owner/name`: letters, digits, `.`, `_`, `-`, with no leading dash or dot, so it can
/// never be read as a flag or a path.
pub fn valid_slug(full_name: &str) -> Option<(&str, &str)> {
    let (owner, name) = full_name.split_once('/')?;
    let ok = |s: &str| {
        !s.is_empty()
            && !s.starts_with(['-', '.'])
            && s.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '-'))
    };
    (ok(owner) && ok(name)).then_some((owner, name))
}

/// `<parent>/<name>`, after checking nothing is in the way.
pub fn destination(parent: &Path, name: &str) -> Result<PathBuf, String> {
    let dest = parent.join(name);
    if dest.exists() {
        let empty = dest.is_dir() && std::fs::read_dir(&dest).map(|mut d| d.next().is_none()).unwrap_or(false);
        if !empty {
            return Err(format!(
                "{} already exists and is not empty, so nothing was cloned. Choose another folder, or use the existing copy.",
                dest.display()
            ));
        }
    }
    Ok(dest)
}

/// "Receiving objects:  45% (450/1000), ..." gives ("Receiving objects", 45).
pub fn parse_progress(line: &str) -> Option<(String, u8)> {
    let (stage, rest) = line.trim().split_once(':')?;
    let pct = rest.trim_start().split('%').next()?.trim().parse::<u8>().ok()?;
    (rest.contains('%') && pct <= 100).then(|| (stage.trim().to_string(), pct))
}

fn redact(text: &str, token: Option<&str>) -> String {
    match token {
        Some(t) if !t.is_empty() => text.replace(t, "***"),
        _ => text.to_string(),
    }
}

/// Plain words for the last thing git or gh said.
pub fn plain_failure(stderr: &str, token: Option<&str>) -> String {
    let last = stderr
        .split(['\r', '\n'])
        .map(str::trim)
        .filter(|l| !l.is_empty() && parse_progress(l).is_none() && !l.starts_with("Cloning into"))
        .last()
        .unwrap_or("");
    let last = redact(last, token);
    let lower = last.to_lowercase();
    if lower.contains("not found") || lower.contains("could not read from remote") || lower.contains("repository not found") {
        "GitHub could not find this repo, or your sign-in cannot see it. Check that you are signed in as the right account.".to_string()
    } else if lower.contains("authentication") || lower.contains("bad credentials") || lower.contains("auth login") {
        "GitHub did not accept your sign-in. Sign in with GitHub again, then retry.".to_string()
    } else if lower.contains("could not resolve host") || lower.contains("unable to access") {
        "Could not reach GitHub. Check your internet connection, then retry.".to_string()
    } else if last.is_empty() {
        "The clone did not finish. Nothing was kept. Retry, or choose another folder.".to_string()
    } else {
        format!("The clone did not finish. {last}")
    }
}

/// Only one clone runs at a time; this holds its cancel flag.
#[derive(Default)]
pub struct CloneJob {
    cancel: Mutex<Option<Arc<AtomicBool>>>,
}

impl CloneJob {
    /// Claim the slot. `None` when a clone is already running.
    pub fn begin(&self) -> Option<Arc<AtomicBool>> {
        let mut slot = self.cancel.lock().unwrap();
        if slot.is_some() {
            return None;
        }
        let flag = Arc::new(AtomicBool::new(false));
        *slot = Some(flag.clone());
        Some(flag)
    }
    pub fn end(&self) {
        *self.cancel.lock().unwrap() = None;
    }
    pub fn cancel(&self) -> bool {
        match &*self.cancel.lock().unwrap() {
            Some(flag) => {
                flag.store(true, Ordering::SeqCst);
                true
            }
            None => false,
        }
    }
}

/// Clone `full_name` into `dest` (which must not exist or be empty). `progress` hears the stage
/// and percent as git reports them. On cancel or failure the partial folder is removed.
pub fn run_clone(
    full_name: &str,
    dest: &Path,
    token: Option<&str>,
    cancel: &AtomicBool,
    progress: &mut dyn FnMut(&str, Option<u8>),
) -> Result<(), String> {
    let mut cmd = Command::new("gh");
    if let Some(t) = token {
        cmd.env("GH_TOKEN", t);
    }
    // Never wait for a prompt nobody can see.
    cmd.env("GIT_TERMINAL_PROMPT", "0");
    cmd.args(["repo", "clone", full_name])
        .arg(dest)
        .args(["--", "--progress"])
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::piped());
    let mut child = cmd.spawn().map_err(|e| {
        if e.kind() == std::io::ErrorKind::NotFound {
            "The GitHub CLI (`gh`) is not installed. Install it from https://cli.github.com, then retry.".to_string()
        } else {
            format!("Could not start the clone. {e}")
        }
    })?;
    let mut stderr = child.stderr.take().expect("stderr is piped");
    let (tx, rx) = std::sync::mpsc::channel::<Vec<u8>>();
    let reader = std::thread::spawn(move || {
        let mut buf = [0u8; 4096];
        while let Ok(n) = stderr.read(&mut buf) {
            if n == 0 || tx.send(buf[..n].to_vec()).is_err() {
                break;
            }
        }
    });

    progress("Starting", None);
    let mut pending = String::new();
    let mut all = String::new();
    let status = loop {
        if cancel.load(Ordering::SeqCst) {
            let _ = child.kill();
            let _ = child.wait();
            let _ = reader.join();
            let _ = std::fs::remove_dir_all(dest);
            return Err("Clone cancelled. Nothing was kept.".to_string());
        }
        match rx.recv_timeout(Duration::from_millis(100)) {
            Ok(bytes) => {
                let text = String::from_utf8_lossy(&bytes).into_owned();
                all.push_str(&text);
                pending.push_str(&text);
                while let Some(i) = pending.find(['\r', '\n']) {
                    let line: String = pending.drain(..=i).collect();
                    if let Some((stage, pct)) = parse_progress(&line) {
                        progress(&stage, Some(pct));
                    }
                }
            }
            Err(std::sync::mpsc::RecvTimeoutError::Timeout) => {}
            Err(std::sync::mpsc::RecvTimeoutError::Disconnected) => {
                break child.wait().map_err(|e| format!("Could not finish the clone. {e}"))?;
            }
        }
        // Keep the log bounded; only the last lines matter for an error.
        if all.len() > 16_384 {
            let cut = all.len() - 8_192;
            all = String::from_utf8_lossy(&all.as_bytes()[cut..]).into_owned();
        }
    };
    let _ = reader.join();
    if status.success() {
        progress("Done", Some(100));
        Ok(())
    } else {
        let _ = std::fs::remove_dir_all(dest);
        Err(plain_failure(&all, token))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_plain_owner_name_pairs_are_accepted() {
        assert_eq!(valid_slug("samjoshuva/factory-board"), Some(("samjoshuva", "factory-board")));
        assert_eq!(valid_slug("a/b.c_d"), Some(("a", "b.c_d")));
        for bad in ["--upload-pack=x/y", "a/-b", "a/b/c", "a", "a/..", "a/b c", "/x", "a/", "a/.hidden"] {
            assert_eq!(valid_slug(bad), None, "{bad}");
        }
    }

    #[test]
    fn reads_percent_from_git_progress() {
        assert_eq!(parse_progress("Receiving objects:  45% (450/1000), 1.2 MiB | 2 MiB/s"), Some(("Receiving objects".into(), 45)));
        assert_eq!(parse_progress("Resolving deltas: 100% (10/10), done."), Some(("Resolving deltas".into(), 100)));
        assert_eq!(parse_progress("Cloning into 'x'..."), None);
        assert_eq!(parse_progress("fatal: something: 12 files"), None);
    }

    #[test]
    fn refuses_an_existing_non_empty_folder_but_takes_an_empty_one() {
        let base = std::env::temp_dir().join(format!("fb-clone-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&base);
        std::fs::create_dir_all(base.join("full")).unwrap();
        std::fs::write(base.join("full/file"), "x").unwrap();
        std::fs::create_dir_all(base.join("empty")).unwrap();
        let err = destination(&base, "full").unwrap_err();
        assert!(err.contains("already exists and is not empty"), "{err}");
        assert_eq!(destination(&base, "empty").unwrap(), base.join("empty"));
        assert_eq!(destination(&base, "fresh").unwrap(), base.join("fresh"));
        let _ = std::fs::remove_dir_all(&base);
    }

    #[test]
    fn failures_are_plain_and_never_carry_the_token() {
        let said = "Cloning into 'x'...\nfatal: could not read Password for 'https://gho_secret@github.com'\nremote: Repository not found.\n";
        let msg = plain_failure(said, Some("gho_secret"));
        assert!(msg.contains("could not find this repo"), "{msg}");
        let other = plain_failure("fatal: weird gho_secret problem", Some("gho_secret"));
        assert!(!other.contains("gho_secret") && other.contains("***"), "{other}");
        assert!(plain_failure("", None).contains("did not finish"));
    }

    #[test]
    fn only_one_clone_runs_at_a_time_and_cancel_sets_the_flag() {
        let job = CloneJob::default();
        let flag = job.begin().unwrap();
        assert!(job.begin().is_none());
        assert!(job.cancel() && flag.load(Ordering::SeqCst));
        job.end();
        assert!(!job.cancel());
        assert!(job.begin().is_some());
    }
}
