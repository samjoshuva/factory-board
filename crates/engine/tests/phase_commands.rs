//! A phase's own commands: they run only once a person has approved the exact text, and a
//! changed command asks again. A checks phase's commands can stop a Card; a delivery's commands
//! run when the person delivers, by the board and never by an agent.

use factory_board_engine::fakes::{Fakes, ScriptedRun};
use factory_board_engine::{Command, Engine, Event, Mover, Phase, ResultStatus, Status, TimelineKind};

const REPO: &str = "/repo";
const FACTORY_TOML: &str = "[repo]\nbase_branch = \"main\"\n";

const BLUEPRINT: &str = r#"
version = 1
default = "writing"

[blueprints.writing]

[[blueprints.writing.phases]]
name = "Draft"
step = "agent"

[[blueprints.writing.phases]]
name = "Check"
step = "checks"
commands = ["wc -w draft.md", "./lint.sh draft.md"]
on_fail = { back_to = "Draft", retries = 1 }

[[blueprints.writing.phases]]
name = "Sign off"
step = "approval"

[[blueprints.writing.phases]]
name = "Publish"
step = "deliver"
commands = ["./publish.sh draft.md"]
"#;

fn card_in_check(blueprint: &str) -> (Fakes, Engine) {
    card_in_check_with(Fakes::new(), blueprint)
}

fn card_in_check_with(fakes: Fakes, blueprint: &str) -> (Fakes, Engine) {
    fakes.repo.put("factory.toml", FACTORY_TOML);
    fakes.repo.put("blueprint.toml", blueprint);
    let mut engine = Engine::new(fakes.ports(100)).unwrap();
    engine.dispatch(Command::ConnectRepo { repo: "me/app".into() }).unwrap();
    fakes.github.file_issue("Essay", "Write it.\n\n## Acceptance criteria\n\n1. Reads well\n", &["inbox"]);
    engine.dispatch(Command::Sync).unwrap();
    engine.dispatch(Command::ApproveAsWritten { card: 1, proof_kinds: vec![] }).unwrap();
    fakes.agent.scripted.lock().unwrap().push(ScriptedRun::clean("build", &["Drafted"], 0.1, 3));
    engine.dispatch(Command::StartRun { card: 1, repo: REPO.into(), prompt: None }).unwrap();
    engine.dispatch(Command::MoveCard { card: 1, to: Phase::new("Check"), by: Mover::Agent }).unwrap();
    (fakes, engine)
}

fn approve_checks(engine: &mut Engine) {
    engine
        .dispatch(Command::ApproveCommands {
            repo: REPO.into(),
            blueprint: "writing".into(),
            phase: "Check".into(),
            commands: vec!["wc -w draft.md".into(), "./lint.sh draft.md".into()],
        })
        .unwrap();
}

fn prove(engine: &mut Engine) -> Result<Vec<Event>, factory_board_engine::EngineError> {
    engine.dispatch(Command::RunProving { card: 1, repo: REPO.into() })
}

#[test]
fn an_unapproved_command_does_not_run_and_the_app_can_show_its_exact_text() {
    let (fakes, mut engine) = card_in_check(BLUEPRINT);
    let err = prove(&mut engine).unwrap_err().to_string();
    assert!(err.contains("./lint.sh draft.md") && err.contains("approve"), "{err}");
    assert!(!fakes.worktrees.commands().iter().any(|c| c.contains("lint.sh")));

    let shown = engine.command_approvals(REPO);
    let check = shown.iter().find(|p| p.phase == "Check").unwrap();
    let seen: Vec<_> = check.commands.iter().map(|c| (c.command.as_str(), c.approved)).collect();
    assert_eq!(seen, [("wc -w draft.md", false), ("./lint.sh draft.md", false)]);
}

#[test]
fn approved_commands_run_in_order_in_the_worktree_and_a_failure_stops_the_card() {
    let (fakes, mut engine) = card_in_check(BLUEPRINT);
    approve_checks(&mut engine);
    fakes.worktrees.script_check("lint.sh", false, "draft.md:3 jargon");
    prove(&mut engine).unwrap();

    let ran: Vec<_> = fakes.worktrees.commands().into_iter().filter(|c| c.starts_with("/fake/worktrees/card-1:") && c.contains("draft.md")).collect();
    assert_eq!(ran, ["/fake/worktrees/card-1: wc -w draft.md", "/fake/worktrees/card-1: ./lint.sh draft.md"]);
    let run = &engine.card_page(1).unwrap().proving.unwrap().runs[0];
    assert!(!run.passed);
    assert_eq!(run.checks[1].status, ResultStatus::Failed);
    let why = run.explanation.as_deref().unwrap();
    assert!(why.contains("./lint.sh draft.md") && why.contains("jargon"), "{why}");
    assert_eq!(engine.state().cards[0].phase, Phase::new("Draft"), "sent back by on_fail");
    let page = engine.card_page(1).unwrap();
    assert!(page.timeline.iter().any(|e| e.kind == TimelineKind::CheckFinished && e.text.contains("lint.sh")));
}

#[test]
fn passing_commands_pass_the_phase() {
    let (_fakes, mut engine) = card_in_check(BLUEPRINT);
    approve_checks(&mut engine);
    prove(&mut engine).unwrap();
    let run = &engine.card_page(1).unwrap().proving.unwrap().runs[0];
    assert!(run.passed);
    assert_eq!(run.checks.len(), 2);
}

#[test]
fn a_changed_command_asks_again() {
    let (fakes, mut engine) = card_in_check(BLUEPRINT);
    approve_checks(&mut engine);
    fakes.repo.put("blueprint.toml", &BLUEPRINT.replace("./lint.sh draft.md", "./lint.sh --fix draft.md"));
    let err = prove(&mut engine).unwrap_err().to_string();
    assert!(err.contains("./lint.sh --fix draft.md"), "{err}");
    assert!(!err.contains("wc -w"), "the unchanged command is still approved: {err}");
    // Approving a list the person did not see (the file changed under them) is refused.
    let stale = engine.dispatch(Command::ApproveCommands {
        repo: REPO.into(),
        blueprint: "writing".into(),
        phase: "Check".into(),
        commands: vec!["wc -w draft.md".into(), "./lint.sh draft.md".into()],
    });
    assert!(stale.unwrap_err().to_string().contains("changed"));
}

#[test]
fn delivery_commands_run_only_after_approval_when_the_person_delivers() {
    let (fakes, mut engine) = card_in_check(BLUEPRINT);
    approve_checks(&mut engine);
    prove(&mut engine).unwrap();
    engine.dispatch(Command::SetCriterion { card: 1, number: 1, state: factory_board_engine::CriterionState::NotApplicable, evidence: None }).unwrap();
    engine.dispatch(Command::MoveCard { card: 1, to: Phase::new("Sign off"), by: Mover::Founder }).unwrap();

    // Not approved: the move is refused, nothing runs, and the card says why.
    let events = engine.dispatch(Command::MoveCard { card: 1, to: Phase::done(), by: Mover::Founder }).unwrap();
    assert!(matches!(&events[0], Event::MoveRefused { reason, .. } if reason.contains("./publish.sh draft.md")), "{events:?}");
    assert!(!fakes.worktrees.commands().iter().any(|c| c.contains("publish.sh")));

    // An agent never delivers, approved or not.
    engine
        .dispatch(Command::ApproveCommands { repo: REPO.into(), blueprint: "writing".into(), phase: "Publish".into(), commands: vec!["./publish.sh draft.md".into()] })
        .unwrap();
    let events = engine.dispatch(Command::MoveCard { card: 1, to: Phase::done(), by: Mover::Agent }).unwrap();
    assert!(matches!(events[0], Event::MoveRefused { .. }));
    assert!(!fakes.worktrees.commands().iter().any(|c| c.contains("publish.sh")));

    engine.dispatch(Command::MoveCard { card: 1, to: Phase::done(), by: Mover::Founder }).unwrap();
    assert!(fakes.worktrees.commands().contains(&"/fake/worktrees/card-1: ./publish.sh draft.md".to_string()));
    assert!(engine.state().cards[0].phase.is_done());
}

#[test]
fn a_failed_delivery_command_keeps_the_card_in_review_and_records_why() {
    let (fakes, mut engine) = card_in_check(BLUEPRINT);
    approve_checks(&mut engine);
    prove(&mut engine).unwrap();
    engine.dispatch(Command::SetCriterion { card: 1, number: 1, state: factory_board_engine::CriterionState::NotApplicable, evidence: None }).unwrap();
    engine.dispatch(Command::MoveCard { card: 1, to: Phase::new("Sign off"), by: Mover::Founder }).unwrap();
    engine
        .dispatch(Command::ApproveCommands { repo: REPO.into(), blueprint: "writing".into(), phase: "Publish".into(), commands: vec!["./publish.sh draft.md".into()] })
        .unwrap();
    fakes.worktrees.script_check("publish.sh", false, "403 forbidden");

    let events = engine.dispatch(Command::MoveCard { card: 1, to: Phase::done(), by: Mover::Founder }).unwrap();
    assert!(matches!(&events[0], Event::MoveRefused { reason, .. } if reason.contains("publish.sh") && reason.contains("403")), "{events:?}");
    assert_eq!(engine.state().cards[0].phase, Phase::new("Sign off"));
    assert_ne!(engine.state().cards[0].status, Status::Running);
    assert!(engine.card_page(1).unwrap().timeline.iter().any(|e| e.text.contains("403 forbidden")));
}

#[test]
fn delivery_commands_wait_for_the_founders_approval_of_gated_paths() {
    let fakes = Fakes::new();
    fakes.worktrees.set_changed_files(&["blueprint.toml"]);
    let (fakes, mut engine) = card_in_check_with(fakes, BLUEPRINT);
    approve_checks(&mut engine);
    prove(&mut engine).unwrap();
    engine.dispatch(Command::SetCriterion { card: 1, number: 1, state: factory_board_engine::CriterionState::NotApplicable, evidence: None }).unwrap();
    engine.dispatch(Command::MoveCard { card: 1, to: Phase::new("Sign off"), by: Mover::Founder }).unwrap();
    engine
        .dispatch(Command::ApproveCommands { repo: REPO.into(), blueprint: "writing".into(), phase: "Publish".into(), commands: vec!["./publish.sh draft.md".into()] })
        .unwrap();

    let events = engine.dispatch(Command::MoveCard { card: 1, to: Phase::done(), by: Mover::Founder }).unwrap();
    assert!(matches!(&events[0], Event::MoveRefused { reason, .. } if reason.contains("gated paths") && reason.contains("blueprint.toml")), "{events:?}");
    assert!(!fakes.worktrees.commands().iter().any(|c| c.contains("publish.sh")), "nothing ran");

    engine.dispatch(Command::ApproveMergeGate { card: 1 }).unwrap();
    engine.dispatch(Command::MoveCard { card: 1, to: Phase::done(), by: Mover::Founder }).unwrap();
    assert!(fakes.worktrees.commands().iter().any(|c| c.contains("publish.sh")));
    assert!(engine.state().cards[0].phase.is_done());
}

#[test]
fn delivery_commands_wait_for_the_founders_approval_of_a_changed_skill_or_orchestrator_instruction_file() {
    for path in [".claude/skills/write/SKILL.md", ".claude/orchestrator/writing.md"] {
        let fakes = Fakes::new();
        fakes.worktrees.set_changed_files(&[path]);
        let (fakes, mut engine) = card_in_check_with(fakes, BLUEPRINT);
        approve_checks(&mut engine);
        prove(&mut engine).unwrap();
        engine.dispatch(Command::SetCriterion { card: 1, number: 1, state: factory_board_engine::CriterionState::NotApplicable, evidence: None }).unwrap();
        engine.dispatch(Command::MoveCard { card: 1, to: Phase::new("Sign off"), by: Mover::Founder }).unwrap();
        engine
            .dispatch(Command::ApproveCommands { repo: REPO.into(), blueprint: "writing".into(), phase: "Publish".into(), commands: vec!["./publish.sh draft.md".into()] })
            .unwrap();

        let events = engine.dispatch(Command::MoveCard { card: 1, to: Phase::done(), by: Mover::Founder }).unwrap();
        assert!(matches!(&events[0], Event::MoveRefused { reason, .. } if reason.contains("gated paths") && reason.contains(path)), "{events:?}");
        assert!(!fakes.worktrees.commands().iter().any(|c| c.contains("publish.sh")), "nothing ran");

        engine.dispatch(Command::ApproveMergeGate { card: 1 }).unwrap();
        engine.dispatch(Command::MoveCard { card: 1, to: Phase::done(), by: Mover::Founder }).unwrap();
        assert!(fakes.worktrees.commands().iter().any(|c| c.contains("publish.sh")));
        assert!(engine.state().cards[0].phase.is_done());
    }
}

#[test]
fn an_approval_belongs_to_its_blueprint() {
    let two = format!(
        "{BLUEPRINT}\n[blueprints.other]\nlabels = [\"other\"]\n\n[[blueprints.other.phases]]\nname = \"Draft\"\nstep = \"agent\"\n\n[[blueprints.other.phases]]\nname = \"Check\"\nstep = \"checks\"\ncommands = [\"wc -w draft.md\", \"./lint.sh draft.md\"]\non_fail = {{ back_to = \"Draft\", retries = 1 }}\n\n[[blueprints.other.phases]]\nname = \"Sign off\"\nstep = \"approval\"\n\n[[blueprints.other.phases]]\nname = \"Publish\"\nstep = \"deliver\"\ncommands = [\"./publish.sh draft.md\"]\n"
    );
    let (_fakes, mut engine) = card_in_check(&two);
    approve_checks(&mut engine);
    let approved = |w: &str| shown_of(&engine, w);
    assert!(approved("writing").iter().all(|a| *a));
    assert!(approved("other").iter().all(|a| !*a), "same phase name and text, other Blueprint: not approved");
    // Approving the other Blueprint's commands needs naming it.
    let err = engine
        .dispatch(Command::ApproveCommands { repo: REPO.into(), blueprint: "nope".into(), phase: "Check".into(), commands: vec!["wc -w draft.md".into(), "./lint.sh draft.md".into()] })
        .unwrap_err()
        .to_string();
    assert!(err.contains("nope"), "{err}");
}

fn shown_of(engine: &Engine, blueprint: &str) -> Vec<bool> {
    engine
        .command_approvals(REPO)
        .iter()
        .filter(|p| p.blueprint == blueprint && p.phase == "Check")
        .flat_map(|p| p.commands.iter().map(|c| c.approved))
        .collect()
}

#[test]
fn an_approval_saved_before_blueprints_were_named_applies_to_none() {
    let fakes = Fakes::new();
    fakes.repo.put("factory.toml", FACTORY_TOML);
    fakes.repo.put("blueprint.toml", BLUEPRINT);
    let saved = r#"{"phase":"Check","command":"wc -w draft.md","at":5}"#;
    let old: factory_board_engine::CommandApproval = serde_json::from_str(saved).unwrap();
    fakes.store.saved.lock().unwrap().command_approvals.push(old);
    let engine = Engine::new(fakes.ports(100)).unwrap();
    assert!(shown_of(&engine, "writing").iter().all(|a| !*a));
}
