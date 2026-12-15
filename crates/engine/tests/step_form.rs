//! A step added or changed by form: only that step's settings are rewritten.

use factory_board_engine::fakes::Fakes;
use factory_board_engine::workflow::{self, StepType};
use factory_board_engine::{Command, Engine, StepEdit, StepMove};

const REPO: &str = "/repo";
const FILE: &str = r#"# How this team works
version = 1
default = "software"

[workflows.software]

# The plan comes first
[[workflows.software.phases]]
name = "Planning"
step = "agent"
prompt = "Plan it" # short
wait = true

[[workflows.software.phases]]
name = "Building"
step = "agent"

[[workflows.software.phases]]
name = "Proving"
step = "checks"
project_checks = true
on_fail = { back_to = "Building" }

[workflows.quick]
base = "software"
"#;

fn board() -> (Fakes, Engine) {
    let fakes = Fakes::new();
    fakes.repo.put("workflow.toml", FILE);
    let engine = Engine::new(fakes.ports(100)).unwrap();
    (fakes, engine)
}

fn agent(name: &str) -> StepEdit {
    serde_json::from_value(serde_json::json!({ "workflow": "software", "name": name, "step": "agent" })).unwrap()
}

#[test]
fn a_new_step_goes_where_asked_with_its_skills_and_the_rest_stays() {
    let (_, engine) = board();
    let edit = StepEdit { after: Some("Planning".into()), skills: vec!["build-ticket".into()], goal: "Build it".into(), ..agent("Tidying") };
    let out = engine.step_change(REPO, &edit).unwrap();
    assert_eq!(out.before.as_deref(), Some(FILE));
    assert!(out.after.contains("# How this team works") && out.after.contains("# The plan comes first") && out.after.contains("# short"), "{}", out.after);
    let file = workflow::parse(&out.after).unwrap();
    let phases = &file.workflows["software"].phases;
    assert_eq!(phases.iter().map(|p| p.name.as_str()).collect::<Vec<_>>(), ["Planning", "Tidying", "Building", "Proving"]);
    assert_eq!(phases[1].skills, ["build-ticket"]);
    assert_eq!(phases[1].step, StepType::Agent);
}

#[test]
fn saving_the_change_writes_the_file() {
    let (fakes, mut engine) = board();
    let edit = StepEdit { original: Some("Planning".into()), goal: "Plan it".into(), wait: true, skills: vec!["plan-ticket".into()], ..agent("Planning") };
    let out = engine.step_change(REPO, &edit).unwrap();
    engine.dispatch(Command::SaveWorkflow { repo: REPO.into(), text: out.after.clone(), previous: out.before }).unwrap();
    assert_eq!(fakes.repo.get("workflow.toml").unwrap(), out.after);
    // The goal did not change, so the older `prompt` line is left as written.
    assert!(out.after.contains("prompt = \"Plan it\" # short"), "{}", out.after);
    assert!(out.after.contains("skills = [\"plan-ticket\"]"), "{}", out.after);
}

#[test]
fn renaming_a_step_carries_what_points_at_it() {
    let (_, engine) = board();
    let edit = StepEdit { original: Some("Building".into()), ..agent("Make") };
    let after = engine.step_change(REPO, &edit).unwrap().after;
    assert!(after.contains("back_to = \"Make\""), "{after}");
}

#[test]
fn a_step_of_a_workflow_with_a_base_is_changed_in_that_workflow_only() {
    let (_, engine) = board();
    let edit = StepEdit { workflow: "quick".into(), original: Some("Planning".into()), goal: "Plan it".into(), ..agent("Planning") };
    let after = engine.step_change(REPO, &edit).unwrap().after;
    let file = workflow::parse(&after).unwrap();
    assert_eq!(file.workflows["quick"].phases[0].wait, Some(false), "{after}");
    assert_eq!(file.workflows["software"].phases[0].wait, Some(true));
    let add = StepEdit { workflow: "quick".into(), ..agent("Extra") };
    assert!(engine.step_change(REPO, &add).unwrap_err().to_string().contains("added there"));
}

#[test]
fn a_step_the_board_cannot_run_is_refused_in_words() {
    let (_, engine) = board();
    let taken = agent("Planning");
    assert!(engine.step_change(REPO, &taken).unwrap_err().to_string().contains("already a step"));
    let empty = StepEdit { step: StepType::Checks, ..agent("Nothing") };
    assert!(engine.step_change(REPO, &empty).is_err());
}

fn names(text: &str) -> Vec<String> {
    workflow::parse(text).unwrap().workflows["software"].phases.iter().map(|p| p.name.clone()).collect()
}

#[test]
fn a_step_moves_a_place_and_the_comments_travel_with_it() {
    let (_, engine) = board();
    let down = engine.step_reshape(REPO, "software", "Planning", StepMove::Down).unwrap().after;
    assert_eq!(names(&down), ["Building", "Planning", "Proving"]);
    assert!(down.contains("# The plan comes first") && down.contains("# short"), "{down}");
    let up = engine.step_reshape(REPO, "software", "Building", StepMove::Up).unwrap().after;
    assert_eq!(names(&up), ["Building", "Planning", "Proving"]);
    // A move the board could not run is refused: Proving goes back to Building, which must stay earlier.
    let err = engine.step_reshape(REPO, "software", "Proving", StepMove::Up).unwrap_err().to_string();
    assert!(err.contains("Proving goes back to Building"), "{err}");
    assert!(engine.step_reshape(REPO, "software", "Planning", StepMove::Up).unwrap_err().to_string().contains("already the first"));
    assert!(engine.step_reshape(REPO, "software", "Proving", StepMove::Down).unwrap_err().to_string().contains("already the last"));
}

#[test]
fn a_step_is_removed_only_when_nothing_sends_cards_to_it() {
    let (_, engine) = board();
    // `quick` takes its steps from `software`, so none can go while it exists.
    let err = engine.step_reshape(REPO, "software", "Planning", StepMove::Remove).unwrap_err().to_string();
    assert!(err.contains("another Workflow takes its steps"), "{err}");
    let alone = FILE.replace("[workflows.quick]\nbase = \"software\"\n", "");
    let fakes = Fakes::new();
    fakes.repo.put("workflow.toml", &alone);
    let engine = Engine::new(fakes.ports(100)).unwrap();
    let err = engine.step_reshape(REPO, "software", "Building", StepMove::Remove).unwrap_err().to_string();
    assert!(err.contains("Proving sends cards to \"Building\""), "{err}");
    let after = engine.step_reshape(REPO, "software", "Proving", StepMove::Remove).unwrap().after;
    assert_eq!(names(&after), ["Planning", "Building"]);
    assert!(workflow::parse(&after).is_ok());
}

#[test]
fn a_workflow_with_a_base_cannot_be_reshaped_here() {
    let (_, engine) = board();
    let err = engine.step_reshape(REPO, "quick", "Planning", StepMove::Down).unwrap_err().to_string();
    assert!(err.contains("takes its steps from another"), "{err}");
}
