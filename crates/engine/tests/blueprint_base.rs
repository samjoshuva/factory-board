//! A Blueprint based on another: it names a base and changes only what differs.

use factory_board_engine::fakes::Fakes;
use factory_board_engine::blueprint::StepType;
use factory_board_engine::{Command, Engine};

const SOFTWARE: &str = r#"
version = 1
default = "software"

[blueprints.software]

[[blueprints.software.phases]]
name = "Building"
step = "agent"
goal = "Build it."

[[blueprints.software.phases]]
name = "Proving"
step = "checks"
project_checks = true
on_fail = { back_to = "Building", retries = 2 }

[[blueprints.software.phases]]
name = "Review"
step = "approval"

[[blueprints.software.phases]]
name = "Merge"
step = "deliver"
pull_request = true
"#;

fn file(bugs: &str) -> String {
    format!("{SOFTWARE}\n[blueprints.bugs]\nlabels = [\"bug\"]\n{bugs}")
}

fn outline(text: &str) -> factory_board_engine::BlueprintOutline {
    let fakes = Fakes::new();
    fakes.repo.put("blueprint.toml", text);
    Engine::new(fakes.ports(100)).unwrap().blueprint_outline("/repo")
}

#[test]
fn a_blueprint_takes_the_phases_of_its_base_and_marks_what_it_changed() {
    let o = outline(&file("base = \"software\"\n[blueprints.bugs.override.Building]\ngoal = \"Fix the bug.\"\n"));
    assert!(o.problems.is_empty(), "{:?}", o.problems);
    let bugs = o.blueprints.iter().find(|w| w.name == "bugs").unwrap();
    assert_eq!(bugs.base.as_deref(), Some("software"));
    assert_eq!(bugs.labels, vec!["bug".to_string()]);
    let shape: Vec<_> = bugs.phases.iter().map(|p| (p.name.as_str(), p.step, p.changed.clone())).collect();
    assert_eq!(
        shape,
        vec![
            ("Building", StepType::Agent, vec!["goal".to_string()]),
            ("Proving", StepType::Checks, vec![]),
            ("Review", StepType::Approval, vec![]),
            ("Merge", StepType::Deliver, vec![]),
        ]
    );
    assert!(o.blueprints.iter().find(|w| w.name == "software").unwrap().base.is_none());
}

#[test]
fn an_override_can_change_where_a_failure_goes() {
    let o = outline(&file("base = \"software\"\n[blueprints.bugs.override.Proving]\non_fail = { back_to = \"Building\", retries = 5 }\n"));
    assert!(o.problems.is_empty(), "{:?}", o.problems);
    let p = &o.blueprints.iter().find(|w| w.name == "bugs").unwrap().phases[1];
    assert_eq!(p.on_fail.as_ref().unwrap().retries, Some(5));
    assert_eq!(p.changed, vec!["on_fail".to_string()]);
}

#[test]
fn a_missing_base_is_refused_with_a_reason() {
    let o = outline(&file("base = \"nowhere\"\n"));
    assert!(o.blueprints.is_empty());
    assert!(o.problems.iter().any(|p| p.contains("bugs") && p.contains("nowhere") && p.contains("not a blueprint")), "{:?}", o.problems);
}

#[test]
fn a_loop_of_bases_is_refused_with_a_reason() {
    let text = format!("{SOFTWARE}\n[blueprints.a]\nbase = \"b\"\n[blueprints.b]\nbase = \"a\"\n");
    let o = outline(&text);
    assert!(o.blueprints.is_empty());
    assert!(o.problems.iter().any(|p| p.contains("loop") && p.contains("\"a\"") && p.contains("\"b\"")), "{:?}", o.problems);
    let own = format!("{SOFTWARE}\n[blueprints.a]\nbase = \"a\"\n");
    assert!(outline(&own).problems.iter().any(|p| p.contains("loop")));
}

#[test]
fn a_base_of_a_base_is_followed() {
    let text = file("base = \"software\"\n[blueprints.bugs.override.Building]\ngoal = \"Fix the bug.\"\n")
        + "\n[blueprints.hotfix]\nbase = \"bugs\"\n[blueprints.hotfix.override.Building]\nprompt = \"urgent\"\n";
    let o = outline(&text);
    assert!(o.problems.is_empty(), "{:?}", o.problems);
    let hot = o.blueprints.iter().find(|w| w.name == "hotfix").unwrap();
    assert_eq!(hot.phases.len(), 4);
    assert_eq!(hot.phases[0].changed, vec!["prompt".to_string()], "marked against its own base");
}

#[test]
fn an_override_naming_a_phase_the_base_lacks_is_refused() {
    let o = outline(&file("base = \"software\"\n[blueprints.bugs.override.Shipping]\ngoal = \"x\"\n"));
    assert!(o.problems.iter().any(|p| p.contains("Shipping") && p.contains("base")), "{:?}", o.problems);
}

#[test]
fn a_blueprint_with_a_base_does_not_also_list_phases() {
    let o = outline(&file("base = \"software\"\n[[blueprints.bugs.phases]]\nname = \"X\"\nstep = \"agent\"\n"));
    assert!(o.problems.iter().any(|p| p.contains("bugs") && p.contains("base")), "{:?}", o.problems);
}

#[test]
fn no_override_makes_an_approval_or_delivery_happen_without_a_person() {
    for (phase, line) in [("Review", "wait = false"), ("Merge", "wait = false"), ("Review", "step = \"agent\"")] {
        let text = file(&format!("base = \"software\"\n[blueprints.bugs.override.{phase}]\n{line}\n"));
        let o = outline(&text);
        assert!(!o.problems.is_empty() || o.blueprints.is_empty(), "{phase} {line} was accepted");
        let fakes = Fakes::new();
        let mut engine = Engine::new(fakes.ports(100)).unwrap();
        assert!(
            engine.dispatch(Command::SaveBlueprint { repo: "/repo".into(), text, previous: None }).is_err(),
            "{phase} {line} was saved"
        );
    }
}

#[test]
fn a_task_status_the_board_does_not_know_is_refused_with_the_ones_it_does() {
    let o = outline(&file("base = \"software\"\ntask_status = \"doing\"\n"));
    assert!(o.problems.iter().any(|p| p.contains("doing") && p.contains("in_progress") && p.contains("off")), "{:?}", o.problems);

    let o = outline(&file("base = \"software\"\n[blueprints.bugs.override.Merge]\ntask_status = \"ship\"\n"));
    assert!(o.problems.iter().any(|p| p.contains("Merge") && p.contains("ship")), "{:?}", o.problems);

    let o = outline(&file("base = \"software\"\ntask_status = \"off\"\n"));
    assert!(o.problems.is_empty(), "{:?}", o.problems);
}
