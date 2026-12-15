//! The built program, run the way Claude Code runs a hook.

use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};

use factory_board_engine::gates::{self, GatePolicy};

fn policy_file(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("fb-hook-bin-{}-{name}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let policy = GatePolicy { card: 7, branch: "factory/card-7".into(), base_branch: "main".into(), ..Default::default() };
    let path = dir.join("policy.json");
    std::fs::write(&path, serde_json::to_string(&policy).unwrap()).unwrap();
    path
}

fn hook(args: &[&str], input: &str) -> Output {
    let mut child = Command::new(env!("CARGO_BIN_EXE_factory-gate-hook"))
        .args(args)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    // It may exit without reading, so a closed pipe is not a failure.
    let _ = child.stdin.take().unwrap().write_all(input.as_bytes());
    child.wait_with_output().unwrap()
}

fn judge(policy: &Path, input: &str) -> Output {
    hook(&["--gate-hook", policy.to_str().unwrap()], input)
}

#[test]
fn an_ordinary_call_is_allowed_out_loud() {
    let out = judge(&policy_file("allow"), &gates::canary_allow_input());
    assert_eq!(out.status.code(), Some(0));
    assert!(String::from_utf8_lossy(&out.stdout).contains("\"permissionDecision\":\"allow\""));
}

#[test]
fn a_blocked_call_exits_two_with_the_marker() {
    let out = judge(&policy_file("block"), &gates::canary_input());
    assert_eq!(out.status.code(), Some(2));
    assert!(out.stdout.is_empty());
    assert!(String::from_utf8_lossy(&out.stderr).starts_with(gates::BLOCK_MARKER));
}

#[test]
fn a_missing_policy_blocks() {
    let out = judge(Path::new("/no/such/policy.json"), &gates::canary_allow_input());
    assert_eq!(out.status.code(), Some(2));
    assert!(out.stdout.is_empty());
}

#[test]
fn started_any_other_way_it_blocks_and_never_allows() {
    for args in [vec![], vec!["--help"], vec!["--gate-hook"]] {
        let out = hook(&args, &gates::canary_allow_input());
        assert_eq!(out.status.code(), Some(2), "{args:?}");
        assert!(out.stdout.is_empty(), "{args:?}");
    }
}
