//! A step added or changed by form: only that step's settings are rewritten.

use factory_board_engine::fakes::Fakes;
use factory_board_engine::{blueprint, Command, Engine, StepEdit, StepMove};
use serde_json::json;

const REPO: &str = "/repo";
const FILE: &str = r#"# How this team works
version = 2

[blueprints.software]
deliver = "pull request"

# The plan comes first
[[blueprints.software.steps]]
name = "Plan"
do = "Plan it" # short
approve = true

[[blueprints.software.steps]]
name = "Build"
"#;

fn board() -> (Fakes, Engine) {
    let fakes = Fakes::new();
    fakes.repo.put("blueprint.toml", FILE);
    let engine = Engine::new(fakes.ports(100)).unwrap();
    (fakes, engine)
}

fn agent(name: &str, more: serde_json::Value) -> StepEdit {
    let mut step = serde_json::json!({ "name": name });
    step.as_object_mut().unwrap().extend(more.as_object().unwrap().clone());
    serde_json::from_value(serde_json::json!({ "blueprint": "software", "step": step })).unwrap()
}

#[test]
fn a_new_step_goes_where_asked_with_its_settings_and_the_rest_stays() {
    let (_, engine) = board();
    let new = agent("Tidying", json!({ "skills": ["build-ticket"], "do": "Tidy it", "when": "it is untidy", "check": ["It is tidy"] }));
    let out = engine.step_change(REPO, &StepEdit { after: Some("Plan".into()), ..new }).unwrap();
    assert_eq!(out.before.as_deref(), Some(FILE));
    assert!(out.after.contains("# How this team works") && out.after.contains("# The plan comes first") && out.after.contains("# short"), "{}", out.after);
    assert_eq!(names(&out.after), ["Plan", "Tidying", "Build"]);
    let step = &blueprint::parse(&out.after).unwrap().blueprints["software"].steps[1];
    assert_eq!((step.skills.as_slice(), step.check.as_slice()), (["build-ticket".to_string()].as_slice(), ["It is tidy".to_string()].as_slice()));
    assert_eq!((step.work.as_str(), step.when.as_deref()), ("Tidy it", Some("it is untidy")));
}

#[test]
fn saving_the_change_writes_the_file() {
    let (fakes, mut engine) = board();
    let edit = StepEdit { original: Some("Plan".into()), ..agent("Plan", json!({ "do": "Plan it", "approve": true, "skills": ["plan-ticket"] })) };
    let out = engine.step_change(REPO, &edit).unwrap();
    engine.dispatch(Command::SaveBlueprint { repo: REPO.into(), text: out.after.clone(), previous: out.before }).unwrap();
    assert_eq!(fakes.repo.get("blueprint.toml").unwrap(), out.after);
    // What to do did not change, so its line is left as written.
    assert!(out.after.contains("do = \"Plan it\" # short"), "{}", out.after);
    assert!(out.after.contains("skills = [\"plan-ticket\"]"), "{}", out.after);
}

#[test]
fn a_setting_emptied_in_the_form_leaves_the_file() {
    let (_, engine) = board();
    let after = engine.step_change(REPO, &StepEdit { original: Some("Plan".into()), ..agent("Think", json!({ "do": " " })) }).unwrap().after;
    assert_eq!(names(&after), ["Think", "Build"]);
    assert!(!after.contains("do =") && !after.contains("approve"), "{after}");
}

#[test]
fn a_step_the_board_cannot_run_is_refused_in_words() {
    let (_, engine) = board();
    let refused = |edit: StepEdit| engine.step_change(REPO, &edit).unwrap_err().to_string();
    assert!(refused(agent("Plan", json!({}))).contains("two steps called"));
    assert!(refused(agent("Review", json!({}))).contains("places the board adds"));
    assert!(refused(agent(" ", json!({}))).contains("give the step a name"));
    assert!(refused(agent("Call", json!({ "who": "you", "check": ["done"] }))).contains("are for an agent's step"));
}

fn names(text: &str) -> Vec<String> {
    blueprint::parse(text).unwrap().blueprints["software"].steps.iter().map(|s| s.name.clone()).collect()
}

#[test]
fn a_step_moves_a_place_and_the_comments_travel_with_it() {
    let (_, engine) = board();
    let down = engine.step_reshape(REPO, "software", "Plan", StepMove::Down).unwrap().after;
    assert_eq!(names(&down), ["Build", "Plan"]);
    assert!(down.contains("# The plan comes first") && down.contains("# short"), "{down}");
    let up = engine.step_reshape(REPO, "software", "Build", StepMove::Up).unwrap().after;
    assert_eq!(names(&up), ["Build", "Plan"]);
    assert!(engine.step_reshape(REPO, "software", "Plan", StepMove::Up).unwrap_err().to_string().contains("already the first"));
    assert!(engine.step_reshape(REPO, "software", "Build", StepMove::Down).unwrap_err().to_string().contains("already the last"));
}

#[test]
fn a_step_is_removed_and_the_last_one_stays() {
    let (fakes, engine) = board();
    let after = engine.step_reshape(REPO, "software", "Plan", StepMove::Remove).unwrap().after;
    assert_eq!(names(&after), ["Build"]);
    fakes.repo.put("blueprint.toml", &after);
    let engine = Engine::new(fakes.ports(100)).unwrap();
    assert!(engine.step_reshape(REPO, "software", "Build", StepMove::Remove).unwrap_err().to_string().contains("at least one step"));
}
