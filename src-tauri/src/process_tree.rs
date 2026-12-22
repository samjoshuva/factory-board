//! Stopping an agent with everything it started (ADR 0017).
//!
//! An agent runs commands in process groups of their own, so a signal to the agent, or to its
//! group, need not reach them: they live on and keep writing. The tree has to be read while the
//! agent is still alive, because a child whose parent has died can no longer be traced to it.

#[cfg(unix)]
pub use unix::stop;

/// Windows has no interrupt to send a program without a console, so the agent and all it started
/// are killed at once.
#[cfg(windows)]
pub fn stop(root: u32, _grace: std::time::Duration) {
    let _ = std::process::Command::new("taskkill").args(["/T", "/F", "/PID", &root.to_string()]).status();
}

#[cfg(unix)]
mod unix {
    use std::process::Command;
    use std::time::{Duration, Instant};

    /// A process as `ps` lists it. The start time tells a process from a later one with its pid.
    #[derive(Clone, PartialEq, Eq)]
    struct Process {
        pid: u32,
        parent: u32,
        ended: bool,
        started: String,
    }

    fn processes() -> Vec<Process> {
        let Ok(out) = Command::new("ps").args(["-axo", "pid=,ppid=,stat=,lstart="]).output() else { return vec![] };
        String::from_utf8_lossy(&out.stdout)
            .lines()
            .filter_map(|line| {
                let mut words = line.split_whitespace();
                let pid = words.next()?.parse().ok()?;
                let parent = words.next()?.parse().ok()?;
                let ended = words.next()?.starts_with('Z');
                Some(Process { pid, parent, ended, started: words.collect::<Vec<_>>().join(" ") })
            })
            .collect()
    }

    fn same(a: &Process, b: &Process) -> bool {
        a.pid == b.pid && a.started == b.started
    }

    /// Add to `tree` whatever its members have started since it was last read.
    fn grow(tree: &mut Vec<Process>, now: &[Process]) {
        let mut at = 0;
        while at < tree.len() {
            let parent = tree[at].clone();
            // A member that has ended has no children left, and its pid may be someone else's.
            if now.iter().any(|p| same(p, &parent)) {
                for child in now.iter().filter(|p| p.parent == parent.pid) {
                    if !tree.iter().any(|p| same(p, child)) {
                        tree.push(child.clone());
                    }
                }
            }
            at += 1;
        }
    }

    fn signal(pid: u32, name: &str) {
        let _ = Command::new("kill").args([name, &pid.to_string()]).status();
    }

    /// Ask the process to stop (SIGINT), then kill whatever it had started that is still there
    /// after `grace`, and the process itself if it ignored the signal. Returns at once.
    pub fn stop(root: u32, grace: Duration) {
        let now = processes();
        let Some(agent) = now.iter().find(|p| p.pid == root).cloned() else { return };
        let mut tree = vec![agent.clone()];
        grow(&mut tree, &now);
        signal(root, "-INT");
        std::thread::spawn(move || {
            let end = Instant::now() + grace;
            loop {
                std::thread::sleep(Duration::from_millis(100));
                let now = processes();
                grow(&mut tree, &now);
                let running = now.iter().any(|p| same(p, &agent) && !p.ended);
                if !running || Instant::now() >= end {
                    for left in tree.iter().filter(|t| now.iter().any(|p| same(p, t) && !p.ended)) {
                        signal(left.pid, "-KILL");
                    }
                    return;
                }
            }
        });
    }
}

#[cfg(all(test, unix))]
mod tests {
    use super::unix::*;
    use std::process::Command;
    use std::time::Duration;
    use std::io::{BufRead, BufReader};
    use std::os::unix::process::CommandExt;
    use std::process::Stdio;
    use std::time::Instant;

    fn alive(pid: u32) -> bool {
        let out = Command::new("ps").args(["-o", "stat=", "-p", &pid.to_string()]).output().unwrap();
        let stat = String::from_utf8_lossy(&out.stdout);
        !stat.trim().is_empty() && !stat.trim().starts_with('Z')
    }

    fn gone_within(pid: u32, limit: Duration) -> bool {
        let end = Instant::now() + limit;
        while alive(pid) && Instant::now() < end {
            std::thread::sleep(Duration::from_millis(50));
        }
        !alive(pid)
    }

    /// A stand-in agent: a shell that starts a command in its own process group, prints that
    /// command's pid and waits for it.
    fn agent(before: &str) -> (std::process::Child, u32) {
        let script = format!("{before}\nset -m\nsleep 30 &\necho $!\nwait");
        let mut child =
            Command::new("sh").args(["-c", &script]).stdout(Stdio::piped()).stderr(Stdio::null()).process_group(0).spawn().unwrap();
        let mut line = String::new();
        BufReader::new(child.stdout.as_mut().unwrap()).read_line(&mut line).unwrap();
        (child, line.trim().parse().unwrap())
    }

    #[test]
    fn a_command_in_its_own_group_does_not_outlive_the_agent() {
        let (mut child, command) = agent("");
        stop(child.id(), Duration::from_millis(200));
        assert!(gone_within(command, Duration::from_secs(5)), "the command is still running");
        child.wait().unwrap();
    }

    #[test]
    fn an_agent_that_ignores_the_signal_is_killed_after_the_grace_period() {
        let (mut child, command) = agent("trap '' INT");
        stop(child.id(), Duration::from_millis(200));
        assert!(gone_within(command, Duration::from_secs(5)), "the command is still running");
        assert!(gone_within(child.id(), Duration::from_secs(5)), "the agent is still running");
        child.wait().unwrap();
    }
}
