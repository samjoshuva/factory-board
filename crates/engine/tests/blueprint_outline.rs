//! Reading a Project's Blueprints as a list of steps, for someone who does not write TOML.

use factory_board_engine::fakes::Fakes;
use factory_board_engine::blueprint::{Deliver, DeliverKind};
use factory_board_engine::{Command, Engine};

const TWO: &str = r#"
version = 2

[blueprints.software]
deliver = "pull request"

[[blueprints.software.steps]]
name = "Plan"
approve = true

[[blueprints.software.steps]]
name = "Build"
check = ["The words are plain"]

[blueprints.docs]
labels = ["docs"]

[[blueprints.docs.steps]]
name = "Draft"
"#;

fn engine(fakes: &Fakes) -> Engine {
    Engine::new(fakes.ports(100)).unwrap()
}

#[test]
fn each_blueprint_shows_its_steps_as_written_and_what_the_board_adds() {
    let fakes = Fakes::new();
    fakes.repo.put("blueprint.toml", TWO);
    let outline = engine(&fakes).blueprint_outline("/repo");
    assert!(outline.problems.is_empty());
    let software = outline.blueprints.iter().find(|w| w.name == "software").unwrap();
    let shape: Vec<_> = software.steps.iter().map(|s| (s.step.name.as_str(), s.plan, s.checks_follow)).collect();
    assert_eq!(shape, [("Plan", true, false), ("Build", false, true)]);
    assert_eq!(software.steps[1].step.check, ["The words are plain"]);
    assert_eq!(software.deliver, Some(Deliver::Known(DeliverKind::PullRequest)));
    let docs = outline.blueprints.iter().find(|w| w.name == "docs").unwrap();
    assert!(docs.deliver.is_none() && !docs.steps[0].checks_follow);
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
    assert_eq!(outline.blueprints[0].steps.len(), 2);
}

#[test]
fn a_broken_file_shows_its_problems_not_an_empty_list() {
    let fakes = Fakes::new();
    fakes.repo.put("blueprint.toml", "version = 2\ndefault = \"nope\"\n");
    let outline = engine(&fakes).blueprint_outline("/repo");
    assert!(outline.blueprints.is_empty());
    assert!(!outline.problems.is_empty());
}

#[test]
fn a_file_the_board_cannot_run_still_lists_its_steps_with_the_problems() {
    let fakes = Fakes::new();
    let text = TWO.replace("approve = true\n", "approve = true\ncheck = [\"It is short\"]\n");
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
fn a_problem_is_listed_beside_the_step_it_is_about() {
    let out = engine(&Fakes::new()).blueprint_outline_of(&TWO.replace("The words are plain", ""));
    let software = out.blueprints.iter().find(|w| w.name == "software").unwrap();
    assert_eq!(software.steps[1].problems.len(), 1);
    assert!(software.steps[1].problems[0].contains("a line in check is empty"));
    assert!(software.steps[0].problems.is_empty() && out.file_problems.is_empty() && !out.problems.is_empty());
}

#[test]
fn a_blueprint_with_problems_cannot_be_saved_and_a_good_one_is_written_to_the_same_file() {
    let fakes = Fakes::new();
    fakes.repo.put("blueprint.toml", TWO);
    let mut e = engine(&fakes);
    let mut save = |text: &str| e.dispatch(Command::SaveBlueprint { repo: "/repo".into(), text: text.into(), previous: Some(TWO.into()) });
    assert!(save(&TWO.replace("The words are plain", "")).is_err());
    assert_eq!(fakes.repo.get("blueprint.toml").as_deref(), Some(TWO));
    let good = TWO.replace("The words are plain", "The words are short");
    save(&good).unwrap();
    assert_eq!(fakes.repo.get("blueprint.toml").as_deref(), Some(good.as_str()));
}

#[test]
fn a_file_changed_on_disk_since_it_was_opened_is_not_overwritten() {
    let fakes = Fakes::new();
    let theirs = format!("{TWO}\n# someone else\n");
    fakes.repo.put("blueprint.toml", &theirs);
    let mine = TWO.replace("The words are plain", "The words are short");
    let r = engine(&fakes).dispatch(Command::SaveBlueprint { repo: "/repo".into(), text: mine, previous: Some(TWO.into()) });
    assert!(r.is_err());
    assert_eq!(fakes.repo.get("blueprint.toml").as_deref(), Some(theirs.as_str()));
}
