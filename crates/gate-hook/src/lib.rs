//! The gate hook: what Claude Code runs before every tool use. It reads the call from stdin and
//! asks the engine's `guard`. It is part of the board's binary (`factory-board --gate-hook`) and
//! also built alone as `factory-gate-hook`, for where the board's binary cannot run.

use std::io::Read;

use factory_board_engine::gates::{self, GatePolicy, Verdict};
use serde_json::json;

/// What the hook prints after this marker so the board can recognise a block in the stream.
pub const MARKER: &str = gates::BLOCK_MARKER;
/// Flag that turns the binary into the hook.
pub const HOOK_FLAG: &str = "--gate-hook";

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
