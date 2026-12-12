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
            (StepType::Agent, vec![Name, Skill, Skills, Goal, DoneWhen, Wait]),
            (StepType::Agent, vec![Name, Skill, Skills, Goal, DoneWhen, Wait]),
            (StepType::Checks, vec![Name, ReturnTo, Retries]),
            (StepType::Approval, vec![Name, Prompt]),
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
    let t = edit(&e, &t, 1, PhaseChange::Goal(Some("Be careful.".into()))).unwrap();
    let t = edit(&e, &t, 1, PhaseChange::Wait(true)).unwrap();
    let p = phase_of(&e, &t, 1);
    assert_eq!((p.skill.as_deref(), p.goal.as_deref(), p.waits), (Some("ship-it"), Some("Be careful."), true));
    assert!(t.starts_with("# Our workflow\n"));
    assert!(t.contains("name = \"Proving\"  # the checks"));
    // A multi-line prompt on another phase is untouched.
    assert_eq!(phase_of(&e, &t, 0).goal.as_deref(), Some("Plan it.\n[not a header]\n"));
    // Clearing a field removes it.
    let t = edit(&e, &t, 1, PhaseChange::Skill(None)).unwrap();
    assert_eq!(phase_of(&e, &t, 1).skill, None);
    assert!(!t.contains("ship-it"));
}

#[test]
fn replacing_a_multi_line_prompt_leaves_no_stray_lines() {
    let e = engine(&Fakes::new());
    let t = edit(&e, FILE, 0, PhaseChange::Goal(Some("Short.".into()))).unwrap();
    assert_eq!(phase_of(&e, &t, 0).goal.as_deref(), Some("Short."));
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
fn renaming_a_phase_keeps_the_paths_that_lead_to_it() {
    let e = engine(&Fakes::new());
    let text = FILE
        .replace("skill = \"build\"\n", "skill = \"build\"\npaths = [\n  { to = \"Proving\", when = \"there is code\" },\n  { to = \"Review\" },\n]\n")
        .replace("name = \"Review\"\nstep = \"approval\"\n", "name = \"Review\"\nstep = \"approval\"\nchanges = \"Building\"\n");
    let out = edit(&e, &text, 2, PhaseChange::Name("Testing".into())).unwrap();
    assert!(out.contains("{ to = \"Testing\", when = \"there is code\" }"), "{out}");
    let out = edit(&e, &out, 1, PhaseChange::Name("Making".into())).unwrap();
    assert!(out.contains("changes = \"Making\""), "{out}");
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
fn a_phase_is_added_by_choosing_its_step_type_and_starts_runnable() {
    use factory_board_engine::ShapeChange::Add;
    let e = engine(&Fakes::new());
    for step in [StepType::Agent, StepType::Checks, StepType::Approval] {
        let t = shape(&e, FILE, Add { step, at: Some(1) }).unwrap();
        let out = e.workflow_outline_of(&t);
        assert!(out.problems.is_empty(), "{step:?}: {:?}", out.problems);
        assert_eq!(out.workflows[0].phases[1].step, step);
        assert_eq!(out.workflows[0].phases.len(), 6);
    }
    // At the end it goes before the closing delivery.
    let t = shape(&e, FILE, Add { step: StepType::Agent, at: None }).unwrap();
    let phases = e.workflow_outline_of(&t).workflows[0].phases.clone();
    assert_eq!((phases[4].step, phases[5].step), (StepType::Agent, StepType::Deliver));
    // Two additions get two names.
    let t = shape(&e, &t, Add { step: StepType::Agent, at: None }).unwrap();
    let mut n = names_of(&e, &t);
    n.sort();
    n.dedup();
    assert_eq!(n.len(), 7);
    assert!(t.starts_with("# Our workflow\n"));
    assert!(t.contains("name = \"Proving\"  # the checks"));
}

#[test]
fn a_phase_is_removed_with_its_lines_and_a_dangling_return_shows_beside_the_phase() {
    use factory_board_engine::ShapeChange::Remove;
    let e = engine(&Fakes::new());
    let t = shape(&e, FILE, Remove { phase: 3 }).unwrap();
    assert_eq!(names_of(&e, &t), ["Planning", "Building", "Proving", "Merge"]);
    assert!(!t.contains("Review"));
    // Removing what Proving returns to leaves a problem on Proving, and saving is refused.
    let t = shape(&e, FILE, Remove { phase: 1 }).unwrap();
    let out = e.workflow_outline_of(&t);
    assert_eq!(out.workflows[0].phases[1].problems.len(), 1);
    assert!(out.workflows[0].phases[1].problems[0].contains("earlier phase"));
    assert!(!e.workflow_text_problems(&t).is_empty());
    assert!(shape(&e, FILE, Remove { phase: 9 }).is_err());
}

#[test]
fn phases_are_reordered_and_the_kanban_follows_the_saved_file() {
    use factory_board_engine::ShapeChange::Move;
    let fakes = Fakes::new();
    fakes.repo.put("workflow.toml", FILE);
    let mut e = engine(&fakes);
    // Planning and Building swap; the multi-line prompt travels with Planning.
    let t = shape(&e, FILE, Move { from: 0, to: 1 }).unwrap();
    assert_eq!(names_of(&e, &t), ["Building", "Planning", "Proving", "Review", "Merge"]);
    assert_eq!(phase_of(&e, &t, 1).prompt.as_deref(), Some("Plan it.\n[not a header]\n"));
    // Moving Proving before Building breaks its return: shown, not saved.
    let bad = shape(&e, FILE, Move { from: 2, to: 1 }).unwrap();
    assert!(!phase_of(&e, &bad, 1).problems.is_empty());
    assert!(e.dispatch(Command::SaveWorkflow { repo: "/repo".into(), text: bad, previous: Some(FILE.into()) }).is_err());
    // A good order saves, and the Kanban has the same columns in the same order.
    e.dispatch(Command::SaveWorkflow { repo: "/repo".into(), text: t.clone(), previous: Some(FILE.into()) }).unwrap();
    assert_eq!(fakes.repo.get("workflow.toml").as_deref(), Some(t.as_str()));
    let e = engine(&fakes);
    let cols: Vec<_> = e.kanban().columns.into_iter().map(|c| c.name).collect();
    assert_eq!(cols, ["Inbox", "Building", "Planning", "Proving", "Review", "Merge", "Done"]);
}

#[test]
fn a_workflow_that_takes_its_phases_from_another_cannot_be_reshaped_here() {
    use factory_board_engine::ShapeChange::Remove;
    let e = engine(&Fakes::new());
    let text = format!("{FILE}\n[workflows.fast]\nbase = \"software\"\n");
    let r = e.edit_workflow_shape(&text, &factory_board_engine::ShapeEdit { workflow: "fast".into(), change: Remove { phase: 0 } });
    assert!(r.unwrap_err().contains("software"));
}

fn shape(e: &Engine, text: &str, change: factory_board_engine::ShapeChange) -> Result<String, String> {
    e.edit_workflow_shape(text, &factory_board_engine::ShapeEdit { workflow: "software".into(), change })
}

fn names_of(e: &Engine, text: &str) -> Vec<String> {
    e.workflow_outline_of(text).workflows[0].phases.iter().map(|p| p.name.clone()).collect()
}

#[test]
fn text_that_is_not_toml_cannot_be_edited_by_field() {
    let e = engine(&Fakes::new());
    assert!(edit(&e, "version = [", 0, PhaseChange::Name("x".into())).is_err());
    assert!(e.edit_workflow_text(FILE, &PhaseEdit { workflow: "nope".into(), phase: 0, change: PhaseChange::Name("x".into()) }).is_err());
}
