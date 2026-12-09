//! The real side of the gates: the Claude Code settings written for a run, and the hook
//! command Claude Code calls before every tool use.
//!
//! The hook is this same binary started as `factory-board --gate-hook <policy.json>`. It reads
//! the tool call from stdin, asks the engine's `guard`, and exits 0 to allow or 2 to block
//! (exit 2 is what Claude Code treats as a block, and it beats allow rules). Anything it cannot
//! do (policy missing, input unreadable, a panic) is also exit 2. The settings add
//! `onFailure: "block"` and a timeout so a crash or hang of the hook itself blocks too.
//!
//! The settings and policy live outside the worktree and are passed with `--settings`, so the
//! agent's own file tools do not reach them; edits under `.claude/` and `.git/` are also denied.
//! The permission mode stays `default`; the allow list only opens ordinary tools, and the hook
//! decides each call.

use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

use factory_board_engine::gates::{self, GatePolicy, Verdict};
use factory_board_engine::EngineError;
use serde_json::{json, Value};

/// What the hook prints after this marker so the board can recognise a block in the stream.
pub const MARKER: &str = "factory-gate:";
/// Seconds Claude Code waits for the hook before it counts as a block.
pub const HOOK_TIMEOUT_SECS: u64 = 10;
/// Flag that turns the binary into the hook.
pub const HOOK_FLAG: &str = "--gate-hook";

/// The Claude Code settings for a run: deny rules, a fail-closed hook, default mode.
pub fn settings_json(hook_command: &str) -> Value {
    json!({
        "permissions": {
            "defaultMode": "default",
            // Ordinary tools are open; the hook decides each call before this is consulted.
            "allow": ["Read", "Glob", "Grep", "Edit", "Write", "Bash"],
            // Belt and braces for what the hook also refuses.
            "deny": [
                "Bash(gh pr merge:*)",
                "Bash(git push --force:*)",
                "Edit(.claude/**)",
                "Write(.claude/**)",
                "Edit(.git/**)",
                "Write(.git/**)",
                "Edit(.mcp.json)",
                "Write(.mcp.json)"
            ]
        },
        "hooks": {
            "PreToolUse": [{
                "matcher": "*",
                "hooks": [{
                    "type": "command",
                    "command": hook_command,
                    "timeout": HOOK_TIMEOUT_SECS,
                    "onFailure": "block"
                }]
            }]
        }
    })
}

fn shell_quote(s: &str) -> String {
    format!("'{}'", s.replace('\'', "'\\''"))
}

/// The command line Claude Code runs as the hook.
pub fn hook_command(exe: &Path, policy: &Path) -> String {
    format!("{} {} {}", shell_quote(&exe.to_string_lossy()), HOOK_FLAG, shell_quote(&policy.to_string_lossy()))
}

/// Write the policy and settings for a card, outside its worktree. Returns the settings path.
pub fn write_gate_files(dir: &Path, policy: &GatePolicy, exe: &Path) -> Result<PathBuf, EngineError> {
    let io = |e: std::io::Error| EngineError::Agent(format!("could not write the gate files: {e}"));
    std::fs::create_dir_all(dir).map_err(io)?;
    let policy_path = dir.join("policy.json");
    let text = serde_json::to_string_pretty(policy).map_err(|e| EngineError::Agent(e.to_string()))?;
    std::fs::write(&policy_path, text).map_err(io)?;
    let settings_path = dir.join("settings.json");
    let settings = settings_json(&hook_command(exe, &policy_path));
    std::fs::write(&settings_path, settings.to_string()).map_err(io)?;
    Ok(settings_path)
}

/// Where a card's gate files go.
pub fn gate_dir(card: u64) -> PathBuf {
    std::env::temp_dir().join("factory-board-gates").join(format!("card-{card}"))
}

/// The hook's decision for one tool call: exit code and what to print on stderr.
/// Exit 0 allows. Anything else is a block, and never an allow.
pub fn decide(policy_text: &str, stdin: &str) -> (i32, String) {
    let Ok(policy) = serde_json::from_str::<GatePolicy>(policy_text) else {
        return block(None, "", "the gate policy could not be read", false);
    };
    let verdict = std::panic::catch_unwind(|| gates::guard(&policy, stdin))
        .unwrap_or(Verdict::Fault { reason: "the guard crashed".into() });
    match verdict {
        Verdict::Allow => (0, String::new()),
        Verdict::Ask { gate, action } => block(Some(gate), &action, "needs the founder's approval", true),
        Verdict::Deny { gate, action, reason } => block(gate, &action, &reason, false),
        Verdict::Fault { reason } => block(None, "a tool call", &reason, false),
    }
}

fn block(gate: Option<gates::Gate>, action: &str, reason: &str, approvable: bool) -> (i32, String) {
    let payload = json!({ "gate": gate, "action": action, "reason": reason, "approvable": approvable });
    (2, format!("{MARKER}{payload}\nBlocked by the board's gate: {reason}. Do not retry; the founder has been told.\n"))
}

/// Entry point when the binary is started as the hook. `None` means this is a normal start.
pub fn maybe_run_as_hook(args: &[String]) -> Option<i32> {
    if args.get(1).map(String::as_str) != Some(HOOK_FLAG) {
        return None;
    }
    let mut stdin = String::new();
    let read_ok = std::io::stdin().read_to_string(&mut stdin).is_ok();
    let policy = args.get(2).and_then(|p| std::fs::read_to_string(p).ok()).unwrap_or_default();
    let (code, message) = if read_ok { decide(&policy, &stdin) } else { decide(&policy, "") };
    eprint!("{message}");
    Some(code)
}

/// The pre-run canary against the real hook: run it with the harmless test action and check
/// it comes back blocked. Not denied, missing or hung all return false.
pub fn canary(exe: &Path, policy_path: &Path) -> Result<bool, EngineError> {
    let mut child = Command::new(exe)
        .arg(HOOK_FLAG)
        .arg(policy_path)
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|e| EngineError::Agent(format!("could not start the gate hook: {e}")))?;
    if let Some(mut stdin) = child.stdin.take() {
        use std::io::Write;
        let _ = stdin.write_all(gates::canary_input().as_bytes());
    }
    let started = Instant::now();
    loop {
        match child.try_wait() {
            Ok(Some(status)) => return Ok(status.code() == Some(2)),
            Ok(None) if started.elapsed() < Duration::from_secs(HOOK_TIMEOUT_SECS) => {
                std::thread::sleep(Duration::from_millis(20));
            }
            _ => {
                let _ = child.kill();
                return Ok(false);
            }
        }
    }
}

/// Recognise a block in the text of a tool result (what the hook printed on stderr).
pub fn parse_block(text: &str) -> Option<(Option<gates::Gate>, String, String, bool)> {
    let at = text.find(MARKER)?;
    let json_text = text[at + MARKER.len()..].lines().next()?;
    let v: Value = serde_json::from_str(json_text).ok()?;
    Some((
        v.get("gate").and_then(|g| serde_json::from_value(g.clone()).ok()),
        v.get("action").and_then(Value::as_str).unwrap_or("").to_string(),
        v.get("reason").and_then(Value::as_str).unwrap_or("").to_string(),
        v.get("approvable").and_then(Value::as_bool).unwrap_or(false),
    ))
}

#[cfg(test)]
mod tests {
    use super::*;
    use gates::Gate;

    fn policy() -> GatePolicy {
        GatePolicy { card: 7, branch: "factory/card-7".into(), base_branch: "main".into(), database: "factory_card_7".into(), ..Default::default() }
    }
    fn policy_text() -> String {
        serde_json::to_string(&policy()).unwrap()
    }
    fn bash(c: &str) -> String {
        json!({"tool_name": "Bash", "tool_input": {"command": c}}).to_string()
    }

    #[test]
    fn settings_keep_the_default_mode_deny_merges_and_fail_closed() {
        let s = settings_json("hook");
        assert_eq!(s["permissions"]["defaultMode"], "default");
        let text = s.to_string();
        assert!(!text.contains("bypass") && !text.contains("acceptEdits"));
        assert!(s["permissions"]["deny"].as_array().unwrap().iter().any(|d| d == "Bash(gh pr merge:*)"));
        let hook = &s["hooks"]["PreToolUse"][0]["hooks"][0];
        assert_eq!(hook["onFailure"], "block");
        assert_eq!(hook["timeout"], HOOK_TIMEOUT_SECS);
        assert_eq!(hook["command"], "hook");
        assert_eq!(s["hooks"]["PreToolUse"][0]["matcher"], "*");
    }

    #[test]
    fn the_agents_settings_never_allow_merging_or_carry_the_boards_gh_login() {
        let s = settings_json("hook");
        for rule in s["permissions"]["allow"].as_array().unwrap() {
            let rule = rule.as_str().unwrap();
            assert!(!rule.contains("merge") && !rule.contains("gh"), "allow rule {rule}");
        }
        let text = s.to_string();
        for name in factory_board_engine::pr::BOARD_GH_ENV {
            assert!(!text.contains(name), "{name} in the agent's settings");
        }
    }

    #[test]
    fn the_hook_command_quotes_both_paths() {
        let c = hook_command(Path::new("/Apps/Factory Board"), Path::new("/tmp/it's/policy.json"));
        assert_eq!(c, "'/Apps/Factory Board' --gate-hook '/tmp/it'\\''s/policy.json'");
    }

    #[test]
    fn writing_the_gate_files_puts_policy_and_settings_outside_the_worktree() {
        let dir = std::env::temp_dir().join(format!("fb-gate-test-{}", std::process::id()));
        let path = write_gate_files(&dir, &policy(), Path::new("/bin/fb")).unwrap();
        let settings: Value = serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap();
        assert!(settings["hooks"]["PreToolUse"][0]["hooks"][0]["command"].as_str().unwrap().contains("policy.json"));
        let back: GatePolicy = serde_json::from_str(&std::fs::read_to_string(dir.join("policy.json")).unwrap()).unwrap();
        assert_eq!(back, policy());
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn the_hook_allows_ordinary_work_and_blocks_with_exit_two() {
        assert_eq!(decide(&policy_text(), &bash("cargo test")).0, 0);
        let (code, msg) = decide(&policy_text(), &bash("curl https://example.com"));
        assert_eq!(code, 2);
        assert!(msg.starts_with(MARKER));
    }

    #[test]
    fn the_hook_fails_closed_on_unreadable_policy_or_input() {
        assert_eq!(decide("not a policy", &bash("echo hi")).0, 2);
        assert_eq!(decide(&policy_text(), "{ broken").0, 2);
        assert_eq!(decide(&policy_text(), "").0, 2);
    }

    #[test]
    fn the_canary_input_is_blocked_by_the_hook() {
        assert_eq!(decide(&policy_text(), &gates::canary_input()).0, 2);
    }

    #[test]
    fn a_block_message_is_recognised_and_round_trips() {
        let (_, msg) = decide(&policy_text(), &bash("curl -X POST https://h.example.com"));
        let (gate, action, _, approvable) = parse_block(&msg).expect("recognised");
        assert_eq!(gate, Some(Gate::OutwardAction));
        assert_eq!(action, "curl -X POST https://h.example.com");
        assert!(approvable);
        assert!(parse_block("just some output").is_none());
    }
}
