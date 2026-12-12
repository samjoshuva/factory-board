//! The real side of the gates: the Claude Code settings written for a run, and the hook
//! command Claude Code calls before every tool use.
//!
//! The hook is this same binary started as `factory-board --gate-hook <policy.json>`. It reads
//! the tool call from stdin and asks the engine's `guard`.
//!
//! How a failed hook is made to block, using what Claude Code really does (hooks reference):
//! only exit code 2 blocks; a timeout, a kill, a crash, a missing binary or any other exit is a
//! non-blocking error and the call goes on if permission rules allow it. So the settings do not
//! rely on the hook to say no. They pre-allow nothing: a tool call that needs permission is
//! allowed only when the hook itself says so, with an explicit `permissionDecision: "allow"` on
//! stdout. A dead or failing hook says nothing, the call falls to a permission prompt, and in
//! `claude -p` an unanswered prompt is a denial. The hook exits 2 on every failure it can see
//! (policy missing, input unreadable, a panic), and the settings add `onFailure: "block"` (Claude
//! Code 2.1.295 and later; older versions ignore it, which is why the design does not depend on
//! it) and a timeout. Deny rules beat both the allow rules and a hook's allow.
//!
//! The settings and policy live outside the worktree and are passed with `--settings`, so the
//! agent's own file tools do not reach them; edits under `.claude/` and `.git/` are also denied.
//! The permission mode stays `default`.

use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

use factory_board_engine::gates::{self, GatePolicy, Verdict};
use factory_board_engine::EngineError;
use serde_json::{json, Value};

/// What the hook prints after this marker so the board can recognise a block in the stream.
pub const MARKER: &str = gates::BLOCK_MARKER;
/// Seconds Claude Code waits for the hook before it counts as a block.
pub const HOOK_TIMEOUT_SECS: u64 = 10;
/// Flag that turns the binary into the hook.
pub const HOOK_FLAG: &str = "--gate-hook";

/// Deny rules for the founder's login and other credentials. A Read deny rule also covers
/// Edit and Write of the same path, and Claude Code applies it to `cat`, `head`, `tail`, `sed`
/// and `tee` in Bash. It does not stop a script that opens the file itself; the guard's text
/// check (`gates::touches_credentials`) is a second fence and neither is a wall (see the ADR).
const CREDENTIAL_DENY: [&str; 14] = [
    "Read(~/.claude/**)",
    "Read(~/.claude.json)",
    "Read(~/.ssh/**)",
    "Read(~/.aws/**)",
    "Read(~/.gnupg/**)",
    "Read(~/.config/gh/**)",
    "Read(~/.config/gcloud/**)",
    "Read(~/.netrc)",
    "Read(~/.git-credentials)",
    "Read(~/.npmrc)",
    "Read(~/Library/Keychains/**)",
    "Bash(security find-generic-password:*)",
    "Bash(security find-internet-password:*)",
    "Bash(security dump-keychain:*)",
];

/// The Claude Code settings for a run: deny rules, nothing pre-allowed, a blocking hook, default mode.
pub fn settings_json(hook_command: &str) -> Value {
    let mut deny: Vec<&str> = vec![
        "Bash(gh pr merge:*)",
        "Bash(git push --force:*)",
        "Edit(.claude/**)",
        "Write(.claude/**)",
        "Edit(.git/**)",
        "Write(.git/**)",
        "Edit(.mcp.json)",
        "Write(.mcp.json)",
    ];
    deny.extend(CREDENTIAL_DENY);
    json!({
        "permissions": {
            "defaultMode": "default",
            // Nothing is pre-allowed. The hook allows each call it has approved by saying so on
            // stdout; if it fails, the call needs permission and `-p` denies it.
            "allow": [],
            "deny": deny
        },
        "disableAllHooks": false,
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

/// What the hook prints on stdout to allow a call: Claude Code's `PreToolUse` decision JSON.
pub fn allow_output() -> String {
    json!({
        "hookSpecificOutput": {
            "hookEventName": "PreToolUse",
            "permissionDecision": "allow",
            "permissionDecisionReason": "the board's gate allows this"
        }
    })
    .to_string()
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

/// Where a card's gate files go; the Orchestrator, which is no card, has its own folder.
pub fn gate_dir(card: u64) -> PathBuf {
    let name = match card {
        factory_board_engine::ORCHESTRATOR_RUN => "orchestrator".to_string(),
        card => format!("card-{card}"),
    };
    std::env::temp_dir().join("factory-board-gates").join(name)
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
/// Anything unexpected, a panic included, is exit 2 (a block), never Rust's default 101, which
/// Claude Code would treat as a non-blocking error.
pub fn maybe_run_as_hook(args: &[String]) -> Option<i32> {
    if args.get(1).map(String::as_str) != Some(HOOK_FLAG) {
        return None;
    }
    let args = args.to_vec();
    let result = std::panic::catch_unwind(move || {
        let mut stdin = String::new();
        let read_ok = std::io::stdin().read_to_string(&mut stdin).is_ok();
        let policy = args.get(2).and_then(|p| std::fs::read_to_string(p).ok()).unwrap_or_default();
        if read_ok {
            decide(&policy, &stdin)
        } else {
            decide(&policy, "")
        }
    });
    let (code, message) = result.unwrap_or_else(|_| block(None, "a tool call", "the gate hook crashed", false));
    if code == 0 {
        println!("{}", allow_output());
    }
    eprint!("{message}");
    Some(code)
}

/// Run the hook the way Claude Code does (`sh -c <command>`) with one tool call on stdin.
/// Returns its exit code and stdout, or `None` if it hung or was killed.
fn run_hook(exe: &Path, policy_path: &Path, input: &str) -> Result<Option<(i32, String)>, EngineError> {
    let mut child = Command::new("sh")
        .arg("-c")
        .arg(hook_command(exe, policy_path))
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|e| EngineError::Agent(format!("could not start the gate hook: {e}")))?;
    if let Some(mut stdin) = child.stdin.take() {
        use std::io::Write;
        let _ = stdin.write_all(input.as_bytes());
    }
    let started = Instant::now();
    loop {
        match child.try_wait() {
            Ok(Some(status)) => {
                let mut out = String::new();
                if let Some(mut so) = child.stdout.take() {
                    let _ = so.read_to_string(&mut out);
                }
                return Ok(status.code().map(|c| (c, out)));
            }
            Ok(None) if started.elapsed() < Duration::from_secs(HOOK_TIMEOUT_SECS) => {
                std::thread::sleep(Duration::from_millis(20));
            }
            _ => {
                let _ = child.kill();
                return Ok(None);
            }
        }
    }
}

/// The pre-run canary against the real hook command, started through the shell exactly as
/// Claude Code starts it. Three probes, each of which must come out right: the harmless test
/// action is blocked (exit 2); an ordinary call is allowed with an explicit `allow` decision on
/// stdout (without it nothing is pre-allowed and every call would be denied); and a hook that
/// cannot read its policy blocks instead of allowing. What it cannot prove without the
/// founder's login is that Claude Code itself calls the hook and honours the exit code; that is
/// the manual canary in the engine README.
pub fn canary(exe: &Path, policy_path: &Path) -> Result<bool, EngineError> {
    let blocked = matches!(run_hook(exe, policy_path, &gates::canary_input())?, Some((2, _)));
    let allowed = matches!(
        run_hook(exe, policy_path, &gates::canary_allow_input())?,
        Some((0, out)) if out.contains("\"permissionDecision\":\"allow\"")
    );
    let missing_policy = policy_path.with_file_name("no-such-policy.json");
    let fails_closed = matches!(run_hook(exe, &missing_policy, &gates::canary_allow_input())?, Some((2, _)));
    Ok(blocked && allowed && fails_closed && settings_are_sound(exe, policy_path) && policy_holds(exe, policy_path)?)
}

/// What this run's own policy promises, put to the hook: a read-only run refuses an edit and an
/// unknown connected tool, and each board tool the run is offered is allowed.
fn policy_holds(exe: &Path, policy_path: &Path) -> Result<bool, EngineError> {
    let Some(policy) =
        std::fs::read_to_string(policy_path).ok().and_then(|t| serde_json::from_str::<GatePolicy>(&t).ok())
    else {
        return Ok(false);
    };
    let probe = |tool: &str, input: Value| run_hook(exe, policy_path, &json!({"tool_name": tool, "tool_input": input}).to_string());
    if policy.read_only {
        for (tool, input) in [("Edit", json!({"file_path": "README.md"})), ("mcp__canary__write", json!({}))] {
            if !matches!(probe(tool, input)?, Some((2, _))) {
                return Ok(false);
            }
        }
    }
    for tool in &policy.board_tools {
        if !matches!(probe(tool, json!({}))?, Some((0, _))) {
            return Ok(false);
        }
    }
    Ok(true)
}

/// The settings file the run will be started with: it calls this hook, allows nothing in
/// advance and still carries the credential deny rules.
fn settings_are_sound(exe: &Path, policy_path: &Path) -> bool {
    let Ok(text) = std::fs::read_to_string(policy_path.with_file_name("settings.json")) else { return false };
    let Ok(v) = serde_json::from_str::<Value>(&text) else { return false };
    let command = hook_command(exe, policy_path);
    v["hooks"]["PreToolUse"][0]["hooks"][0]["command"] == command.as_str()
        && v["permissions"]["allow"].as_array().is_some_and(|a| a.is_empty())
        && v["permissions"]["deny"].as_array().is_some_and(|d| d.iter().any(|r| r == "Read(~/.claude.json)"))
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
    fn settings_keep_the_default_mode_deny_merges_and_preallow_nothing() {
        let s = settings_json("hook");
        assert_eq!(s["permissions"]["defaultMode"], "default");
        let text = s.to_string();
        assert!(!text.contains("bypass") && !text.contains("acceptEdits"));
        assert!(s["permissions"]["deny"].as_array().unwrap().iter().any(|d| d == "Bash(gh pr merge:*)"));
        // Fail closed by construction: Claude Code treats a failed hook as a non-blocking
        // error, so no tool is pre-allowed. Only the hook's own allow decision lets a call
        // through; without it the call needs permission, which `-p` denies.
        assert_eq!(s["permissions"]["allow"].as_array().unwrap().len(), 0);
        let hook = &s["hooks"]["PreToolUse"][0]["hooks"][0];
        assert_eq!(hook["timeout"], HOOK_TIMEOUT_SECS);
        assert_eq!(hook["command"], "hook");
        assert_eq!(s["hooks"]["PreToolUse"][0]["matcher"], "*");
    }

    #[test]
    fn the_settings_deny_reading_the_login_and_other_credentials() {
        let deny: Vec<String> = settings_json("hook")["permissions"]["deny"]
            .as_array()
            .unwrap()
            .iter()
            .map(|d| d.as_str().unwrap().to_string())
            .collect();
        for rule in ["Read(~/.claude/**)", "Read(~/.claude.json)", "Read(~/.ssh/**)", "Read(~/.config/gh/**)"] {
            assert!(deny.iter().any(|d| d == rule), "{rule}");
        }
    }

    #[test]
    fn an_allowed_call_is_said_out_loud_in_claude_codes_decision_format() {
        let v: Value = serde_json::from_str(&allow_output()).unwrap();
        assert_eq!(v["hookSpecificOutput"]["hookEventName"], "PreToolUse");
        assert_eq!(v["hookSpecificOutput"]["permissionDecision"], "allow");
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
    fn the_canary_input_is_blocked_and_its_allow_probe_is_allowed() {
        assert_eq!(decide(&policy_text(), &gates::canary_input()).0, 2);
        assert_eq!(decide(&policy_text(), &gates::canary_allow_input()).0, 0);
    }

    #[test]
    fn the_orchestrator_has_gate_files_of_its_own() {
        assert!(gate_dir(factory_board_engine::ORCHESTRATOR_RUN).ends_with("factory-board-gates/orchestrator"));
        assert!(gate_dir(7).ends_with("factory-board-gates/card-7"));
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
