//! The Codebase file: `project.toml`, with a root `factory.toml` still read when it is the only one.

use factory_board_engine::fakes::Fakes;
use factory_board_engine::{Command, Engine};

const REPO: &str = "/work/app";

fn engine_with(files: &[(&str, &str)]) -> (Fakes, Engine) {
    let fakes = Fakes::new();
    for (path, text) in files {
        fakes.repo.put(path, text);
    }
    let engine = Engine::new(fakes.ports(0)).unwrap();
    (fakes, engine)
}

fn checks(cmd: &str) -> String {
    format!("[repo]\nbase_branch = \"main\"\n\n[[checks]]\nname = \"build\"\ncommand = \"{cmd}\"\n")
}

#[test]
fn a_codebase_with_only_factory_toml_behaves_as_before() {
    let (fakes, mut engine) = engine_with(&[("factory.toml", &checks("old build"))]);
    assert_eq!(engine.project_config(REPO).unwrap().checks[0].command, "old build");
    let file = engine.config_file(REPO).unwrap();
    assert!(file.on_disk && file.path == "factory.toml" && file.ignored.is_none());

    let edited = checks("older build");
    engine
        .dispatch(Command::SaveConfig { repo: REPO.into(), text: edited.clone(), previous: Some(checks("old build")) })
        .unwrap();
    assert_eq!(fakes.repo.get("factory.toml").as_deref(), Some(edited.as_str()));
    assert!(fakes.repo.get("project.toml").is_none(), "a save does not move the file");
}

#[test]
fn a_codebase_with_project_toml_uses_it() {
    let (_f, engine) = engine_with(&[("project.toml", &checks("new build"))]);
    assert_eq!(engine.project_config(REPO).unwrap().checks[0].command, "new build");
    let file = engine.config_file(REPO).unwrap();
    assert!(file.path == "project.toml" && file.ignored.is_none());
}

#[test]
fn with_both_project_toml_wins_and_the_board_says_the_old_one_is_ignored() {
    let (_f, engine) = engine_with(&[("project.toml", &checks("new build")), ("factory.toml", &checks("old build"))]);
    assert_eq!(engine.project_config(REPO).unwrap().checks[0].command, "new build");
    let file = engine.config_file(REPO).unwrap();
    assert_eq!(file.path, "project.toml");
    let note = file.ignored.expect("the board says factory.toml is ignored");
    assert!(note.contains("factory.toml") && note.contains("ignored"), "{note}");
}

#[test]
fn a_new_setup_accepts_project_toml() {
    let (fakes, mut engine) = engine_with(&[("package.json", r#"{"scripts":{"build":"vite build"}}"#)]);
    engine.dispatch(Command::StandardSetup { repo: REPO.into(), template: "software".into() }).unwrap();
    engine.dispatch(Command::AcceptSetup { repo: REPO.into(), number: 1 }).unwrap();
    assert!(fakes.repo.get("project.toml").is_some());
    assert!(fakes.repo.get("factory.toml").is_none());
}

#[test]
fn a_setup_of_an_old_codebase_does_not_add_a_second_file() {
    let (fakes, mut engine) = engine_with(&[("factory.toml", &checks("old build"))]);
    engine.dispatch(Command::StandardSetup { repo: REPO.into(), template: "software".into() }).unwrap();
    engine.dispatch(Command::AcceptSetup { repo: REPO.into(), number: 1 }).unwrap();
    assert!(fakes.repo.get("project.toml").is_none());
}
