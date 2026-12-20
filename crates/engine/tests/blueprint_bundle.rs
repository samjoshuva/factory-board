//! Sharing a Blueprint as one bundle with its skills and Orchestrator instructions. The receiving
//! team reads every phase, command, skill and instruction first; nothing is written until they
//! accept, nothing is overwritten, commands stay unapproved, and a credential is refused.

use factory_board_engine::fakes::Fakes;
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
goal = "Write the first draft"
skills = ["tone"]

[[blueprints.writing.phases]]
name = "Sign off"
step = "approval"

[[blueprints.writing.phases]]
name = "Publish"
step = "deliver"
commands = ["./publish.sh draft.md"]
"#;

const TONE: &str = "---\nname: tone\ndescription: How we sound\n---\nShort sentences. No hype.\n";
const EXAMPLES: &str = "Good: We ship on Fridays.\n";
const INSTRUCTIONS: &str = "Draft first, then ask me before publishing.\n";

fn sender() -> (Fakes, Engine) {
    let fakes = Fakes::new();
    fakes.repo.put("factory.toml", "[repo]\nbase_branch = \"main\"\n");
    fakes.repo.put("blueprint.toml", BLUEPRINT);
    fakes.repo.put(".claude/skills/tone/SKILL.md", TONE);
    fakes.repo.put(".claude/skills/tone/examples.md", EXAMPLES);
    fakes.repo.put(".claude/orchestrator/writing.md", INSTRUCTIONS);
    let engine = Engine::new(fakes.ports(100)).unwrap();
    (fakes, engine)
}

fn receiver() -> (Fakes, Engine) {
    let fakes = Fakes::new();
    fakes.repo.put("factory.toml", "[repo]\nbase_branch = \"main\"\n");
    let engine = Engine::new(fakes.ports(100)).unwrap();
    (fakes, engine)
}

fn bundle() -> String {
    sender().1.export_blueprint(REPO, "writing").unwrap()
}

fn import(engine: &mut Engine, text: &str, name: Option<&str>) -> Result<(), String> {
    engine
        .dispatch(Command::ImportBlueprint { repo: REPO.into(), text: text.into(), name: name.map(Into::into), without_labels: false })
        .map(|_| ())
        .map_err(|e| e.to_string())
}

#[test]
fn an_export_is_one_text_file_holding_the_blueprint_its_skills_and_its_instructions() {
    let text = bundle();
    assert!(text.contains("[blueprints.writing]") && text.contains("Short sentences. No hype."), "{text}");
    assert!(text.contains("Good: We ship on Fridays.") && text.contains(INSTRUCTIONS.trim()), "{text}");
}

#[test]
fn the_preview_shows_every_phase_command_skill_and_instruction_and_writes_nothing() {
    let (fakes, rx) = receiver();
    let before = fakes.repo.list_all();
    let preview = rx.preview_blueprint_import(REPO, &bundle());
    assert!(preview.problems.is_empty(), "{:?}", preview.problems);
    assert_eq!(preview.phases[0].skills, vec!["tone"]);
    assert_eq!(preview.phases[0].goal.as_deref(), Some("Write the first draft"));
    assert_eq!(preview.phases[2].commands, vec!["./publish.sh draft.md"]);
    assert_eq!(preview.skills.len(), 1);
    let s = &preview.skills[0];
    assert_eq!((s.name.as_str(), s.description.as_str()), ("tone", "How we sound"));
    assert_eq!(s.content, TONE);
    assert_eq!(s.files.len(), 1);
    assert_eq!((s.files[0].name.as_str(), s.files[0].content.as_str()), ("examples.md", EXAMPLES));
    assert_eq!(preview.instructions.as_ref().unwrap().content, INSTRUCTIONS);
    assert_eq!(fakes.repo.list_all(), before);
}

#[test]
fn accepting_the_import_writes_the_skills_and_instructions_and_the_commands_wait() {
    let (fakes, mut rx) = receiver();
    import(&mut rx, &bundle(), None).unwrap();
    assert_eq!(fakes.repo.get(".claude/skills/tone/SKILL.md").as_deref(), Some(TONE));
    assert_eq!(fakes.repo.get(".claude/skills/tone/examples.md").as_deref(), Some(EXAMPLES));
    assert_eq!(fakes.repo.get(".claude/orchestrator/writing.md").as_deref(), Some(INSTRUCTIONS));
    assert!(fakes.repo.get("blueprint.toml").unwrap().contains("[blueprints.writing]"));
    let pending = rx.command_approvals(REPO);
    assert!(pending.iter().all(|p| p.commands.iter().all(|c| !c.approved)), "{pending:?}");
    assert!(!pending.is_empty());
}

#[test]
fn instructions_follow_the_name_the_blueprint_is_imported_under() {
    let (fakes, mut rx) = receiver();
    import(&mut rx, &bundle(), Some("essays")).unwrap();
    assert_eq!(fakes.repo.get(".claude/orchestrator/essays.md").as_deref(), Some(INSTRUCTIONS));
    assert_eq!(fakes.repo.get(".claude/orchestrator/writing.md"), None);
}

#[test]
fn a_skill_already_here_with_other_text_is_reported_and_nothing_is_written() {
    let (fakes, mut rx) = receiver();
    fakes.repo.put(".claude/skills/tone/SKILL.md", "---\nname: tone\ndescription: mine\n---\nMy own tone.\n");
    let before = fakes.repo.list_all();
    let preview = rx.preview_blueprint_import(REPO, &bundle());
    assert!(preview.skills[0].taken && !preview.skills[0].same);
    let why = import(&mut rx, &bundle(), None).unwrap_err();
    assert!(why.contains("tone") && why.contains("already") && why.contains("nothing was changed"), "{why}");
    assert_eq!(fakes.repo.list_all(), before);
    assert_eq!(fakes.repo.get(".claude/skills/tone/SKILL.md").unwrap(), "---\nname: tone\ndescription: mine\n---\nMy own tone.\n");
}

#[test]
fn a_skill_already_here_with_the_same_text_is_not_a_clash() {
    let (fakes, mut rx) = receiver();
    fakes.repo.put(".claude/skills/tone/SKILL.md", TONE);
    fakes.repo.put(".claude/skills/tone/examples.md", EXAMPLES);
    assert!(rx.preview_blueprint_import(REPO, &bundle()).skills[0].same);
    import(&mut rx, &bundle(), None).unwrap();
}

#[test]
fn instructions_already_here_are_reported_and_nothing_is_written() {
    let (fakes, mut rx) = receiver();
    fakes.repo.put(".claude/orchestrator/writing.md", "Mine.\n");
    let before = fakes.repo.list_all();
    assert!(rx.preview_blueprint_import(REPO, &bundle()).instructions.unwrap().taken);
    let why = import(&mut rx, &bundle(), None).unwrap_err();
    assert!(why.contains("instructions") && why.contains("already"), "{why}");
    assert_eq!(fakes.repo.list_all(), before);
    assert_eq!(fakes.repo.get(".claude/orchestrator/writing.md").as_deref(), Some("Mine.\n"));
}

#[test]
fn a_credential_in_any_file_is_refused_and_never_repeated() {
    let secret = "ghp_abcdefghijklmnopqrstuvwxyz0123456789";
    for (path, find, with) in [
        ("skills/tone/SKILL.md", "No hype.", format!("Use {secret} to log in.")),
        ("skills/tone/examples.md", "Good:", format!("token = {secret}\nGood:")),
        ("instructions.md", "Draft first", format!("{secret}\nDraft first")),
        ("blueprint.toml", "./publish.sh", format!("./publish.sh {secret} #")),
    ] {
        let text = bundle().replace(find, &with);
        assert!(text.contains(secret), "{path}");
        let (fakes, mut rx) = receiver();
        let before = fakes.repo.list_all();
        let preview = rx.preview_blueprint_import(REPO, &text);
        let shown = format!("{preview:?}");
        assert!(preview.problems.iter().any(|p| p.contains("credential") && p.contains(path)), "{path}: {:?}", preview.problems);
        let why = import(&mut rx, &text, None).unwrap_err();
        assert!(why.contains("credential"), "{path}: {why}");
        assert!(!why.contains(secret) && !preview.problems.join("").contains(secret), "{path}");
        assert!(!shown.contains(secret), "{path}: the preview repeated it");
        assert_eq!(fakes.repo.list_all(), before, "{path}");
    }
}

#[test]
fn a_plain_blueprint_file_shared_the_old_way_still_imports() {
    let (_f, mut rx) = receiver();
    import(&mut rx, BLUEPRINT.replace("skills = [\"tone\"]\n", "").as_str(), None).unwrap();
    assert!(rx.blueprint_outline(REPO).blueprints.iter().any(|w| w.name == "writing"));
}

#[test]
fn a_bundle_that_is_damaged_is_refused_with_why() {
    let (fakes, mut rx) = receiver();
    let before = fakes.repo.list_all();
    for bad in [
        bundle().replace("=== file: blueprint.toml ===", "=== file: other.txt ==="),
        bundle().replace("=== file: skills/tone/SKILL.md ===", "=== file: skills/../../x/SKILL.md ==="),
        bundle().replace("=== file: instructions.md ===", "=== file: skills/tone/SKILL.md ==="),
    ] {
        let why = import(&mut rx, &bad, None).unwrap_err();
        assert!(why.contains("Fix"), "{why}");
    }
    assert_eq!(fakes.repo.list_all(), before);
}

#[test]
fn a_skill_without_a_name_or_description_is_reported_on_that_skill_and_still_imports() {
    let nameless = "---\ndescription: How we sound\n---\nShort sentences.\n";
    let undescribed = "---\nname: tone\n---\nShort sentences.\n";
    for (text, word) in [(nameless, "name"), (undescribed, "description")] {
        let bad = bundle().replace(TONE, text);
        let (fakes, mut rx) = receiver();
        let preview = rx.preview_blueprint_import(REPO, &bad);
        // Reported on the skill so the person sees it before accepting, as a save does.
        assert!(preview.skills[0].problems.iter().any(|p| p.contains(word)), "{word}: {:?}", preview.skills[0].problems);
        assert!(preview.problems.is_empty(), "does not block, like a save: {:?}", preview.problems);
        import(&mut rx, &bad, None).unwrap();
        // And it is still listed with the problem after it is added.
        let skill = rx.skills(REPO).unwrap().into_iter().find(|s| s.name == "tone").unwrap();
        assert!(skill.problems.iter().any(|p| p.contains(word)), "{word}: {:?}", skill.problems);
        assert!(fakes.repo.get(".claude/skills/tone/SKILL.md").is_some());
    }
}
