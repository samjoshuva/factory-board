//! Rubrics: what the judge, the reviewer and the Retro look for is read from files in the Project.
//! The shipped defaults read, a file the board cannot act on is refused with the fix, the Software
//! Template writes the defaults into the Project, and agents cannot change them.

use factory_board_engine::fakes::Fakes;
use factory_board_engine::gates::is_rule_path;
use factory_board_engine::rubrics::{parse, Rubric, RubricKind};
use factory_board_engine::{Command, Engine};

#[test]
fn the_shipped_rubrics_read() {
    for kind in RubricKind::ALL {
        let rubric = Rubric::default_for(kind);
        assert!(!rubric.body.is_empty(), "{kind:?}");
    }
    let reviewer = Rubric::default_for(RubricKind::Reviewer);
    assert_eq!((reviewer.send_back_level(), reviewer.note_level()), ("finding", "note"));
    assert!(reviewer.sends_back_text().starts_with("Only these send the work back"));
    assert!(reviewer.notes_text().starts_with("Notes include"));
}

#[test]
fn a_judge_file_whose_labels_the_board_cannot_act_on_is_refused_with_the_fix() {
    let with = |labels: &str| format!("---\nlabels: {labels}\n---\nLook at the evidence.\n");
    assert!(parse(RubricKind::Judge, &with("cannot_tell, shows, does_not_show")).is_ok(), "order is free");
    let strange = parse(RubricKind::Judge, &with("shows, does_not_show, cannot_tell, maybe")).unwrap_err();
    assert!(strange.contains("\"maybe\"") && strange.contains("Fix:"), "{strange}");
    let missing = parse(RubricKind::Judge, &with("shows, does_not_show")).unwrap_err();
    assert!(missing.contains("cannot_tell") && missing.contains("Fix:"), "{missing}");
    let none = parse(RubricKind::Judge, "Look at the evidence.\n").unwrap_err();
    assert!(none.contains("labels") && none.contains("Fix:"), "{none}");
}

#[test]
fn a_reviewer_file_must_name_two_levels_and_which_sends_work_back() {
    let file = |head: &str| format!("---\n{head}\n---\n## Sends the work back\n\nData loss.\n");
    let ok = parse(RubricKind::Reviewer, &file("severities: blocker, remark\nsend_back: blocker")).unwrap();
    assert_eq!((ok.send_back_level(), ok.note_level()), ("blocker", "remark"));
    for bad in ["severities: blocker, remark\nsend_back: other", "severities: blocker\nsend_back: blocker", "severities: a, b, c\nsend_back: a", "send_back: a"] {
        let why = parse(RubricKind::Reviewer, &file(bad)).unwrap_err();
        assert!(why.contains("Fix:"), "{bad}: {why}");
    }
    let no_section = parse(RubricKind::Reviewer, "---\nseverities: finding, note\nsend_back: finding\n---\nBe kind.\n").unwrap_err();
    assert!(no_section.contains("Sends the work back"), "{no_section}");
}

#[test]
fn an_empty_file_an_unknown_setting_and_a_credential_are_refused() {
    assert!(parse(RubricKind::Retro, "---\nmodel: x\n---\n").unwrap_err().contains("Fix:"));
    assert!(parse(RubricKind::Retro, "---\ncolour: red\n---\nLook.\n").unwrap_err().contains("\"colour\""));
    let secret = parse(RubricKind::Retro, "Use ghp_0123456789abcdefghijklmnop to read.\n").unwrap_err();
    assert!(secret.contains("credential") && !secret.contains("ghp_"), "{secret}");
    assert_eq!(parse(RubricKind::Retro, "---\nmodel: small-model\n---\nLook.\n").unwrap().model.as_deref(), Some("small-model"));
}

#[test]
fn an_agent_cannot_change_a_rubric() {
    for kind in RubricKind::ALL {
        assert!(is_rule_path(&kind.path()), "{}", kind.path());
    }
}

fn setup_files(template: &str) -> Vec<String> {
    let fakes = Fakes::new();
    fakes.repo.put("factory.toml", "[repo]\nbase_branch = \"main\"\n");
    let mut engine = Engine::new(fakes.ports(100)).unwrap();
    engine.dispatch(Command::StandardSetup { repo: "/repo".into(), template: template.into() }).unwrap();
    engine.state().setup.as_ref().unwrap().files.keys().cloned().collect()
}

#[test]
fn the_software_template_writes_the_default_rubrics_into_the_project() {
    let files = setup_files("software");
    for kind in RubricKind::ALL {
        assert!(files.contains(&kind.path()), "{files:?}");
    }
    assert!(!setup_files("seo-article").iter().any(|f| f.starts_with(".claude/rubrics")));
}

const OWN: &str = "---\nlabels: shows, does_not_show, cannot_tell\n---\nCHECK THE FILE NAME LITERALLY.\n";
const NEWER: &str = "---\nlabels: shows, does_not_show, cannot_tell\n---\nCHECK THE PAGE LITERALLY.\n";

/// Card 1 started on the shipped software Blueprint, in a Project that holds its own judge rubric.
fn started_card() -> (Fakes, Engine) {
    use factory_board_engine::blueprint::DEFAULT_BLUEPRINT;
    let fakes = Fakes::new();
    fakes.repo.put("factory.toml", "[repo]\nbase_branch = \"main\"\n");
    fakes.repo.put("blueprint.toml", DEFAULT_BLUEPRINT);
    fakes.repo.put(".claude/rubrics/judge.md", OWN);
    let mut engine = Engine::new(fakes.ports(100)).unwrap();
    engine.dispatch(Command::ConnectRepo { repo: "me/app".into() }).unwrap();
    fakes.github.file_issue("Export", "Export the board.\n\n## Acceptance criteria\n\n1. Export writes a file\n", &["inbox"]);
    engine.dispatch(Command::Sync).unwrap();
    let previous = fakes.repo.get("blueprint.toml");
    engine.dispatch(Command::SaveBlueprint { repo: "/repo".into(), text: DEFAULT_BLUEPRINT.into(), previous }).unwrap();
    engine.dispatch(Command::PromoteToTicket { card: 1, criteria: vec![] }).unwrap();
    (fakes, engine)
}

#[test]
fn a_started_card_keeps_its_rubric_and_a_change_is_offered_as_the_newer_version() {
    let (fakes, mut engine) = started_card();
    let kept = |engine: &Engine| engine.placement(1).unwrap().pinned_skills.get("rubrics/judge").map(|s| s.content.clone());
    assert_eq!(kept(&engine).as_deref(), Some(OWN), "the card holds the text it started with");
    assert!(engine.card_page(1).unwrap().blueprint_update.is_none());

    fakes.repo.put(".claude/rubrics/judge.md", NEWER);
    engine.dispatch(Command::Sync).unwrap();

    assert_eq!(kept(&engine).as_deref(), Some(OWN), "an edit changes nothing for a started card");
    let update = engine.card_page(1).unwrap().blueprint_update.expect("the card offers the newer version");
    assert_eq!(update.changed_skills, vec!["rubrics/judge"]);

    engine.dispatch(Command::UseCurrentBlueprint { card: 1 }).unwrap();
    assert_eq!(kept(&engine).as_deref(), Some(NEWER));
    assert!(engine.card_page(1).unwrap().blueprint_update.is_none());
}
