//! Reading a Project's Workflows as a list of phases, for someone who does not write TOML.

use factory_board_engine::fakes::Fakes;
use factory_board_engine::workflow::StepType;
use factory_board_engine::Engine;

const TWO: &str = r#"
version = 1
default = "software"

[workflows.software]

[[workflows.software.phases]]
name = "Planning"
step = "agent"
wait = true

[[workflows.software.phases]]
name = "Building"
step = "agent"

[[workflows.software.phases]]
name = "Proving"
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

[workflows.docs]
labels = ["docs"]

[[workflows.docs.phases]]
name = "Draft"
step = "agent"
"#;

fn engine(fakes: &Fakes) -> Engine {
    Engine::new(fakes.ports(100)).unwrap()
}

#[test]
fn each_phase_shows_its_step_type_wait_and_where_a_failure_goes() {
    let fakes = Fakes::new();
    fakes.repo.put("workflow.toml", TWO);
    let outline = engine(&fakes).workflow_outline("/repo");
    assert!(outline.problems.is_empty());
    let software = outline.workflows.iter().find(|w| w.name == "software").unwrap();
    let shape: Vec<_> = software.phases.iter().map(|p| (p.name.as_str(), p.step, p.waits)).collect();
    assert_eq!(
        shape,
        vec![
            ("Planning", StepType::Agent, true),
            ("Building", StepType::Agent, false),
            ("Proving", StepType::Checks, false),
            ("Review", StepType::Approval, true),
            ("Merge", StepType::Deliver, true),
        ]
    );
    let route = software.phases[2].on_fail.as_ref().unwrap();
    assert_eq!((route.back_to.as_str(), route.retries), ("Building", Some(2)));
    assert!(software.phases[1].on_fail.is_none());
}

#[test]
fn several_workflows_are_listed_with_the_default_marked() {
    let fakes = Fakes::new();
    fakes.repo.put("workflow.toml", TWO);
    let outline = engine(&fakes).workflow_outline("/repo");
    let names: Vec<_> = outline.workflows.iter().map(|w| (w.name.as_str(), w.is_default)).collect();
    assert_eq!(names, vec![("docs", false), ("software", true)]);
    assert_eq!(outline.workflows[0].labels, vec!["docs".to_string()]);
    assert!(outline.on_disk);
}

#[test]
fn a_repo_without_a_file_shows_the_built_in_workflow() {
    let fakes = Fakes::new();
    let outline = engine(&fakes).workflow_outline("/repo");
    assert!(!outline.on_disk);
    assert!(outline.problems.is_empty());
    assert_eq!(outline.workflows.len(), 1);
    assert_eq!(outline.workflows[0].phases.len(), 5);
}

#[test]
fn a_broken_file_shows_its_problems_not_an_empty_list() {
    let fakes = Fakes::new();
    fakes.repo.put("workflow.toml", "version = 1\ndefault = \"nope\"\n");
    let outline = engine(&fakes).workflow_outline("/repo");
    assert!(outline.workflows.is_empty());
    assert!(!outline.problems.is_empty());
}

#[test]
fn a_file_the_board_cannot_run_still_lists_its_phases_with_the_problems() {
    let fakes = Fakes::new();
    let text = TWO.replace("name = \"Draft\"\nstep = \"agent\"", "name = \"Draft\"\nstep = \"agent\"\nproof = [\"x\"]");
    fakes.repo.put("workflow.toml", &text);
    let outline = engine(&fakes).workflow_outline("/repo");
    assert_eq!(outline.workflows.len(), 2);
    assert_eq!(outline.problems.len(), 1);
}

#[test]
fn opening_it_writes_nothing() {
    let fakes = Fakes::new();
    fakes.repo.put("workflow.toml", TWO);
    let _ = engine(&fakes).workflow_outline("/repo");
    assert_eq!(fakes.repo.get("workflow.toml").as_deref(), Some(TWO));
    let bare = Fakes::new();
    let _ = engine(&bare).workflow_outline("/repo");
    assert!(bare.repo.get("workflow.toml").is_none());
}
