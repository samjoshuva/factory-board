//! Sharing a Blueprint as a file and importing one: the receiving team sees every phase and command
//! first, nothing is overwritten, the safety floor holds, and imported commands wait for a person.

use factory_board_engine::fakes::Fakes;
use factory_board_engine::ports::RepoFiles;
use factory_board_engine::{Command, Engine};

const REPO: &str = "/repo";

const BLUEPRINT: &str = r#"
version = 1
default = "writing"

[blueprints.writing]
labels = ["essay"]

[[blueprints.writing.phases]]
name = "Draft"
step = "agent"

[[blueprints.writing.phases]]
name = "Check"
step = "checks"
commands = ["wc -w draft.md"]

[[blueprints.writing.phases]]
name = "Sign off"
step = "approval"

[[blueprints.writing.phases]]
name = "Publish"
step = "deliver"
commands = ["./publish.sh draft.md"]
"#;

fn engine_with(text: Option<&str>) -> (Fakes, Engine) {
    let fakes = Fakes::new();
    fakes.repo.put("factory.toml", "[repo]\nbase_branch = \"main\"\n");
    if let Some(t) = text {
        fakes.repo.put("blueprint.toml", t);
    }
    let engine = Engine::new(fakes.ports(100)).unwrap();
    (fakes, engine)
}

fn import(engine: &mut Engine, text: &str, name: Option<&str>, without_labels: bool) -> Result<(), String> {
    engine
        .dispatch(Command::ImportBlueprint { repo: REPO.into(), text: text.into(), name: name.map(Into::into), without_labels })
        .map(|_| ())
        .map_err(|e| e.to_string())
}

/// The shared file of `writing`, as another team would receive it.
fn shared() -> String {
    let (_f, engine) = engine_with(Some(BLUEPRINT));
    engine.export_blueprint(REPO, "writing").unwrap()
}

#[test]
fn an_exported_blueprint_is_a_file_that_stands_alone() {
    let text = shared();
    let (_f, receiver) = engine_with(None);
    let preview = receiver.preview_blueprint_import(REPO, &text);
    assert!(preview.problems.is_empty(), "{:?}", preview.problems);
    assert_eq!(preview.blueprint.as_deref(), Some("writing"));
    assert_eq!(preview.labels, vec!["essay"]);
    let names: Vec<&str> = preview.phases.iter().map(|p| p.phase.as_str()).collect();
    assert_eq!(names, ["Draft", "Check", "Sign off", "Publish"]);
    assert_eq!(preview.phases[1].commands, vec!["wc -w draft.md"]);
    assert_eq!(preview.phases[3].commands, vec!["./publish.sh draft.md"]);
}

#[test]
fn exporting_a_blueprint_that_does_not_exist_says_so() {
    let (_f, engine) = engine_with(Some(BLUEPRINT));
    let why = engine.export_blueprint(REPO, "nope").unwrap_err().to_string();
    assert!(why.contains("nope") && why.contains("Fix"), "{why}");
}

#[test]
fn previewing_writes_nothing() {
    let (fakes, receiver) = engine_with(None);
    receiver.preview_blueprint_import(REPO, &shared());
    assert_eq!(fakes.repo.read(REPO, "blueprint.toml").unwrap(), None);
}

#[test]
fn an_import_adds_the_blueprint_and_its_commands_wait_for_approval() {
    let (fakes, mut receiver) = engine_with(None);
    import(&mut receiver, &shared(), None, false).unwrap();
    assert!(fakes.repo.read(REPO, "blueprint.toml").unwrap().unwrap().contains("[blueprints.writing]"));
    // The receiving team's own blueprint is still there.
    let outline = receiver.blueprint_outline(REPO);
    let names: Vec<&str> = outline.blueprints.iter().map(|w| w.name.as_str()).collect();
    assert!(names.contains(&"writing") && names.contains(&"software"), "{names:?}");
    let pending = receiver.command_approvals(REPO);
    assert_eq!(pending.len(), 2);
    assert!(pending.iter().all(|p| p.commands.iter().all(|c| !c.approved)));
    assert!(receiver.state().command_approvals.is_empty());
}

#[test]
fn a_name_already_in_use_is_reported_not_overwritten() {
    let (fakes, mut receiver) = engine_with(Some(BLUEPRINT));
    let before = fakes.repo.read(REPO, "blueprint.toml").unwrap();
    let text = shared().replace("\"./publish.sh draft.md\"", "\"./other.sh\"");
    assert!(receiver.preview_blueprint_import(REPO, &text).name_taken);
    let why = import(&mut receiver, &text, None, false).unwrap_err();
    assert!(why.contains("writing") && why.contains("already"), "{why}");
    assert_eq!(fakes.repo.read(REPO, "blueprint.toml").unwrap(), before);
    // Under another name it comes in.
    import(&mut receiver, &text, Some("writing 2"), true).unwrap();
    assert!(receiver.blueprint_outline(REPO).blueprints.iter().any(|w| w.name == "writing 2"));
}

#[test]
fn a_label_already_in_use_is_reported() {
    let (_f, mut receiver) = engine_with(Some(BLUEPRINT));
    let text = shared();
    let preview = receiver.preview_blueprint_import(REPO, &text);
    assert_eq!(preview.label_conflicts.len(), 1);
    assert_eq!(preview.label_conflicts[0].label, "essay");
    assert_eq!(preview.label_conflicts[0].blueprint, "writing");
    let why = import(&mut receiver, &text, Some("essays"), false).unwrap_err();
    assert!(why.contains("essay") && why.contains("writing"), "{why}");
    import(&mut receiver, &text, Some("essays"), true).unwrap();
}

#[test]
fn an_import_that_lowers_the_safety_floor_is_refused() {
    // A delivery with no approval before it would skip a person.
    let text = r#"
version = 1
default = "quick"

[blueprints.quick]

[[blueprints.quick.phases]]
name = "Do"
step = "agent"

[[blueprints.quick.phases]]
name = "Ship"
step = "deliver"
commands = ["./ship.sh"]
"#;
    let (fakes, mut receiver) = engine_with(None);
    let preview = receiver.preview_blueprint_import(REPO, text);
    assert!(preview.problems.join("\n").contains("skip a person"), "{:?}", preview.problems);
    let why = import(&mut receiver, text, None, false).unwrap_err();
    assert!(why.contains("skip a person"), "{why}");
    assert_eq!(fakes.repo.read(REPO, "blueprint.toml").unwrap(), None);
}

#[test]
fn a_file_that_does_not_parse_is_refused_with_why() {
    let (_f, mut receiver) = engine_with(None);
    let why = import(&mut receiver, "this is not a blueprint", None, false).unwrap_err();
    assert!(why.contains("Fix"), "{why}");
}

#[test]
fn a_file_with_several_blueprints_is_refused() {
    let (_f, mut receiver) = engine_with(None);
    let two = BLUEPRINT.replace(
        "default = \"writing\"",
        "default = \"writing\"\n\n[blueprints.two]\n[[blueprints.two.phases]]\nname = \"A\"\nstep = \"agent\"\n",
    );
    let why = import(&mut receiver, &two, None, false).unwrap_err();
    assert!(why.contains("one Blueprint"), "{why}");
}

#[test]
fn an_import_never_inherits_an_approval_from_another_blueprint() {
    let (_fakes, mut engine) = engine_with(Some(BLUEPRINT));
    engine
        .dispatch(Command::ApproveCommands {
            repo: REPO.into(),
            blueprint: "writing".into(),
            phase: "Publish".into(),
            commands: vec!["./publish.sh draft.md".into()],
        })
        .unwrap();
    // The same phase name and command, arriving as another Blueprint.
    import(&mut engine, &shared(), Some("copy"), true).unwrap();

    let shown = engine.command_approvals(REPO);
    let publish = |w: &str| shown.iter().find(|p| p.blueprint == w && p.phase == "Publish").unwrap().commands[0].approved;
    assert!(publish("writing"), "the original keeps its approval");
    assert!(!publish("copy"), "the import shows unapproved");
}
