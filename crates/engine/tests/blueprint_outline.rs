//! Reading a Project's Blueprints as a list of phases, for someone who does not write TOML.

use factory_board_engine::fakes::Fakes;
use factory_board_engine::blueprint::StepType;
use factory_board_engine::{Command, Engine};

const TWO: &str = r#"
version = 1
default = "software"

[blueprints.software]

[[blueprints.software.phases]]
name = "Planning"
step = "agent"
wait = true

[[blueprints.software.phases]]
name = "Building"
step = "agent"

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

[blueprints.docs]
labels = ["docs"]

[[blueprints.docs.phases]]
name = "Draft"
step = "agent"
"#;

fn engine(fakes: &Fakes) -> Engine {
    Engine::new(fakes.ports(100)).unwrap()
}

#[test]
fn each_phase_shows_its_step_type_wait_and_where_a_failure_goes() {
    let fakes = Fakes::new();
    fakes.repo.put("blueprint.toml", TWO);
    let outline = engine(&fakes).blueprint_outline("/repo");
    assert!(outline.problems.is_empty());
    let software = outline.blueprints.iter().find(|w| w.name == "software").unwrap();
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
fn several_blueprints_are_listed_with_the_default_marked() {
    let fakes = Fakes::new();
    fakes.repo.put("blueprint.toml", TWO);
    let outline = engine(&fakes).blueprint_outline("/repo");
    let names: Vec<_> = outline.blueprints.iter().map(|w| (w.name.as_str(), w.is_default)).collect();
    assert_eq!(names, vec![("docs", false), ("software", true)]);
    assert_eq!(outline.blueprints[0].labels, vec!["docs".to_string()]);
    assert!(outline.on_disk);
}

#[test]
fn a_repo_without_a_file_shows_the_built_in_blueprint() {
    let fakes = Fakes::new();
    let outline = engine(&fakes).blueprint_outline("/repo");
    assert!(!outline.on_disk);
    assert!(outline.problems.is_empty());
    assert_eq!(outline.blueprints.len(), 1);
    assert_eq!(outline.blueprints[0].phases.len(), 5);
}

#[test]
fn a_broken_file_shows_its_problems_not_an_empty_list() {
    let fakes = Fakes::new();
    fakes.repo.put("blueprint.toml", "version = 1\ndefault = \"nope\"\n");
    let outline = engine(&fakes).blueprint_outline("/repo");
    assert!(outline.blueprints.is_empty());
    assert!(!outline.problems.is_empty());
}

#[test]
fn a_file_the_board_cannot_run_still_lists_its_phases_with_the_problems() {
    let fakes = Fakes::new();
    let text = TWO.replace("project_checks = true\n", "project_checks = true\nwait = true\n");
    fakes.repo.put("blueprint.toml", &text);
    let outline = engine(&fakes).blueprint_outline("/repo");
    assert_eq!(outline.blueprints.len(), 2);
    assert_eq!(outline.problems.len(), 1);
}

#[test]
fn opening_it_writes_nothing() {
    let fakes = Fakes::new();
    fakes.repo.put("blueprint.toml", TWO);
    let _ = engine(&fakes).blueprint_outline("/repo");
    assert_eq!(fakes.repo.get("blueprint.toml").as_deref(), Some(TWO));
    let bare = Fakes::new();
    let _ = engine(&bare).blueprint_outline("/repo");
    assert!(bare.repo.get("blueprint.toml").is_none());
}

#[test]
fn a_problem_is_listed_beside_the_phase_it_is_about() {
    let out = engine(&Fakes::new()).blueprint_outline_of(&TWO.replace("retries = 2", "retries = 99"));
    let software = out.blueprints.iter().find(|w| w.name == "software").unwrap();
    assert_eq!(software.phases[2].problems.len(), 1);
    assert!(software.phases[2].problems[0].contains("between 1 and 10"));
    assert!(software.phases[1].problems.is_empty() && out.file_problems.is_empty() && !out.problems.is_empty());
}

#[test]
fn a_blueprint_with_problems_cannot_be_saved_and_a_good_one_is_written_to_the_same_file() {
    let fakes = Fakes::new();
    fakes.repo.put("blueprint.toml", TWO);
    let mut e = engine(&fakes);
    let mut save = |text: &str| e.dispatch(Command::SaveBlueprint { repo: "/repo".into(), text: text.into(), previous: Some(TWO.into()) });
    assert!(save(&TWO.replace("retries = 2", "retries = 99")).is_err());
    assert_eq!(fakes.repo.get("blueprint.toml").as_deref(), Some(TWO));
    let good = TWO.replace("retries = 2", "retries = 3");
    save(&good).unwrap();
    assert_eq!(fakes.repo.get("blueprint.toml").as_deref(), Some(good.as_str()));
}

#[test]
fn a_file_changed_on_disk_since_it_was_opened_is_not_overwritten() {
    let fakes = Fakes::new();
    let theirs = format!("{TWO}\n# someone else\n");
    fakes.repo.put("blueprint.toml", &theirs);
    let mine = TWO.replace("retries = 2", "retries = 3");
    let r = engine(&fakes).dispatch(Command::SaveBlueprint { repo: "/repo".into(), text: mine, previous: Some(TWO.into()) });
    assert!(r.is_err());
    assert_eq!(fakes.repo.get("blueprint.toml").as_deref(), Some(theirs.as_str()));
}
