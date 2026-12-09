//! Gates and approvals through the engine interface: scripted fake runner whose guard is the
//! same function the real hook calls.

use factory_board_engine::fakes::{Attempt, Fakes, ScriptedRun};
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
        phase: Phase::Ready,
        status: Status::Idle,
        kind: Default::default(),
        created_at: 0,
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
