//! An app opened from Finder or the Dock gets only the system's bare `PATH`, so `claude`, `gh`,
//! `sbx`, `bun` and the project's own tools would not be found. Ask the login shell for its
//! `PATH` once, at start.

use std::process::{Command, Stdio};
use std::sync::mpsc;
use std::time::Duration;

/// Sets this process's `PATH` to the login shell's, keeping any entry only the old one had.
/// Call before any thread starts. A shell that fails or hangs leaves `PATH` as it was.
pub fn adopt() {
    let Some(shell) = shell_path() else { return };
    let current = std::env::var("PATH").unwrap_or_default();
    std::env::set_var("PATH", merge(&shell, &current));
}

const MARK: &str = "__FACTORY_PATH__";

fn shell_path() -> Option<String> {
    let shell = std::env::var("SHELL").unwrap_or_else(|_| {
        if cfg!(target_os = "macos") { "/bin/zsh" } else { "/bin/bash" }.into()
    });
    // Interactive as well as login: many tools add themselves in `.zshrc`.
    let child = Command::new(shell)
        .args(["-ilc", &format!("printf '\\n{MARK}%s\\n' \"$PATH\"")])
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .ok()?;
    let (send, receive) = mpsc::channel();
    std::thread::spawn(move || send.send(child.wait_with_output()));
    let output = receive.recv_timeout(Duration::from_secs(5)).ok()?.ok()?;
    marked(&String::from_utf8_lossy(&output.stdout))
}

/// The marked line, past whatever the shell's own start-up files printed.
fn marked(output: &str) -> Option<String> {
    let path = output.lines().rev().find_map(|line| line.strip_prefix(MARK))?;
    (!path.is_empty()).then(|| path.to_string())
}

fn merge(shell: &str, current: &str) -> String {
    let mut entries: Vec<&str> = Vec::new();
    for entry in shell.split(':').chain(current.split(':')) {
        if !entry.is_empty() && !entries.contains(&entry) {
            entries.push(entry);
        }
    }
    entries.join(":")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_the_marked_line_past_other_output() {
        let output = format!("welcome\n\n{MARK}/opt/homebrew/bin:/usr/bin\n");
        assert_eq!(marked(&output).as_deref(), Some("/opt/homebrew/bin:/usr/bin"));
        assert_eq!(marked("welcome\n"), None);
    }

    #[test]
    fn keeps_the_shell_order_and_adds_what_only_the_app_had() {
        assert_eq!(merge("/a:/usr/bin", "/usr/bin:/bin"), "/a:/usr/bin:/bin");
    }
}
