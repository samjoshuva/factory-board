//! Changing a phase's settings with fields, then saving the same workflow.toml.

use factory_board_engine::fakes::Fakes;
use factory_board_engine::workflow::StepType;
use factory_board_engine::{Command, Engine, PhaseChange, PhaseEdit, PhaseField};

const FILE: &str = r#"# Our workflow
version = 1
default = "software"

[workflows.software]

[[workflows.software.phases]]
name = "Planning"
step = "agent"
wait = true
prompt = """
Plan it.
[not a header]
"""

[[workflows.software.phases]]
name = "Building"
step = "agent"
skill = "build"

[[workflows.software.phases]]
name = "Proving"  # the checks
step = "checks"
project_checks = true
on_fail = { back_to = "Building", retries = 2 }

[[workflows.software.phases]]
name = "Review"
step = "approval"

[[workflows.software.phases]]
name = "Merge"
step = "deliver"
pull_request = true
"#;

fn engine(fakes: &Fakes) -> Engine {
    Engine::new(fakes.ports(100)).unwrap()
}

fn edit(e: &Engine, text: &str, phase: usize, change: PhaseChange) -> Result<String, String> {
    e.edit_workflow_text(text, &PhaseEdit { workflow: "software".into(), phase, change })
}

fn phase_of(e: &Engine, text: &str, i: usize) -> factory_board_engine::PhaseSummary {
    e.workflow_outline_of(text).workflows[0].phases[i].clone()
}

#[test]
fn each_phase_offers_only_the_fields_its_step_type_uses() {
    let e = engine(&Fakes::new());
    let out = e.workflow_outline_of(FILE);
    let fields: Vec<_> = out.workflows[0].phases.iter().map(|p| (p.step, p.editable.clone())).collect();
    use PhaseField::*;
    assert_eq!(
        fields,
        vec![
            (StepType::Agent, vec![Name, Skill, Prompt, Wait]),
            (StepType::Agent, vec![Name, Skill, Prompt, Wait]),
            (StepType::Checks, vec![Name, ReturnTo, Retries]),
            (StepType::Approval, vec![Name]),
            (StepType::Deliver, vec![Name]),
        ]
    );
}

#[test]
fn a_field_the_step_type_does_not_use_is_refused() {
    let e = engine(&Fakes::new());
    assert!(edit(&e, FILE, 2, PhaseChange::Skill(Some("x".into()))).is_err());
    assert!(edit(&e, FILE, 0, PhaseChange::Retries(Some(2))).is_err());
    assert!(edit(&e, FILE, 3, PhaseChange::Wait(true)).is_err());
}

#[test]
fn name_skill_prompt_and_wait_change_and_the_rest_of_the_file_is_kept() {
    let e = engine(&Fakes::new());
    let t = edit(&e, FILE, 1, PhaseChange::Skill(Some("ship-it".into()))).unwrap();
    let t = edit(&e, &t, 1, PhaseChange::Prompt(Some("Be careful.".into()))).unwrap();
    let t = edit(&e, &t, 1, PhaseChange::Wait(true)).unwrap();
    let p = phase_of(&e, &t, 1);
    assert_eq!((p.skill.as_deref(), p.prompt.as_deref(), p.waits), (Some("ship-it"), Some("Be careful."), true));
    assert!(t.starts_with("# Our workflow\n"));
    assert!(t.contains("name = \"Proving\"  # the checks"));
    // A multi-line prompt on another phase is untouched.
    assert_eq!(phase_of(&e, &t, 0).prompt.as_deref(), Some("Plan it.\n[not a header]\n"));
    // Clearing a field removes it.
    let t = edit(&e, &t, 1, PhaseChange::Skill(None)).unwrap();
    assert_eq!(phase_of(&e, &t, 1).skill, None);
    assert!(!t.contains("ship-it"));
}

#[test]
fn replacing_a_multi_line_prompt_leaves_no_stray_lines() {
    let e = engine(&Fakes::new());
    let t = edit(&e, FILE, 0, PhaseChange::Prompt(Some("Short.".into()))).unwrap();
    assert_eq!(phase_of(&e, &t, 0).prompt.as_deref(), Some("Short."));
    assert!(!t.contains("not a header"));
    assert!(e.workflow_outline_of(&t).problems.is_empty());
}

#[test]
fn renaming_a_phase_keeps_the_phases_that_go_back_to_it_pointing_at_it() {
    let e = engine(&Fakes::new());
    let t = edit(&e, FILE, 1, PhaseChange::Name("Coding".into())).unwrap();
    let p = phase_of(&e, &t, 2);
    assert_eq!(p.on_fail.as_ref().map(|f| (f.back_to.as_str(), f.retries)), Some(("Coding", Some(2))));
    assert!(e.workflow_outline_of(&t).problems.is_empty());
}

#[test]
fn return_phase_and_retry_limit_change_and_can_be_cleared() {
    let e = engine(&Fakes::new());
    let t = edit(&e, FILE, 2, PhaseChange::Retries(Some(5))).unwrap();
    assert_eq!(phase_of(&e, &t, 2).on_fail.unwrap().retries, Some(5));
    let t = edit(&e, &t, 2, PhaseChange::Retries(None)).unwrap();
    assert_eq!(phase_of(&e, &t, 2).on_fail.unwrap().retries, None);
    let t = edit(&e, &t, 2, PhaseChange::ReturnTo(Some("Planning".into()))).unwrap();
    assert_eq!(phase_of(&e, &t, 2).on_fail.unwrap().back_to, "Planning");
    let t = edit(&e, &t, 2, PhaseChange::ReturnTo(None)).unwrap();
    assert!(phase_of(&e, &t, 2).on_fail.is_none());
    // A retry limit needs somewhere to go back to.
    assert!(edit(&e, &t, 2, PhaseChange::Retries(Some(3))).is_err());
}

#[test]
fn a_problem_is_listed_beside_the_phase_it_is_about() {
    let e = engine(&Fakes::new());
    let t = edit(&e, FILE, 2, PhaseChange::Retries(Some(99))).unwrap();
    let out = e.workflow_outline_of(&t);
    assert_eq!(out.workflows[0].phases[2].problems.len(), 1);
    assert!(out.workflows[0].phases[2].problems[0].contains("between 1 and 10"));
    assert!(out.workflows[0].phases[1].problems.is_empty());
    assert!(out.file_problems.is_empty());
    assert!(!out.problems.is_empty());
    let t = edit(&e, FILE, 0, PhaseChange::Name("Done".into())).unwrap();
    assert!(!e.workflow_outline_of(&t).workflows[0].phases[0].problems.is_empty());
}

#[test]
fn a_workflow_with_problems_cannot_be_saved_and_a_good_one_is_written_to_the_same_file() {
    let fakes = Fakes::new();
    fakes.repo.put("workflow.toml", FILE);
    let mut e = engine(&fakes);
    let bad = edit(&e, FILE, 2, PhaseChange::Retries(Some(99))).unwrap();
    let refused = e.dispatch(Command::SaveWorkflow { repo: "/repo".into(), text: bad, previous: Some(FILE.into()) });
    assert!(refused.is_err());
    assert_eq!(fakes.repo.get("workflow.toml").as_deref(), Some(FILE));
    let good = edit(&e, FILE, 1, PhaseChange::Name("Coding".into())).unwrap();
    e.dispatch(Command::SaveWorkflow { repo: "/repo".into(), text: good.clone(), previous: Some(FILE.into()) }).unwrap();
    assert_eq!(fakes.repo.get("workflow.toml").as_deref(), Some(good.as_str()));
}

#[test]
fn a_file_changed_on_disk_since_it_was_opened_is_not_overwritten() {
    let fakes = Fakes::new();
    fakes.repo.put("workflow.toml", FILE);
    let mut e = engine(&fakes);
    let mine = edit(&e, FILE, 1, PhaseChange::Name("Coding".into())).unwrap();
    let theirs = format!("{FILE}\n# someone else\n");
    fakes.repo.put("workflow.toml", &theirs);
    let r = e.dispatch(Command::SaveWorkflow { repo: "/repo".into(), text: mine, previous: Some(FILE.into()) });
    assert!(r.is_err());
    assert_eq!(fakes.repo.get("workflow.toml").as_deref(), Some(theirs.as_str()));
}

#[test]
fn text_that_is_not_toml_cannot_be_edited_by_field() {
    let e = engine(&Fakes::new());
    assert!(edit(&e, "version = [", 0, PhaseChange::Name("x".into())).is_err());
    assert!(e.edit_workflow_text(FILE, &PhaseEdit { workflow: "nope".into(), phase: 0, change: PhaseChange::Name("x".into()) }).is_err());
}
