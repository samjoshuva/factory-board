//! Skills in the Project: folders with a SKILL.md, listed, created, edited and deleted through the
//! engine, read from the project files. Problems are reported without repeating a secret.

use factory_board_engine::fakes::Fakes;
use factory_board_engine::{Command, Engine, Event};

const REPO: &str = "/repo";

const REVIEW: &str = "---\nname: review\ndescription: Review a change before it ships\n---\n\n# Review\n\nRead the diff first.\n";

fn engine() -> (Fakes, Engine) {
    let fakes = Fakes::new();
    fakes.repo.put("factory.toml", "[repo]\nbase_branch = \"main\"\n");
    let engine = Engine::new(fakes.ports(100)).unwrap();
    (fakes, engine)
}

fn save(engine: &mut Engine, name: &str, text: &str, previous: Option<&str>) -> Result<Vec<Event>, String> {
    engine
        .dispatch(Command::SaveSkill { repo: REPO.into(), name: name.into(), text: text.into(), previous: previous.map(Into::into) })
        .map_err(|e| e.to_string())
}

#[test]
fn a_project_with_no_skills_lists_none() {
    let (_f, engine) = engine();
    assert!(engine.skills(REPO).unwrap().is_empty());
}

#[test]
fn skills_are_listed_with_name_description_content_and_supporting_files() {
    let (f, engine) = engine();
    f.repo.put(".claude/skills/review/SKILL.md", REVIEW);
    f.repo.put(".claude/skills/review/checklist.md", "- tests\n");
    f.repo.put(".claude/skills/write/SKILL.md", "---\nname: write\ndescription: Write an article\n---\nBody\n");
    let skills = engine.skills(REPO).unwrap();
    let names: Vec<&str> = skills.iter().map(|s| s.name.as_str()).collect();
    assert_eq!(names, ["review", "write"]);
    assert_eq!(skills[0].description, "Review a change before it ships");
    assert_eq!(skills[0].content, REVIEW);
    assert_eq!(skills[0].files, vec!["checklist.md"]);
    assert!(skills[0].problems.is_empty(), "{:?}", skills[0].problems);
}

#[test]
fn a_folder_without_skill_md_is_reported() {
    let (f, engine) = engine();
    f.repo.put(".claude/skills/lonely/notes.md", "hi");
    let skills = engine.skills(REPO).unwrap();
    assert_eq!(skills.len(), 1);
    assert!(skills[0].problems.iter().any(|p| p.contains("SKILL.md")), "{:?}", skills[0].problems);
}

#[test]
fn a_missing_name_description_or_empty_content_is_reported() {
    let (f, engine) = engine();
    f.repo.put(".claude/skills/a/SKILL.md", "---\ndescription: d\n---\nBody\n");
    f.repo.put(".claude/skills/b/SKILL.md", "---\nname: b\n---\nBody\n");
    f.repo.put(".claude/skills/c/SKILL.md", "---\nname: c\ndescription: d\n---\n\n");
    f.repo.put(".claude/skills/d/SKILL.md", "no front matter at all\n");
    let skills = engine.skills(REPO).unwrap();
    let problems = |n: &str| skills.iter().find(|s| s.name == n).unwrap().problems.join(" | ");
    assert!(problems("a").contains("name"), "{}", problems("a"));
    assert!(problems("b").contains("description"), "{}", problems("b"));
    assert!(problems("c").contains("empty"), "{}", problems("c"));
    assert!(problems("d").contains("name") && problems("d").contains("description"), "{}", problems("d"));
}

#[test]
fn credential_like_content_is_reported_and_never_repeated() {
    let (f, engine) = engine();
    let secret = "ghp_abcdefghijklmnopqrstuvwxyz0123456789";
    f.repo.put(".claude/skills/leak/SKILL.md", &format!("---\nname: leak\ndescription: d\n---\nUse token {secret} to push.\n"));
    let skills = engine.skills(REPO).unwrap();
    let all = skills[0].problems.join(" | ");
    assert!(all.contains("credential"), "{all}");
    assert!(!all.contains(secret) && !all.contains("abcdefghijkl"), "{all}");
}

#[test]
fn creating_a_skill_writes_its_folder_and_lists_it() {
    let (f, mut engine) = engine();
    let events = save(&mut engine, "review", REVIEW, None).unwrap();
    assert!(events.contains(&Event::SkillSaved { repo: REPO.into(), name: "review".into() }), "{events:?}");
    assert_eq!(f.repo.get(".claude/skills/review/SKILL.md").as_deref(), Some(REVIEW));
    assert_eq!(engine.skills(REPO).unwrap().len(), 1);
}

#[test]
fn creating_a_skill_never_overwrites_one_that_exists() {
    let (f, mut engine) = engine();
    f.repo.put(".claude/skills/review/SKILL.md", REVIEW);
    let why = save(&mut engine, "review", "---\nname: review\ndescription: other\n---\nx", None).unwrap_err();
    assert!(why.contains("already") && why.contains("Fix"), "{why}");
    assert_eq!(f.repo.get(".claude/skills/review/SKILL.md").as_deref(), Some(REVIEW));
}

#[test]
fn editing_is_refused_when_the_file_changed_underneath() {
    let (f, mut engine) = engine();
    f.repo.put(".claude/skills/review/SKILL.md", REVIEW);
    let edited = REVIEW.replace("Read the diff first.", "Read the tests first.");
    save(&mut engine, "review", &edited, Some(REVIEW)).unwrap();
    assert_eq!(f.repo.get(".claude/skills/review/SKILL.md").as_deref(), Some(edited.as_str()));
    let why = save(&mut engine, "review", "---\nname: review\ndescription: d\n---\nz", Some(REVIEW)).unwrap_err();
    assert!(why.contains("changed") && why.contains("Fix"), "{why}");
}

#[test]
fn a_skill_with_a_credential_or_no_content_is_refused_and_the_message_hides_the_secret() {
    let (f, mut engine) = engine();
    let secret = "sk-ant-api03-ABCDEFGHIJKLMNOPQRSTUVWX";
    let why = save(&mut engine, "bad", &format!("---\nname: bad\ndescription: d\n---\nkey = {secret}\n"), None).unwrap_err();
    assert!(why.contains("credential") && !why.contains(secret) && !why.contains("ABCDEFGH"), "{why}");
    assert!(f.repo.get(".claude/skills/bad/SKILL.md").is_none());
    assert!(save(&mut engine, "empty", "   \n", None).unwrap_err().contains("empty"));
    assert!(f.repo.get(".claude/skills/empty/SKILL.md").is_none());
}

#[test]
fn a_skill_name_cannot_leave_the_skills_folder() {
    let (_f, mut engine) = engine();
    for name in ["../x", "a/b", "", ".hidden", "Has Space"] {
        let why = save(&mut engine, name, REVIEW, None).unwrap_err();
        assert!(why.contains("Fix"), "{name}: {why}");
    }
}

#[test]
fn deleting_a_skill_removes_its_folder() {
    let (f, mut engine) = engine();
    f.repo.put(".claude/skills/review/SKILL.md", REVIEW);
    f.repo.put(".claude/skills/review/checklist.md", "- tests\n");
    let events = engine.dispatch(Command::DeleteSkill { repo: REPO.into(), name: "review".into(), even_if_used: false }).unwrap();
    assert!(events.contains(&Event::SkillDeleted { repo: REPO.into(), name: "review".into() }));
    assert!(f.repo.list_all().iter().all(|p| !p.starts_with(".claude/skills/review")));
}

#[test]
fn deleting_a_skill_a_phase_uses_is_refused_naming_the_phase_unless_confirmed() {
    let (f, mut engine) = engine();
    f.repo.put(".claude/skills/review/SKILL.md", REVIEW);
    f.repo.put(
        "blueprint.toml",
        "version = 1\ndefault = \"w\"\n[blueprints.w]\n[[blueprints.w.phases]]\nname = \"Build\"\nstep = \"agent\"\nskills = [\"review\"]\n",
    );
    let skills = engine.skills(REPO).unwrap();
    assert_eq!(skills[0].used_by, vec!["w / Build"]);
    let why = engine
        .dispatch(Command::DeleteSkill { repo: REPO.into(), name: "review".into(), even_if_used: false })
        .unwrap_err()
        .to_string();
    assert!(why.contains("Build") && why.contains("Fix"), "{why}");
    assert!(f.repo.get(".claude/skills/review/SKILL.md").is_some());
    engine.dispatch(Command::DeleteSkill { repo: REPO.into(), name: "review".into(), even_if_used: true }).unwrap();
    assert!(f.repo.get(".claude/skills/review/SKILL.md").is_none());
}

#[test]
fn the_folder_to_open_in_an_editor_is_the_skills_folder() {
    let (f, engine) = engine();
    f.repo.put(".claude/skills/review/SKILL.md", REVIEW);
    assert_eq!(engine.skill_folder(REPO, "review").unwrap(), "/repo/.claude/skills/review");
    assert!(engine.skill_folder(REPO, "nope").unwrap_err().to_string().contains("Fix"));
    assert!(engine.skill_folder(REPO, "../x").is_err());
}

#[test]
fn a_line_that_reads_a_value_from_the_environment_is_not_a_credential() {
    let (f, engine) = engine();
    f.repo.put(".claude/skills/env/SKILL.md", "---\nname: env\ndescription: d\n---\ntoken = process.env.X1234567890\npassword: os.getenv(PASS12345678)\n");
    let skills = engine.skills(REPO).unwrap();
    assert!(skills[0].problems.is_empty(), "{:?}", skills[0].problems);
}

#[test]
fn a_literal_secret_value_is_still_a_credential_and_never_repeated() {
    let (f, engine) = engine();
    let secret = "hunter2hunter2x9";
    f.repo.put(".claude/skills/lit/SKILL.md", &format!("---\nname: lit\ndescription: d\n---\ntoken = {secret}\n"));
    let all = engine.skills(REPO).unwrap()[0].problems.join(" | ");
    assert!(all.contains("credential") && !all.contains(secret) && !all.contains("hunter2"), "{all}");
}
