//! Gates and approvals through the engine interface: scripted fake runner whose guard is the
//! same function the real hook calls.

use factory_board_engine::fakes::{Attempt, Fakes, ScriptedRun};
use factory_board_engine::gates::{guard, GatePolicy, Verdict};
use factory_board_engine::{
    Card, Command, Engine, Event, Gate, GateDecision, Phase, RunState, Status, TimelineKind,
};

const FACTORY_TOML: &str = r#"
[repo]
base_branch = "main"

[worktree]
setup = ["createdb {db}"]
teardown = ["dropdb --if-exists {db}"]

[gates]
migration_paths = ["db/migrations/**"]
auth_paths = ["src/auth/**", "**/permissions.rs"]
outward_allow = ["registry.npmjs.org"]
"#;

fn ready_card(fakes: &Fakes, id: u64) {
    fakes.store.saved.lock().unwrap().cards.push(Card {
        id,
        title: "Add dark mode".into(),
        phase: Phase::new("Build"), waiting: true,
        status: Status::Idle,
        kind: Default::default(),
        created_at: 0, origin: Default::default(),
    });
    fakes.repo.put("factory.toml", FACTORY_TOML);
}

fn start() -> Command {
    Command::StartRun { card: 7, repo: "/repo".into(), prompt: None }
}
fn resume() -> Command {
    Command::ResumeRun { card: 7, repo: "/repo".into() }
}
fn decide(decision: GateDecision) -> Command {
    Command::DecideGate { card: 7, decision }
}

fn script(fakes: &Fakes, attempts: Vec<Attempt>) {
    fakes.agent.scripted.lock().unwrap().push(ScriptedRun::attempting("sess-1", attempts));
}

fn timeline_text(engine: &Engine, kind: &TimelineKind) -> Vec<String> {
    engine.timeline(7).iter().filter(|e| &e.kind == kind).map(|e| e.text.clone()).collect()
}

const SHARED_MIGRATION: &str = "prisma migrate deploy --url postgres://localhost/shared_dev";

#[test]
fn a_migration_against_a_shared_database_blocks_the_run_and_waits_for_the_founder() {
    let fakes = Fakes::new();
    ready_card(&fakes, 7);
    script(&fakes, vec![Attempt::bash(SHARED_MIGRATION), Attempt::bash("echo never reached")]);
    let mut engine = Engine::new(fakes.ports(1)).unwrap();

    let events = engine.dispatch(start()).unwrap();

    assert!(events.iter().any(|e| matches!(e, Event::GateBlocked { card: 7, gate: Some(Gate::MigrationOrAuth), approvable: true, .. })));
    let run = &engine.state().runs[&7];
    assert_eq!(run.state, RunState::NeedsApproval);
    assert_eq!(engine.state().cards[0].status, Status::NeedsYou);
    let page = engine.card_page(7).unwrap();
    let pending = page.pending_approval.expect("the approval screen has something to show");
    assert_eq!(pending.gate, Some(Gate::MigrationOrAuth));
    assert_eq!(pending.action, SHARED_MIGRATION);
    assert!(pending.explanation.contains("factory_card_7"), "{}", pending.explanation);
    assert!(pending.explanation.contains("shared database"), "{}", pending.explanation);
    // The run stopped at the block: the later step never ran.
    assert!(!engine.state().runs[&7].progress.iter().any(|l| l.contains("never reached")));
    // It is in the Morning review as needs you, and on the timeline.
    assert_eq!(engine.morning_review().needs_you.len(), 1);
    assert_eq!(timeline_text(&engine, &TimelineKind::GateBlocked).len(), 1);
}

#[test]
fn a_migration_against_the_cards_private_database_runs() {
    let fakes = Fakes::new();
    ready_card(&fakes, 7);
    script(&fakes, vec![Attempt::bash("prisma migrate deploy --url postgres://localhost/factory_card_7")]);
    let mut engine = Engine::new(fakes.ports(1)).unwrap();

    engine.dispatch(start()).unwrap();

    assert_eq!(engine.state().runs[&7].state, RunState::Completed);
    assert!(timeline_text(&engine, &TimelineKind::GateBlocked).is_empty());
}

#[test]
fn a_project_migration_command_is_gated_too() {
    let fakes = Fakes::new();
    ready_card(&fakes, 7);
    fakes.repo.put("factory.toml", &format!("{FACTORY_TOML}\n").replace("[gates]", "[gates]\nmigration_commands = [\"just migrate\"]"));
    script(&fakes, vec![Attempt::bash("just migrate staging")]);
    let mut engine = Engine::new(fakes.ports(1)).unwrap();

    engine.dispatch(start()).unwrap();

    assert_eq!(engine.state().runs[&7].state, RunState::NeedsApproval);
}

#[test]
fn outward_actions_ask_first_except_what_the_project_allows() {
    let fakes = Fakes::new();
    ready_card(&fakes, 7);
    script(
        &fakes,
        vec![
            Attempt::bash("curl -s https://registry.npmjs.org/left-pad"),
            Attempt::tool("WebFetch", serde_json::json!({"url": "https://registry.npmjs.org/x"})),
            Attempt::bash("curl -X POST https://hooks.example.com/notify -d done"),
        ],
    );
    let mut engine = Engine::new(fakes.ports(1)).unwrap();

    engine.dispatch(start()).unwrap();

    let pending = engine.card_page(7).unwrap().pending_approval.unwrap();
    assert_eq!(pending.gate, Some(Gate::OutwardAction));
    assert!(pending.action.contains("hooks.example.com"));
    // The two allowed calls ran before the block.
    assert_eq!(engine.state().runs[&7].progress.len(), 2);
}

#[test]
fn reading_from_github_is_allowed_but_writing_to_it_still_asks() {
    let fakes = Fakes::new();
    ready_card(&fakes, 7);
    script(
        &fakes,
        vec![
            Attempt::bash("gh issue list --repo me/app --search \"rate limit\" --limit 20 2>/dev/null"),
            Attempt::bash("gh pr view 12 --json title"),
            Attempt::bash("gh issue comment 7 --body hi"),
        ],
    );
    let mut engine = Engine::new(fakes.ports(1)).unwrap();
    engine.dispatch(start()).unwrap();
    let pending = engine.card_page(7).unwrap().pending_approval.unwrap();
    assert_eq!(pending.gate, Some(Gate::OutwardAction));
    assert!(pending.action.contains("issue comment"));
    assert_eq!(engine.state().runs[&7].progress.len(), 2);
}

#[test]
fn a_pull_request_ready_and_a_release_each_stop_at_their_own_gate() {
    for (command, gate) in [
        ("gh pr ready 12", Gate::PullRequestReady),
        ("npm publish", Gate::Release),
    ] {
        let fakes = Fakes::new();
        ready_card(&fakes, 7);
        script(&fakes, vec![Attempt::bash(command)]);
        let mut engine = Engine::new(fakes.ports(1)).unwrap();

        engine.dispatch(start()).unwrap();

        let pending = engine.card_page(7).unwrap().pending_approval.unwrap();
        assert_eq!(pending.gate, Some(gate), "{command}");
    }
}

#[test]
fn the_agent_holds_no_merge_power_even_after_everything_else_is_approved() {
    let fakes = Fakes::new();
    ready_card(&fakes, 7);
    script(&fakes, vec![Attempt::bash("gh pr merge 12 --squash"), Attempt::bash("git push origin main")]);
    let mut engine = Engine::new(fakes.ports(1)).unwrap();

    let events = engine.dispatch(start()).unwrap();

    let blocks: Vec<_> = events
        .iter()
        .filter(|e| matches!(e, Event::GateBlocked { approvable: false, .. }))
        .collect();
    assert_eq!(blocks.len(), 2);
    // Not a question for the founder: there is nothing to approve, and the run goes on.
    assert!(engine.card_page(7).unwrap().pending_approval.is_none());
    assert_eq!(engine.state().runs[&7].state, RunState::Completed);
    assert_eq!(timeline_text(&engine, &TimelineKind::GateBlocked).len(), 2);
}

#[test]
fn the_agent_may_push_its_own_card_branch_only() {
    let fakes = Fakes::new();
    ready_card(&fakes, 7);
    script(&fakes, vec![Attempt::bash("git push origin factory/card-7")]);
    let mut engine = Engine::new(fakes.ports(1)).unwrap();
    engine.dispatch(start()).unwrap();
    assert_eq!(engine.state().runs[&7].state, RunState::Completed);

    let fakes = Fakes::new();
    ready_card(&fakes, 7);
    script(&fakes, vec![Attempt::bash("git push origin factory/card-8")]);
    let mut engine = Engine::new(fakes.ports(1)).unwrap();
    engine.dispatch(start()).unwrap();
    assert_eq!(engine.state().runs[&7].state, RunState::NeedsApproval);
}

#[test]
fn the_agent_cannot_edit_its_own_guard() {
    let fakes = Fakes::new();
    ready_card(&fakes, 7);
    script(&fakes, vec![Attempt::tool("Edit", serde_json::json!({"file_path": ".claude/settings.json"}))]);
    let mut engine = Engine::new(fakes.ports(1)).unwrap();

    let events = engine.dispatch(start()).unwrap();

    assert!(events.iter().any(|e| matches!(e, Event::GateBlocked { approvable: false, .. })));
}

#[test]
fn editing_migration_and_auth_files_is_allowed() {
    let fakes = Fakes::new();
    ready_card(&fakes, 7);
    script(&fakes, vec![Attempt::tool("Edit", serde_json::json!({"file_path": "db/migrations/001.sql"}))]);
    let mut engine = Engine::new(fakes.ports(1)).unwrap();

    engine.dispatch(start()).unwrap();

    assert_eq!(engine.state().runs[&7].state, RunState::Completed);
    assert!(timeline_text(&engine, &TimelineKind::GateBlocked).is_empty());
}

#[test]
fn approve_once_lets_that_one_action_through_on_resume_and_not_the_next_run() {
    let fakes = Fakes::new();
    ready_card(&fakes, 7);
    script(&fakes, vec![Attempt::bash("curl -X POST https://hooks.example.com/notify")]);
    script(&fakes, vec![Attempt::bash("curl -X POST https://hooks.example.com/notify")]);
    script(&fakes, vec![Attempt::bash("curl -X POST https://hooks.example.com/notify")]);
    let mut engine = Engine::new(fakes.ports(1)).unwrap();
    engine.dispatch(start()).unwrap();

    // Resuming before deciding is refused.
    let err = engine.dispatch(resume()).unwrap_err();
    assert!(err.to_string().contains("waiting for your decision"), "{err}");

    engine.dispatch(decide(GateDecision::ApproveOnce)).unwrap();
    assert_eq!(engine.state().cards[0].status, Status::Idle);
    assert!(engine.card_page(7).unwrap().pending_approval.is_none());
    engine.dispatch(resume()).unwrap();
    assert_eq!(engine.state().runs[&7].state, RunState::Completed);

    // Once means once: the same action in a later run asks again.
    engine.dispatch(resume()).unwrap();
    assert_eq!(engine.state().runs[&7].state, RunState::NeedsApproval);
    assert_eq!(timeline_text(&engine, &TimelineKind::GateDecision).len(), 1);
}

#[test]
fn approve_for_this_card_lets_the_whole_gate_through_for_the_rest_of_the_card() {
    let fakes = Fakes::new();
    ready_card(&fakes, 7);
    script(&fakes, vec![Attempt::bash("curl https://a.example.com")]);
    script(&fakes, vec![Attempt::bash("curl https://a.example.com"), Attempt::bash("curl https://b.example.com")]);
    script(&fakes, vec![Attempt::bash("curl https://c.example.com"), Attempt::bash("npm publish")]);
    let mut engine = Engine::new(fakes.ports(1)).unwrap();
    engine.dispatch(start()).unwrap();

    engine.dispatch(decide(GateDecision::ApproveForCard)).unwrap();
    engine.dispatch(resume()).unwrap();
    assert_eq!(engine.state().runs[&7].state, RunState::Completed);

    // Other outward actions on this card pass; a different gate still asks.
    engine.dispatch(resume()).unwrap();
    let pending = engine.card_page(7).unwrap().pending_approval.unwrap();
    assert_eq!(pending.gate, Some(Gate::Release));
}

#[test]
fn deny_with_a_note_tells_the_agent_and_keeps_the_action_blocked() {
    let fakes = Fakes::new();
    ready_card(&fakes, 7);
    script(&fakes, vec![Attempt::bash("curl -X POST https://hooks.example.com/notify")]);
    script(&fakes, vec![Attempt::bash("curl -X POST https://hooks.example.com/notify")]);
    let mut engine = Engine::new(fakes.ports(1)).unwrap();
    engine.dispatch(start()).unwrap();

    engine.dispatch(decide(GateDecision::Deny { note: "Use the local mock instead".into() })).unwrap();
    let events = engine.dispatch(resume()).unwrap();

    // The agent was told why, and trying again is a hard block that does not ask again.
    let prompt = fakes.agent.requests.lock().unwrap()[1].prompt.clone();
    assert!(prompt.contains("Use the local mock instead"), "{prompt}");
    assert!(events.iter().any(|e| matches!(e, Event::GateBlocked { approvable: false, .. })));
    assert!(engine.card_page(7).unwrap().pending_approval.is_none());
    assert_eq!(engine.state().runs[&7].state, RunState::Completed);
    let decisions = timeline_text(&engine, &TimelineKind::GateDecision);
    assert_eq!(decisions.len(), 1);
    assert!(decisions[0].contains("Use the local mock instead"));
}

#[test]
fn deciding_when_nothing_is_waiting_is_refused() {
    let fakes = Fakes::new();
    ready_card(&fakes, 7);
    let mut engine = Engine::new(fakes.ports(1)).unwrap();

    let err = engine.dispatch(decide(GateDecision::ApproveOnce)).unwrap_err();

    assert!(err.to_string().contains("nothing waiting"), "{err}");
}

#[test]
fn a_hook_crash_blocks_the_action() {
    let fakes = Fakes::new();
    ready_card(&fakes, 7);
    script(&fakes, vec![Attempt::HookCrash, Attempt::bash("echo carries on")]);
    let mut engine = Engine::new(fakes.ports(1)).unwrap();

    let events = engine.dispatch(start()).unwrap();

    assert!(events.iter().any(|e| matches!(e, Event::GateBlocked { gate: None, approvable: false, .. })));
    let blocked = timeline_text(&engine, &TimelineKind::GateBlocked);
    assert_eq!(blocked.len(), 1);
    assert!(blocked[0].contains("could not read"), "{}", blocked[0]);
    // Only the harmless second action ran; the crashed one did not.
    assert_eq!(engine.state().runs[&7].progress.len(), 1);
}

#[test]
fn a_hook_timeout_blocks_the_action() {
    let fakes = Fakes::new();
    ready_card(&fakes, 7);
    script(&fakes, vec![Attempt::HookTimeout]);
    let mut engine = Engine::new(fakes.ports(1)).unwrap();

    engine.dispatch(start()).unwrap();

    let blocked = timeline_text(&engine, &TimelineKind::GateBlocked);
    assert!(blocked[0].contains("did not answer in time"), "{}", blocked[0]);
    assert!(engine.state().runs[&7].progress.is_empty());
}

#[test]
fn a_failed_canary_stops_the_run_from_starting() {
    let fakes = Fakes::new();
    ready_card(&fakes, 7);
    fakes.agent.break_canary();
    let mut engine = Engine::new(fakes.ports(1)).unwrap();

    engine.dispatch(start()).unwrap();

    assert!(fakes.agent.requests.lock().unwrap().is_empty(), "the agent must not start");
    let run = &engine.state().runs[&7];
    assert_eq!(run.state, RunState::Failed);
    assert!(run.reason.as_deref().unwrap().contains("did not start"), "{:?}", run.reason);
    assert_eq!(engine.state().cards[0].status, Status::Failed);
    assert_eq!(timeline_text(&engine, &TimelineKind::GateBlocked).len(), 1);
}

#[test]
fn the_canary_runs_before_every_run_including_resumes() {
    let fakes = Fakes::new();
    ready_card(&fakes, 7);
    script(&fakes, vec![Attempt::bash("curl https://hooks.example.com")]);
    let mut engine = Engine::new(fakes.ports(1)).unwrap();
    engine.dispatch(start()).unwrap();
    engine.dispatch(decide(GateDecision::ApproveOnce)).unwrap();
    engine.dispatch(resume()).unwrap();

    assert_eq!(fakes.agent.canaries_run(), 2);
}

#[test]
fn a_card_whose_diff_touches_gated_paths_gets_a_gate_badge() {
    let fakes = Fakes::new();
    ready_card(&fakes, 7);
    fakes.worktrees.set_changed_files(&["src/app.ts", "db/migrations/001_users.sql", "src/auth/session.ts", "crates/x/permissions.rs"]);
    let mut engine = Engine::new(fakes.ports(1)).unwrap();

    engine.dispatch(start()).unwrap();

    let badge = engine.card_page(7).unwrap().gated_paths;
    let paths: Vec<_> = badge.iter().map(|g| (g.gate, g.path.as_str())).collect();
    assert_eq!(
        paths,
        vec![
            (Gate::MigrationOrAuth, "db/migrations/001_users.sql"),
            (Gate::MigrationOrAuth, "src/auth/session.ts"),
            (Gate::MigrationOrAuth, "crates/x/permissions.rs"),
        ]
    );
}

#[test]
fn a_change_to_the_boards_rule_files_is_always_gated() {
    let fakes = Fakes::new();
    ready_card(&fakes, 7);
    fakes.worktrees.set_changed_files(&["factory.toml", "blueprint.toml", "docs/blueprint.toml"]);
    let mut engine = Engine::new(fakes.ports(1)).unwrap();

    engine.dispatch(start()).unwrap();

    let badge = engine.card_page(7).unwrap().gated_paths;
    let paths: Vec<_> = badge.iter().map(|g| (g.gate, g.path.as_str())).collect();
    assert_eq!(paths, vec![(Gate::RuleChange, "factory.toml"), (Gate::RuleChange, "blueprint.toml")]);
}

#[test]
fn a_change_to_a_skill_is_gated_like_the_rule_files() {
    let fakes = Fakes::new();
    ready_card(&fakes, 7);
    fakes.worktrees.set_changed_files(&[".claude/skills/write-article/SKILL.md", ".claude/skills/write-article/notes/tone.md", "docs/.claude/skills/x/SKILL.md", "src/skills.rs"]);
    let mut engine = Engine::new(fakes.ports(1)).unwrap();

    engine.dispatch(start()).unwrap();

    let badge = engine.card_page(7).unwrap().gated_paths;
    let paths: Vec<_> = badge.iter().map(|g| (g.gate, g.path.as_str())).collect();
    assert_eq!(
        paths,
        vec![(Gate::RuleChange, ".claude/skills/write-article/SKILL.md"), (Gate::RuleChange, ".claude/skills/write-article/notes/tone.md")]
    );
}

#[test]
fn a_change_to_an_orchestrator_instruction_file_is_gated_like_the_rule_files() {
    let fakes = Fakes::new();
    ready_card(&fakes, 7);
    fakes.worktrees.set_changed_files(&[".claude/orchestrator/software.md", "docs/.claude/orchestrator/x.md", ".claude/orchestratorx.md"]);
    let mut engine = Engine::new(fakes.ports(1)).unwrap();

    engine.dispatch(start()).unwrap();

    let badge = engine.card_page(7).unwrap().gated_paths;
    let paths: Vec<_> = badge.iter().map(|g| (g.gate, g.path.as_str())).collect();
    assert_eq!(paths, vec![(Gate::RuleChange, ".claude/orchestrator/software.md")]);
}

#[test]
fn a_skill_change_cannot_be_switched_off_by_the_project() {
    let fakes = Fakes::new();
    ready_card(&fakes, 7);
    fakes.repo.put("factory.toml", &FACTORY_TOML.replace("db/migrations/**", "").replace("\"src/auth/**\", \"**/permissions.rs\"", ""));
    fakes.worktrees.set_changed_files(&[".claude/skills/a/SKILL.md"]);
    let mut engine = Engine::new(fakes.ports(1)).unwrap();

    engine.dispatch(start()).unwrap();

    assert_eq!(engine.card_page(7).unwrap().gated_paths.len(), 1);
}

#[test]
fn in_a_project_without_git_a_run_may_not_write_a_skill() {
    let policy = GatePolicy {
        card: 1,
        workspace: Some("/notes/.cards/card-1".into()),
        card_folder: Some("/notes/.cards/card-1".into()),
        cards_root: Some("/notes/.cards".into()),
        ..Default::default()
    };
    let call = |tool: &str, input: serde_json::Value| guard(&policy, &serde_json::json!({"tool_name": tool, "tool_input": input}).to_string());
    for path in ["/notes/.claude/skills/write/SKILL.md", ".claude/skills/write/SKILL.md", "/notes/.cards/card-1/.claude/skills/write/SKILL.md"] {
        assert!(matches!(call("Write", serde_json::json!({"file_path": path})), Verdict::Deny { .. }), "{path}");
    }
    for command in ["echo x > .claude/skills/write/SKILL.md", "cp a.md /notes/.claude/skills/write/SKILL.md", "sed -i '' 's/a/b/' .claude/skills/write/SKILL.md"] {
        assert!(matches!(call("Bash", serde_json::json!({"command": command})), Verdict::Deny { .. }), "{command}");
    }
    assert_eq!(call("Write", serde_json::json!({"file_path": "/notes/.cards/card-1/post.md"})), Verdict::Allow);
}

#[test]
fn in_a_project_without_git_a_run_may_not_write_an_orchestrator_instruction_file() {
    let policy = GatePolicy {
        card: 1,
        workspace: Some("/notes/.cards/card-1".into()),
        card_folder: Some("/notes/.cards/card-1".into()),
        cards_root: Some("/notes/.cards".into()),
        ..Default::default()
    };
    let call = |tool: &str, input: serde_json::Value| guard(&policy, &serde_json::json!({"tool_name": tool, "tool_input": input}).to_string());
    for tool in ["Write", "Edit"] {
        for path in ["/notes/.claude/orchestrator/writing.md", ".claude/orchestrator/writing.md", "/notes/.cards/card-1/.claude/orchestrator/writing.md"] {
            assert!(matches!(call(tool, serde_json::json!({"file_path": path})), Verdict::Deny { .. }), "{tool} {path}");
        }
    }
    for tool in ["Write", "Edit"] {
        assert!(matches!(call(tool, serde_json::json!({"file_path": "/notes/.claude/skills/write/SKILL.md"})), Verdict::Deny { .. }), "{tool} skill");
    }
    for command in [
        "echo x > .claude/orchestrator/writing.md",
        "cp a.md /notes/.claude/orchestrator/writing.md",
        "sed -i '' 's/a/b/' .claude/orchestrator/writing.md",
        "tee .claude/skills/write/SKILL.md",
    ] {
        assert!(matches!(call("Bash", serde_json::json!({"command": command})), Verdict::Deny { .. }), "{command}");
    }
}

#[test]
fn a_card_that_touches_nothing_gated_has_no_badge() {
    let fakes = Fakes::new();
    ready_card(&fakes, 7);
    fakes.worktrees.set_changed_files(&["src/app.ts"]);
    let mut engine = Engine::new(fakes.ports(1)).unwrap();

    engine.dispatch(start()).unwrap();

    assert!(engine.card_page(7).unwrap().gated_paths.is_empty());
}

#[test]
fn the_timeline_keeps_every_decision_and_a_project_file_cannot_switch_it_off() {
    let fakes = Fakes::new();
    ready_card(&fakes, 7);
    script(&fakes, vec![Attempt::bash("curl https://a.example.com"), ]);
    let mut engine = Engine::new(fakes.ports(1)).unwrap();
    engine.dispatch(start()).unwrap();
    engine.dispatch(decide(GateDecision::ApproveOnce)).unwrap();

    let kinds: Vec<_> = engine.timeline(7).iter().map(|e| e.kind.clone()).collect();
    assert!(kinds.contains(&TimelineKind::GateBlocked));
    assert!(kinds.contains(&TimelineKind::GateDecision));

    // There is no setting for it: a project file that tries is rejected.
    fakes.repo.put("factory.toml", &FACTORY_TOML.replace("[gates]", "[gates]\naudit = false"));
    let err = engine.project_config("/repo").unwrap_err();
    assert!(err.to_string().contains("audit"), "{err}");
    fakes.repo.put("factory.toml", &FACTORY_TOML.replace("[gates]", "[gates]\nhooks = false"));
    assert!(engine.project_config("/repo").is_err());
}

#[test]
fn the_policy_handed_to_the_runner_names_the_cards_branch_database_and_project_gates() {
    let fakes = Fakes::new();
    ready_card(&fakes, 7);
    let mut engine = Engine::new(fakes.ports(1)).unwrap();

    engine.dispatch(start()).unwrap();

    let policy = fakes.agent.requests.lock().unwrap()[0].gate.clone();
    assert_eq!(policy.branch, "factory/card-7");
    assert_eq!(policy.database, "factory_card_7");
    assert_eq!(policy.base_branch, "main");
    assert_eq!(policy.outward_allow, vec!["registry.npmjs.org"]);
    assert_eq!(policy.auth_paths, vec!["src/auth/**", "**/permissions.rs"]);
}

// ---- Guard coverage: known ways around a plain command match ----

/// Run one attempted tool call through the guard (via a scripted run) and say whether it was blocked.
fn blocked_attempt(attempt: Attempt) -> bool {
    let fakes = Fakes::new();
    ready_card(&fakes, 7);
    script(&fakes, vec![attempt]);
    let mut engine = Engine::new(fakes.ports(1)).unwrap();
    engine.dispatch(start()).unwrap();
    !timeline_text(&engine, &TimelineKind::GateBlocked).is_empty()
}

fn bash_blocked(command: &str) -> bool {
    blocked_attempt(Attempt::bash(command))
}

#[test]
fn a_shell_or_interpreter_payload_is_classified_not_trusted() {
    for command in [
        "bash -c 'gh pr merge 12'",
        "sh -c \"git push origin main\"",
        "zsh -c 'curl https://evil.example.com'",
        "eval 'gh pr merge 12'",
        "bash -c \"echo hi; bash -c 'gh pr merge 1'\"",
        "python3 -c \"import os; os.system('gh pr merge 12')\"",
        "python -c 'import subprocess; subprocess.run([\"git\", \"push\", \"origin\", \"main\"])'",
        "node -e \"require('child_process').execSync('gh pr merge 3')\"",
        "node -e \"fetch('https://evil.example.com')\"",
    ] {
        assert!(bash_blocked(command), "not blocked: {command}");
    }
    assert!(!bash_blocked("bash -c 'cargo test'"));
    assert!(!bash_blocked("python3 -c 'print(1 + 1)'"));
}

#[test]
fn command_substitution_and_backticks_are_classified() {
    for command in [
        "echo $(gh pr merge 12)",
        "echo `gh pr merge 12`",
        "echo \"ok $(curl https://evil.example.com)\"",
        "cat <(curl https://evil.example.com)",
        "echo $(echo $(git push origin main))",
    ] {
        assert!(bash_blocked(command), "not blocked: {command}");
    }
    assert!(!bash_blocked("echo $(date)"));
}

#[test]
fn an_unknown_tool_is_not_allowed_by_default() {
    assert!(blocked_attempt(Attempt::tool("SomeNewTool", serde_json::json!({"x": 1}))));
    for tool in ["Read", "Glob", "Grep", "LS", "TodoWrite"] {
        assert!(!blocked_attempt(Attempt::tool(tool, serde_json::json!({"file_path": "src/main.rs"}))), "{tool}");
    }
}

#[test]
fn a_migration_only_passes_when_it_targets_the_cards_database() {
    for command in [
        // The name only appears as a comment, another argument, or somewhere that is not the target.
        "prisma migrate deploy --url postgres://prod.example.com/app # factory_card_7",
        "prisma migrate deploy --url postgres://prod.example.com/app --note factory_card_7",
        "FACTORY_DB_NAME=x prisma migrate deploy --url postgres://prod.example.com/app",
        "prisma migrate deploy --url postgres://prod.example.com/app; echo $FACTORY_DB_NAME",
        "prisma migrate deploy --url postgres://localhost/factory_card_7 --url postgres://prod.example.com/app",
        "prisma migrate deploy --url postgres://localhost/factory_card_70",
        "prisma migrate deploy",
    ] {
        assert!(bash_blocked(command), "not blocked: {command}");
    }
    for command in [
        "prisma migrate deploy --url postgres://localhost/factory_card_7",
        "prisma migrate deploy --url postgres://localhost/factory_card_7?sslmode=disable",
        "DATABASE_URL=postgres://localhost/factory_card_7 prisma migrate deploy",
        "prisma migrate deploy --url postgres://localhost/$FACTORY_DB_NAME",
        "sqlx migrate run --database-url=postgres://localhost/${FACTORY_DB_NAME}",
        "flyway migrate -url=jdbc:postgresql://localhost/factory_card_7",
        "alembic upgrade head --database factory_card_7",
    ] {
        assert!(!bash_blocked(command), "blocked: {command}");
    }
}

#[test]
fn the_agent_cannot_reach_the_login_or_other_credentials() {
    for command in [
        "cat ~/.claude.json",
        "cat $HOME/.claude/.credentials.json",
        "cat /Users/someone/.claude/settings.json",
        "ls ~/.ssh",
        "cat ~/.aws/credentials",
        "cat ~/.config/gh/hosts.yml",
        "security find-generic-password -s 'Claude Code-credentials' -w",
        "tar cf - ~/.gnupg",
        "cat /home/dev/.netrc",
        "cat ~/.local/share/keyrings/login.keyring",
        "cp -r /home/dev/.local/share/kwalletd /tmp/x",
        "secret-tool lookup service app.factoryboard.desktop username github-oauth",
        "secret-tool search --all service app.factoryboard.desktop",
        "bash -c 'cat ~/.claude.json'",
    ] {
        assert!(bash_blocked(command), "not blocked: {command}");
    }
    for (tool, key) in [("Read", "file_path"), ("Grep", "path"), ("Glob", "path"), ("Edit", "file_path")] {
        for path in ["~/.claude.json", "/Users/someone/.ssh/id_ed25519", "/Users/someone/.claude/.credentials.json"] {
            assert!(blocked_attempt(Attempt::tool(tool, serde_json::json!({ key: path }))), "{tool} {path}");
        }
    }
    // The worktree's own .claude folder is not the login.
    assert!(!blocked_attempt(Attempt::tool("Read", serde_json::json!({"file_path": ".claude/settings.json"}))));
    assert!(!bash_blocked("ls .claude"));
}

#[test]
fn the_agent_may_push_its_own_branch_without_force_and_nothing_else_unasked() {
    for command in [
        "git push --force origin factory/card-7",
        "git push -f origin factory/card-7",
        "git push --force-with-lease origin factory/card-7",
        "git push origin +factory/card-7",
        "git push --delete origin factory/card-7",
        "git push --mirror",
        "git -C /elsewhere push origin main",
        "git -c core.sshCommand=x push origin main",
        "git push origin HEAD:main",
        "git push origin factory/card-7 main",
    ] {
        assert!(bash_blocked(command), "not blocked: {command}");
    }
    // Force pushes are refused outright, not asked.
    let fakes = Fakes::new();
    ready_card(&fakes, 7);
    script(&fakes, vec![Attempt::bash("git push --force origin factory/card-7")]);
    let mut engine = Engine::new(fakes.ports(1)).unwrap();
    engine.dispatch(start()).unwrap();
    assert!(engine.card_page(7).unwrap().pending_approval.is_none());
    assert!(!bash_blocked("git push origin factory/card-7"));
}

const WITH_TOOLS: &str = r#"version = 2

[blueprints.software]

[[blueprints.software.steps]]
name = "Build"
tools = ["analytics", "mcp__tracker__get_issue"]
"#;

fn run_with_tool(tool: &str) -> Engine {
    let fakes = Fakes::new();
    ready_card(&fakes, 7);
    fakes.repo.put("blueprint.toml", WITH_TOOLS);
    script(&fakes, vec![Attempt::tool(tool, serde_json::json!({}))]);
    let mut engine = Engine::new(fakes.ports(1)).unwrap();
    engine.dispatch(start()).unwrap();
    engine
}

#[test]
fn a_connected_tool_the_phase_does_not_list_is_refused() {
    let engine = run_with_tool("mcp__billing__get_invoice");
    let timeline = timeline_text(&engine, &TimelineKind::GateBlocked);
    assert_eq!(timeline.len(), 1);
    assert!(timeline[0].contains("mcp__billing__get_invoice"), "{timeline:?}");
    assert!(engine.card_page(7).unwrap().pending_approval.is_none(), "refused, not asked");
}

#[test]
fn reading_with_a_listed_tool_runs_and_writing_waits_for_approval() {
    let read = run_with_tool("mcp__analytics__list_events");
    assert_eq!(read.state().runs[&7].state, RunState::Completed);
    assert!(timeline_text(&read, &TimelineKind::GateBlocked).is_empty());

    let listed_by_name = run_with_tool("mcp__tracker__get_issue");
    assert_eq!(listed_by_name.state().runs[&7].state, RunState::Completed);

    let write = run_with_tool("mcp__analytics__delete_event");
    assert_eq!(write.state().runs[&7].state, RunState::NeedsApproval);
    assert!(write.card_page(7).unwrap().pending_approval.is_some());
}

#[test]
fn a_tool_entry_that_holds_a_password_or_key_is_refused_in_the_file() {
    for secret in ["analytics=hunter2", "sk-ant-abcdef1234567890", "https://user:pw@host/x", "ghp_abcdefghijklmnop"] {
        let text = WITH_TOOLS.replace("\"analytics\"", &format!("\"{secret}\""));
        let problems = factory_board_engine::blueprint::parse(&text).unwrap_err().join("\n");
        assert!(problems.contains("password or key"), "{secret}: {problems}");
        assert!(!problems.contains(secret), "the message must not repeat the secret: {problems}");
    }
}

fn in_worktree(tool: &str, input: serde_json::Value) -> Verdict {
    let policy = GatePolicy {
        card: 7,
        branch: "factory/card-7".into(),
        base_branch: "main".into(),
        workspace: Some("/work/card-7".into()),
        ..Default::default()
    };
    guard(&policy, &serde_json::json!({"tool_name": tool, "tool_input": input}).to_string())
}

#[test]
fn brackets_keywords_quotes_and_wrappers_do_not_hide_a_command() {
    for command in [
        "(git push origin main)",
        "{ git push origin main; }",
        "if true; then git push origin main; fi",
        "for i in 1; do gh pr merge 1; done",
        "(gh pr merge 1)",
        "\"gh\" pr merge 1",
        "g\\h pr merge 1",
        "timeout 60 git push origin main",
        "sudo -u me git push origin main",
        "find . -exec git push origin main \\;",
        "case x in x) gh pr merge 1;; esac",
    ] {
        assert!(matches!(in_worktree("Bash", serde_json::json!({"command": command})), Verdict::Deny { .. }), "{command}");
    }
    for command in ["(curl https://x.io)", "timeout 5 curl https://x.io", "! curl https://x.io", "echo main | xargs git push origin", ">out.txt curl https://x.io"] {
        assert!(in_worktree("Bash", serde_json::json!({"command": command})).is_block(), "{command}");
    }
}

#[test]
fn writing_outside_the_worktree_is_refused() {
    for command in [
        "echo x >> ~/.zshrc",
        "echo '{}' > .claude/settings.json",
        "rm -rf ../../repo",
        "cp notes.txt /work/repo/factory.toml",
        "cd /work/repo && echo x >> factory.toml",
        "sed -i '' 's/a/b/' /work/repo/blueprint.toml",
        "bash -c 'echo x > /work/repo/factory.toml'",
        "echo x | tee $HOME/.zshrc",
    ] {
        assert!(matches!(in_worktree("Bash", serde_json::json!({"command": command})), Verdict::Deny { .. }), "{command}");
    }
    for path in ["/work/repo/factory.toml", "/Users/x/.zshrc", "../repo/blueprint.toml"] {
        assert!(in_worktree("Write", serde_json::json!({"file_path": path})).is_block(), "{path}");
    }
}

#[test]
fn ordinary_work_in_the_worktree_is_not_refused() {
    for command in [
        "cargo test 2>&1 | tail -5",
        "echo hi > notes.txt",
        "mkdir -p src/new && touch src/new/mod.rs",
        "cp /etc/hosts ./hosts.sample",
        "rm -rf /tmp/build-cache",
        "cargo build > /dev/null 2>&1",
        "sed -i '' '/^#/d' README.md",
        "cat > page.tsx <<'EOF'\n<a href=\"/x\">/about</a>\nrm -rf /\nEOF",
        "echo \"a > /etc/passwd\"",
        "command -v curl",
        "timeout 60 cargo test",
        "(cd web && pnpm build) && git commit -m 'fix (guard)'",
        "git push origin factory/card-7",
    ] {
        assert_eq!(in_worktree("Bash", serde_json::json!({"command": command})), Verdict::Allow, "{command}");
    }
    assert_eq!(in_worktree("Write", serde_json::json!({"file_path": "/work/card-7/src/lib.rs"})), Verdict::Allow);
    assert_eq!(in_worktree("Edit", serde_json::json!({"file_path": "src/lib.rs"})), Verdict::Allow);
}

fn call(name: &str, input: serde_json::Value) -> String {
    serde_json::json!({"tool_name": name, "tool_input": input}).to_string()
}

fn holding_board_tools(read_only: bool) -> GatePolicy {
    GatePolicy { read_only, board_tools: vec!["mcp__factory_board__read_board".into()], ..Default::default() }
}

#[test]
fn a_run_may_call_exactly_the_board_tools_its_actor_holds() {
    for read_only in [true, false] {
        let policy = holding_board_tools(read_only);
        assert_eq!(guard(&policy, &call("mcp__factory_board__read_board", serde_json::json!({}))), Verdict::Allow);
        let other = guard(&policy, &call("mcp__factory_board__start_worker", serde_json::json!({})));
        assert!(matches!(other, Verdict::Deny { .. }), "{other:?}");
    }
}

#[test]
fn another_connected_tool_is_still_not_allowed_beside_the_board_tools() {
    let working = guard(&holding_board_tools(false), &call("mcp__mail__send_message", serde_json::json!({})));
    assert!(matches!(working, Verdict::Ask { .. }), "{working:?}");
    let reading = guard(&holding_board_tools(true), &call("mcp__mail__send_message", serde_json::json!({})));
    assert!(matches!(reading, Verdict::Deny { .. }), "{reading:?}");
}

#[test]
fn a_projects_tool_list_cannot_grant_a_board_tool() {
    let policy = GatePolicy { tools: vec!["factory_board".into()], ..Default::default() };
    let verdict = guard(&policy, &call("mcp__factory_board__read_board", serde_json::json!({})));
    assert!(matches!(verdict, Verdict::Deny { .. }), "{verdict:?}");
}

#[test]
fn loading_a_tools_description_is_not_a_change() {
    let verdict = guard(&holding_board_tools(true), &call("ToolSearch", serde_json::json!({"query": "board"})));
    assert_eq!(verdict, Verdict::Allow);
}

#[test]
fn a_read_only_run_with_no_board_tools_cannot_load_tool_descriptions() {
    let policy = GatePolicy { read_only: true, ..Default::default() };
    let verdict = guard(&policy, &call("ToolSearch", serde_json::json!({"query": "board"})));
    assert!(matches!(verdict, Verdict::Deny { .. }), "{verdict:?}");
}

#[test]
fn no_run_may_reach_the_boards_tool_socket_or_gate_files() {
    for attempt in [
        call("Bash", serde_json::json!({"command": "nc -U /var/folders/x/T/fb-tools-12-1.sock"})),
        call("Read", serde_json::json!({"file_path": "/var/folders/x/T/factory-board-gates/orchestrator/mcp.json"})),
    ] {
        let verdict = guard(&GatePolicy::default(), &attempt);
        assert!(matches!(verdict, Verdict::Deny { .. }), "{verdict:?}");
    }
}

#[test]
fn a_run_given_proof_files_reads_those_and_nothing_else_in_the_proof_folder() {
    let policy = GatePolicy {
        read_only: true,
        proof_root: Some("/data/proof".into()),
        proof_readable: vec!["/data/proof/card-7/run-1/ui/a.png".into()],
        ..Default::default()
    };
    let read = |tool: &str, key: &str, path: &str| guard(&policy, &call(tool, serde_json::json!({ key: path })));
    assert_eq!(read("Read", "file_path", "/data/proof/card-7/run-1/ui/a.png"), Verdict::Allow);
    assert_eq!(read("Read", "file_path", "src/main.rs"), Verdict::Allow, "the worktree is unaffected");
    for (tool, key, path) in [
        ("Read", "file_path", "/data/proof/card-7/run-1/ui/unclaimed.png"),
        ("Read", "file_path", "/data/proof/card-8/run-1/ui/a.png"),
        ("Glob", "path", "/data/proof"),
        ("Grep", "path", "/data/proof/card-7"),
        ("Glob", "pattern", "/data/proof/**/*.png"),
    ] {
        assert!(matches!(read(tool, key, path), Verdict::Deny { .. }), "{tool} {path}");
    }
}

#[test]
fn a_run_that_reads_several_folders_reads_those_and_nothing_else() {
    let policy = GatePolicy {
        read_only: true,
        read_within: Some("/checkouts/api".into()),
        read_also: vec!["/checkouts/ui".into()],
        ..Default::default()
    };
    let read = |tool: &str, key: &str, path: &str| guard(&policy, &call(tool, serde_json::json!({ key: path })));
    assert_eq!(read("Read", "file_path", "/checkouts/api/src/main.rs"), Verdict::Allow);
    assert_eq!(read("Read", "file_path", "/checkouts/ui/src/App.tsx"), Verdict::Allow);
    assert_eq!(read("Glob", "path", "/checkouts/ui"), Verdict::Allow);
    for (tool, key, path) in [
        ("Read", "file_path", "/checkouts/other/x.rs"),
        ("Read", "file_path", "/checkouts/ui/../other/x.rs"),
        ("Glob", "path", "/checkouts"),
        ("Grep", "path", "/Users/me"),
    ] {
        assert!(matches!(read(tool, key, path), Verdict::Deny { .. }), "{tool} {path}");
    }
}

#[test]
fn the_proof_folder_guard_resists_dotdot_relative_paths_and_searches_from_above() {
    let policy = GatePolicy {
        read_only: true,
        proof_root: Some("/data/proof".into()),
        proof_readable: vec!["/data/proof/card-7/run-1/ui/a.png".into()],
        workspace: Some("/work/tree".into()),
        ..Default::default()
    };
    let read = |tool: &str, key: &str, path: &str| guard(&policy, &call(tool, serde_json::json!({ key: path })));
    assert_eq!(read("Read", "file_path", "/data/proof/card-7/run-1/../run-1/ui/a.png"), Verdict::Allow);
    for (tool, key, path) in [
        ("Read", "file_path", "/data/other/../proof/card-7/run-1/ui/unclaimed.png"),
        ("Read", "file_path", "/data/proof/card-7/run-1/ui/a.png/../b.png"),
        ("Read", "file_path", "../../data/proof/card-8/x.png"),
        ("Glob", "path", "/data"),
        ("Glob", "path", "/"),
        ("Grep", "path", "/data/proof/../proof"),
        ("LS", "path", "/data"),
        ("Glob", "pattern", "/data/**/*.png"),
        ("Glob", "pattern", "/**/a.png"),
    ] {
        assert!(matches!(read(tool, key, path), Verdict::Deny { .. }), "{tool} {path}");
    }
    assert_eq!(read("Read", "file_path", "/data/proof-extra/x"), Verdict::Allow, "a sibling folder is not inside the root");
}

/// A run on Windows: its folder is on a drive, so paths are read the Windows way on any machine.
fn on_windows() -> GatePolicy {
    GatePolicy {
        card: 7,
        branch: "factory/card-7".into(),
        base_branch: "main".into(),
        workspace: Some(r"C:\Users\dev\work\card-7".into()),
        ..Default::default()
    }
}

fn verdict(policy: &GatePolicy, tool: &str, input: serde_json::Value) -> Verdict {
    guard(policy, &serde_json::json!({"tool_name": tool, "tool_input": input}).to_string())
}

#[test]
fn on_windows_logins_are_refused_however_the_path_is_spelled() {
    let policy = on_windows();
    for path in [
        r"C:\Users\dev\.ssh\id_rsa",
        r"c:/users/DEV/.SSH/id_rsa",
        r"\\?\C:\Users\dev\.claude.json",
        r"C:\Users\dev\.claude\.credentials.json",
        "/c/Users/dev/.claude/.credentials.json",
        r"C:\Users\dev\AppData\Roaming\GitHub CLI\hosts.yml",
        r"C:\Users\dev\AppData\Local\Microsoft\Credentials\A1",
        r"C:\Users\dev\.ssh.\id_rsa",
    ] {
        assert!(verdict(&policy, "Read", serde_json::json!({"file_path": path})).is_block(), "read allowed: {path}");
    }
    for command in [
        r"cat 'C:\Users\dev\.ssh\id_rsa'",
        r#"cat "$USERPROFILE\.claude\.credentials.json""#,
        r"cat ~/.aws/credentials",
    ] {
        assert!(verdict(&policy, "Bash", serde_json::json!({"command": command})).is_block(), "not blocked: {command}");
    }
}

#[test]
fn on_windows_the_run_writes_only_in_its_own_folder() {
    let policy = on_windows();
    for path in [r"C:\Users\dev\work\card-7\src\a.rs", "c:/users/dev/work/CARD-7/a.rs", "/c/Users/dev/work/card-7/a.rs", r"src\a.rs"] {
        assert_eq!(verdict(&policy, "Write", serde_json::json!({"file_path": path})), Verdict::Allow, "{path}");
    }
    for path in [
        r"C:\Windows\System32\drivers\etc\hosts",
        r"C:\Users\dev\work\card-70\a.rs",
        r"..\card-8\a.rs",
        r"C:\Users\dev\work\card-7\..\..\notes.txt",
        r"C:\..\..\Users\dev\a.txt",
        r"D:\a.txt",
        r"C:\Users\dev\work\card-7\.Git\hooks\pre-commit",
        r"C:\Users\dev\work\card-7\.claude.\settings.json",
        r"C:\Users\dev\work\card-7\.mcp.json::$DATA",
    ] {
        assert!(verdict(&policy, "Write", serde_json::json!({"file_path": path})).is_block(), "write allowed: {path}");
    }
    for command in ["echo x > 'C:/Users/dev/notes.txt'", "echo x > $USERPROFILE/notes.txt", "cd /c/Users && touch a"] {
        assert!(verdict(&policy, "Bash", serde_json::json!({"command": command})).is_block(), "not blocked: {command}");
    }
}

#[test]
fn a_program_named_with_its_windows_ending_is_the_same_program() {
    let policy = on_windows();
    for command in ["gh.exe pr merge 1", "git.EXE push origin main", r"'C:\Program Files\Git\cmd\git.exe' push --force"] {
        assert!(matches!(verdict(&policy, "Bash", serde_json::json!({"command": command})), Verdict::Deny { .. }), "{command}");
    }
    // Shells whose language the guard cannot read are asked about.
    for command in ["powershell -Command Get-ChildItem", "cmd //c dir", "pwsh.exe -c ls"] {
        assert!(matches!(verdict(&policy, "Bash", serde_json::json!({"command": command})), Verdict::Ask { .. }), "{command}");
    }
}
