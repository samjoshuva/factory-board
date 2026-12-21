//! A Blueprint's delivery commands: they run only once a person has approved the exact text, and a
//! changed command asks again. They run when the person delivers, by the board and never by an agent.

use factory_board_engine::fakes::{Fakes, ScriptedRun};
use factory_board_engine::{Command, Engine, Event, Mover, Phase, Status};

const REPO: &str = "/repo";
const FACTORY_TOML: &str = "[repo]\nbase_branch = \"main\"\n";

const BLUEPRINT: &str = r#"
version = 2

[blueprints.writing]
deliver = { commands = ["./publish.sh draft.md"] }

[[blueprints.writing.steps]]
name = "Draft"
"#;

fn card_in_review(blueprint: &str) -> (Fakes, Engine) {
    card_in_review_with(Fakes::new(), blueprint)
}

fn card_in_review_with(fakes: Fakes, blueprint: &str) -> (Fakes, Engine) {
    fakes.repo.put("factory.toml", FACTORY_TOML);
    fakes.repo.put("blueprint.toml", blueprint);
    let mut engine = Engine::new(fakes.ports(100)).unwrap();
    engine.dispatch(Command::ConnectRepo { repo: "me/app".into() }).unwrap();
    fakes.github.file_issue("Essay", "Write it.\n\n## Acceptance criteria\n\n1. Reads well\n", &["inbox"]);
    engine.dispatch(Command::Sync).unwrap();
    engine.dispatch(Command::ApproveAsWritten { card: 1, proof_kinds: vec![] }).unwrap();
    fakes.agent.scripted.lock().unwrap().push(ScriptedRun::clean("build", &["Drafted"], 0.1, 3));
    engine.dispatch(Command::StartRun { card: 1, repo: REPO.into(), prompt: None }).unwrap();
    (fakes, engine)
}

#[test]
fn an_unapproved_command_does_not_run_and_the_app_can_show_its_exact_text() {
    let (fakes, mut engine) = card_in_review(BLUEPRINT);
    engine.dispatch(Command::SetCriterion { card: 1, number: 1, state: factory_board_engine::CriterionState::NotApplicable, evidence: None }).unwrap();
    let events = engine.dispatch(Command::MoveCard { card: 1, to: Phase::done(), by: Mover::Founder }).unwrap();
    assert!(matches!(&events[0], Event::MoveRefused { reason, .. } if reason.contains("./publish.sh draft.md") && reason.contains("approve")), "{events:?}");
    assert!(!fakes.worktrees.commands().iter().any(|c| c.contains("publish.sh")));

    let shown = engine.command_approvals(REPO);
    let seen: Vec<_> = shown.iter().flat_map(|p| p.commands.iter().map(|c| (p.phase.as_str(), c.command.as_str(), c.approved))).collect();
    assert_eq!(seen, [("Delivery", "./publish.sh draft.md", false)]);
}

#[test]
fn a_changed_command_asks_again() {
    let (fakes, mut engine) = card_in_review(BLUEPRINT);
    let approve = |engine: &mut Engine| {
        engine.dispatch(Command::ApproveCommands { repo: REPO.into(), blueprint: "writing".into(), phase: "Delivery".into(), commands: vec!["./publish.sh draft.md".into()] })
    };
    approve(&mut engine).unwrap();
    assert_eq!(shown_of(&engine, "writing"), [true]);
    fakes.repo.put("blueprint.toml", &BLUEPRINT.replace("./publish.sh draft.md", "./publish.sh --now draft.md"));
    assert_eq!(shown_of(&engine, "writing"), [false]);
    // Approving a list the person did not see (the file changed under them) is refused.
    assert!(approve(&mut engine).unwrap_err().to_string().contains("changed"));
}

#[test]
fn delivery_commands_run_only_after_approval_when_the_person_delivers() {
    let (fakes, mut engine) = card_in_review(BLUEPRINT);
    engine.dispatch(Command::SetCriterion { card: 1, number: 1, state: factory_board_engine::CriterionState::NotApplicable, evidence: None }).unwrap();

    // Not approved: the move is refused, nothing runs, and the card says why.
    let events = engine.dispatch(Command::MoveCard { card: 1, to: Phase::done(), by: Mover::Founder }).unwrap();
    assert!(matches!(&events[0], Event::MoveRefused { reason, .. } if reason.contains("./publish.sh draft.md")), "{events:?}");
    assert!(!fakes.worktrees.commands().iter().any(|c| c.contains("publish.sh")));

    // An agent never delivers, approved or not.
    engine
        .dispatch(Command::ApproveCommands { repo: REPO.into(), blueprint: "writing".into(), phase: "Delivery".into(), commands: vec!["./publish.sh draft.md".into()] })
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
    let (fakes, mut engine) = card_in_review(BLUEPRINT);
    engine.dispatch(Command::SetCriterion { card: 1, number: 1, state: factory_board_engine::CriterionState::NotApplicable, evidence: None }).unwrap();
    engine
        .dispatch(Command::ApproveCommands { repo: REPO.into(), blueprint: "writing".into(), phase: "Delivery".into(), commands: vec!["./publish.sh draft.md".into()] })
        .unwrap();
    fakes.worktrees.script_check("publish.sh", false, "403 forbidden");

    let events = engine.dispatch(Command::MoveCard { card: 1, to: Phase::done(), by: Mover::Founder }).unwrap();
    assert!(matches!(&events[0], Event::MoveRefused { reason, .. } if reason.contains("publish.sh") && reason.contains("403")), "{events:?}");
    assert_eq!(engine.state().cards[0].phase, Phase::new("Review"));
    assert_ne!(engine.state().cards[0].status, Status::Running);
    assert!(engine.card_page(1).unwrap().timeline.iter().any(|e| e.text.contains("403 forbidden")));
}

#[test]
fn delivery_commands_wait_for_the_founders_approval_of_gated_paths() {
    let fakes = Fakes::new();
    fakes.worktrees.set_changed_files(&["blueprint.toml"]);
    let (fakes, mut engine) = card_in_review_with(fakes, BLUEPRINT);
    engine.dispatch(Command::SetCriterion { card: 1, number: 1, state: factory_board_engine::CriterionState::NotApplicable, evidence: None }).unwrap();
    engine
        .dispatch(Command::ApproveCommands { repo: REPO.into(), blueprint: "writing".into(), phase: "Delivery".into(), commands: vec!["./publish.sh draft.md".into()] })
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
        let (fakes, mut engine) = card_in_review_with(fakes, BLUEPRINT);
        engine.dispatch(Command::SetCriterion { card: 1, number: 1, state: factory_board_engine::CriterionState::NotApplicable, evidence: None }).unwrap();
        engine
            .dispatch(Command::ApproveCommands { repo: REPO.into(), blueprint: "writing".into(), phase: "Delivery".into(), commands: vec!["./publish.sh draft.md".into()] })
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
    let other = BLUEPRINT.replace("version = 2\n", "").replace("[blueprints.writing]", "[blueprints.other]\nlabels = [\"other\"]").replace("blueprints.writing.", "blueprints.other.");
    let two = format!("{}\n{other}", BLUEPRINT.replace("version = 2\n", "version = 2\ndefault = \"writing\"\n"));
    let (_fakes, mut engine) = card_in_review(&two);
    let approve = |blueprint: &str| Command::ApproveCommands { repo: REPO.into(), blueprint: blueprint.into(), phase: "Delivery".into(), commands: vec!["./publish.sh draft.md".into()] };
    engine.dispatch(approve("writing")).unwrap();
    assert_eq!(shown_of(&engine, "writing"), [true]);
    assert_eq!(shown_of(&engine, "other"), [false], "same text, other Blueprint: not approved");
    // Approving the other Blueprint's commands needs naming it.
    let err = engine.dispatch(approve("nope")).unwrap_err().to_string();
    assert!(err.contains("nope"), "{err}");
}

fn shown_of(engine: &Engine, blueprint: &str) -> Vec<bool> {
    engine
        .command_approvals(REPO)
        .iter()
        .filter(|p| p.blueprint == blueprint && p.phase == "Delivery")
        .flat_map(|p| p.commands.iter().map(|c| c.approved))
        .collect()
}

#[test]
fn an_approval_saved_before_blueprints_were_named_applies_to_none() {
    let fakes = Fakes::new();
    fakes.repo.put("factory.toml", FACTORY_TOML);
    fakes.repo.put("blueprint.toml", BLUEPRINT);
    let saved = r#"{"phase":"Delivery","command":"./publish.sh draft.md","at":5}"#;
    let old: factory_board_engine::CommandApproval = serde_json::from_str(saved).unwrap();
    fakes.store.saved.lock().unwrap().command_approvals.push(old);
    let engine = Engine::new(fakes.ports(100)).unwrap();
    assert_eq!(shown_of(&engine, "writing"), [false]);
}
