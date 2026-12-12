//! Moving over: skills installed on this machine are copied into the Project when the person
//! accepts, never over a skill of the same name, and a phase naming an old-style `skill` that is
//! nowhere is flagged. The machine's skills come from the `InstalledSkills` adapter (a fake here).

use factory_board_engine::fakes::Fakes;
use factory_board_engine::{Command, Engine, Event, LegacySkillState};

const REPO: &str = "/repo";
const HOME: &str = "~/.claude/skills";
const REVIEW: &str = "---\nname: review\ndescription: Review a change before it ships\n---\n\n# Review\n\nRead the diff first.\n";

fn engine() -> (Fakes, Engine) {
    let fakes = Fakes::new();
    fakes.repo.put("factory.toml", "[repo]\nbase_branch = \"main\"\n");
    let engine = Engine::new(fakes.ports(100)).unwrap();
    (fakes, engine)
}

fn copy(engine: &mut Engine, name: &str, source: Option<&str>) -> Result<Vec<Event>, String> {
    engine
        .dispatch(Command::CopySkill { repo: REPO.into(), name: name.into(), source: source.map(Into::into) })
        .map_err(|e| e.to_string())
}

#[test]
fn an_installed_skill_is_copied_in_with_its_supporting_files() {
    let (f, mut engine) = engine();
    f.installed.put(HOME, "review", &[("SKILL.md", REVIEW), ("checklist.md", "- tests\n"), ("refs/style.md", "terse\n")]);
    let events = copy(&mut engine, "review", None).unwrap();
    assert!(events.iter().any(|e| matches!(e, Event::SkillCopied { name, .. } if name == "review")), "{events:?}");
    assert_eq!(f.repo.get(".claude/skills/review/SKILL.md").as_deref(), Some(REVIEW));
    assert_eq!(f.repo.get(".claude/skills/review/checklist.md").as_deref(), Some("- tests\n"));
    assert_eq!(f.repo.get(".claude/skills/review/refs/style.md").as_deref(), Some("terse\n"));
    let skills = engine.skills(REPO).unwrap();
    assert_eq!(skills[0].files, vec!["checklist.md"]);
}

#[test]
fn any_installed_skill_can_be_listed_and_copied_by_the_name_a_plugin_gives_it() {
    let (f, mut engine) = engine();
    f.installed.put(HOME, "review", &[("SKILL.md", REVIEW)]);
    f.installed.put_as("plugin tools", "tdd", "tools:tdd", &[("SKILL.md", "---\nname: tdd\ndescription: Test first\n---\nRed, green.\n"), ("tests.md", "x\n")]);
    let list = engine.installed_skills(REPO);
    let names: Vec<_> = list.iter().map(|s| (s.name.as_str(), s.source.as_str(), s.in_project)).collect();
    assert_eq!(names, [("review", HOME, false), ("tdd", "plugin tools", false)]);
    assert_eq!(list[1].description, "Test first");
    assert_eq!(list[1].files, vec!["tests.md"]);
    copy(&mut engine, "tools:tdd", None).unwrap();
    assert!(f.repo.get(".claude/skills/tdd/tests.md").is_some());
    assert!(engine.installed_skills(REPO).iter().find(|s| s.name == "tdd").unwrap().in_project);
}

#[test]
fn a_copy_never_overwrites_a_project_skill_of_the_same_name() {
    let (f, mut engine) = engine();
    f.repo.put(".claude/skills/review/SKILL.md", "---\nname: review\ndescription: mine\n---\nMy way.\n");
    f.installed.put(HOME, "review", &[("SKILL.md", REVIEW), ("extra.md", "x")]);
    let err = copy(&mut engine, "review", None).unwrap_err();
    assert!(err.contains("already has a skill named \"review\""), "{err}");
    assert!(f.repo.get(".claude/skills/review/SKILL.md").unwrap().contains("My way."));
    assert!(f.repo.get(".claude/skills/review/extra.md").is_none());
}

#[test]
fn one_that_is_not_installed_is_refused() {
    let (_f, mut engine) = engine();
    let err = copy(&mut engine, "ghost", None).unwrap_err();
    assert!(err.contains("not installed") || err.contains("is installed"), "{err}");
}

#[test]
fn a_skill_holding_a_credential_is_refused_without_repeating_it_and_nothing_is_written() {
    let (f, mut engine) = engine();
    let key = "sk-abcdefghijklmnopqrstuvwxyz0123456789";
    f.installed.put(HOME, "leaky", &[("SKILL.md", REVIEW), ("env.md", &format!("use {key} here\n"))]);
    let err = copy(&mut engine, "leaky", None).unwrap_err();
    assert!(err.contains("credential") && err.contains("env.md"), "{err}");
    assert!(!err.contains(key));
    assert!(f.repo.list_all().iter().all(|p| !p.starts_with(".claude/skills/leaky")));
    f.installed.put(HOME, "leaky2", &[("SKILL.md", &format!("---\nname: leaky2\ndescription: d\n---\n{key}\n"))]);
    let err = copy(&mut engine, "leaky2", None).unwrap_err();
    assert!(err.contains("credential") && !err.contains(key), "{err}");
    assert!(f.repo.list_all().iter().all(|p| !p.starts_with(".claude/skills/leaky2")));
}

const LEGACY: &str = r#"# My workflow, comments stay.
version = 1
default = "software"

[workflows.software]

[[workflows.software.phases]]
name = "Drafting"
step = "agent"
skill = "review"
prompt = "Write the article."

[[workflows.software.phases]]
name = "Review"
step = "approval"
"#;

fn phase(e: &Engine, text: &str) -> factory_board_engine::PhaseSummary {
    e.workflow_outline_in(REPO, text).workflows[0].phases[0].clone()
}

#[test]
fn an_old_style_skill_that_cannot_be_found_is_flagged_on_its_phase() {
    let (_f, engine) = engine();
    let p = phase(&engine, LEGACY);
    let l = p.legacy_skill.expect("flagged");
    assert_eq!(l.state, LegacySkillState::NotFound);
    assert!(l.message.contains("\"review\""), "{}", l.message);
}

#[test]
fn an_old_style_skill_is_found_installed_or_in_the_project() {
    let (f, engine) = engine();
    f.installed.put(HOME, "review", &[("SKILL.md", REVIEW)]);
    let l = phase(&engine, LEGACY).legacy_skill.unwrap();
    assert_eq!((l.state, l.source.as_deref()), (LegacySkillState::Installed, Some(HOME)));
    f.repo.put(".claude/skills/review/SKILL.md", REVIEW);
    assert_eq!(phase(&engine, LEGACY).legacy_skill.unwrap().state, LegacySkillState::InProject);
    // A phase with no old-style skill has nothing to flag.
    assert!(engine.workflow_outline_in(REPO, LEGACY).workflows[0].phases[1].legacy_skill.is_none());
}

#[test]
fn moving_a_phase_over_swaps_skill_for_skills_and_keeps_everything_written() {
    let (f, mut engine) = engine();
    f.installed.put(HOME, "review", &[("SKILL.md", REVIEW)]);
    let err = engine.move_skill_over_text(REPO, LEGACY, "software", 0).unwrap_err();
    assert!(err.contains("copy"), "{err}");
    copy(&mut engine, "review", None).unwrap();
    let out = engine.move_skill_over_text(REPO, LEGACY, "software", 0).unwrap();
    assert!(out.contains("skills = [\"review\"]"), "{out}");
    assert!(!out.contains("skill = \"review\""), "{out}");
    assert!(out.contains("# My workflow, comments stay."));
    let p = phase(&engine, &out);
    assert_eq!((p.skills, p.skill, p.goal.as_deref()), (vec!["review".to_string()], None, Some("Write the article.")));
    assert!(p.legacy_skill.is_none() && p.problems.is_empty(), "{:?}", p.problems);
}

#[test]
fn reading_and_listing_never_rewrite_the_workflow_file() {
    let (f, engine) = engine();
    f.repo.put("factory.toml", "[repo]\nbase_branch = \"main\"\n");
    f.repo.put("workflow.toml", LEGACY);
    f.installed.put(HOME, "review", &[("SKILL.md", REVIEW)]);
    let _ = engine.workflow_outline(REPO);
    let _ = engine.installed_skills(REPO);
    assert_eq!(f.repo.get("workflow.toml").as_deref(), Some(LEGACY));
}
