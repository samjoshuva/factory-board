//! A Bundle that carries a whole Factory: Start imports one, everything in it is shown before
//! anything is added, yours is never replaced, a Blueprint-only Bundle still imports, and a
//! Factory exports as one Bundle that imports back. Through `Factories::dispatch` and its read
//! accessors, with the fakes.

use factory_board_engine::fakes::Fakes;
use factory_board_engine::{
    DraftCodebase, DraftHome, DraftStart, DraftStep, DraftView, Factories, FactoryCommand, FactoryEvent, SourceChoice,
};

const HOME: &str = "/home/issues";
const CODE: &str = "/code/app";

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
const FACTORY: &str = "name = \"Essay factory\"\ndescription = \"Writes and publishes essays.\"\n\n[source]\nkind = \"none\"\n\n[[codebase]]\nname = \"site\"\nrepo = \"acme/site\"\nowns = \"The website and its posts\"\n";

fn bundle_text(with_factory: bool) -> String {
    let mut out = String::from("# factory-board blueprint bundle 1\n");
    let mut file = |path: &str, body: &str| out.push_str(&format!("=== file: {path} ===\n{body}"));
    file("blueprint.toml", BLUEPRINT);
    file("skills/tone/SKILL.md", TONE);
    file("skills/tone/examples.md", EXAMPLES);
    file("instructions.md", INSTRUCTIONS);
    if with_factory {
        file("factory.toml", FACTORY);
    }
    out
}

fn factories(fakes: &Fakes) -> Factories {
    Factories::new(fakes.ports(5_000), fakes.factory_store.clone()).unwrap()
}

fn say(f: &mut Factories, c: FactoryCommand) -> Vec<FactoryEvent> {
    f.dispatch(c).unwrap_or_else(|e| panic!("{e}"))
}

fn view(f: &Factories) -> DraftView {
    f.draft_view().unwrap().expect("a draft")
}

fn import(f: &mut Factories, text: String) {
    say(f, FactoryCommand::StartDraft { start: DraftStart::Bundle { text } });
}

/// What the person still enters after an import: where it lives, and a folder per Codebase.
fn finish(f: &mut Factories) {
    say(f, FactoryCommand::SetDraftHome { home: DraftHome::Local { folder: HOME.into() } });
    let owns = view(f).draft.codebases[0].owns.clone();
    say(f, FactoryCommand::SetDraftCodebases { codebases: vec![DraftCodebase { name: "site".into(), folder: CODE.into(), repo: None, owns }] });
}

#[test]
fn importing_a_factory_bundle_fills_the_draft() {
    let fakes = Fakes::new();
    let mut f = factories(&fakes);
    import(&mut f, bundle_text(true));
    let v = view(&f);
    assert_eq!(v.draft.name, "Essay factory");
    assert_eq!(v.draft.description, "Writes and publishes essays.");
    assert_eq!(v.draft.source, Some(SourceChoice::None));
    assert_eq!(v.draft.codebases.len(), 1);
    assert_eq!(v.draft.codebases[0].name, "site");
    assert_eq!(v.draft.codebases[0].owns, "The website and its posts");
    // The Blueprint came with it; the Factory step waits for a folder, which is this machine's.
    assert!(v.done.contains(&DraftStep::Blueprint) && v.done.contains(&DraftStep::Source));
    assert!(!v.done.contains(&DraftStep::Factory));
    assert!(fakes.repo.list_all().is_empty(), "nothing is written by an import");
}

#[test]
fn every_phase_command_skill_and_instruction_is_shown_before_anything_is_added() {
    let fakes = Fakes::new();
    let mut f = factories(&fakes);

    // Before a draft exists: read the file, write nothing.
    let seen = f.preview_bundle(&bundle_text(true));
    assert!(seen.blueprint.problems.is_empty(), "{:?}", seen.blueprint.problems);
    assert_eq!(seen.factory.as_ref().unwrap().name, "Essay factory");
    assert_eq!(seen.factory.as_ref().unwrap().codebases[0].repo.as_deref(), Some("acme/site"));
    let phases: Vec<&str> = seen.blueprint.phases.iter().map(|p| p.phase.as_str()).collect();
    assert_eq!(phases, ["Draft", "Sign off", "Publish"]);
    assert_eq!(seen.blueprint.phases[2].commands, ["./publish.sh draft.md"]);
    assert_eq!(seen.blueprint.skills[0].name, "tone");
    assert_eq!(seen.blueprint.skills[0].content, TONE);
    assert_eq!(seen.blueprint.skills[0].files[0].content, EXAMPLES);
    assert_eq!(seen.blueprint.instructions.as_ref().unwrap().content, INSTRUCTIONS);
    assert!(fakes.repo.list_all().is_empty());

    // And in the draft, down to the review.
    import(&mut f, bundle_text(true));
    finish(&mut f);
    let v = view(&f);
    assert_eq!(v.import.as_ref().unwrap().blueprint.phases.len(), 3);
    let way = v.way.expect("the commands are read from the drafted files");
    let commands: Vec<&str> = way.commands.iter().flat_map(|p| &p.commands).map(|c| c.command.as_str()).collect();
    assert_eq!(commands, ["./publish.sh draft.md"]);
    assert!(way.commands.iter().flat_map(|p| &p.commands).all(|c| !c.approved));
    let paths: Vec<(&str, &str)> = v.files.iter().map(|x| (x.folder.as_str(), x.path.as_str())).collect();
    assert!(paths.contains(&(HOME, ".factory/blueprint.toml")), "{paths:?}");
    assert!(paths.contains(&(HOME, ".factory/orchestrator/writing.md")), "{paths:?}");
    assert!(paths.contains(&(CODE, ".claude/skills/tone/SKILL.md")), "{paths:?}");
    assert!(paths.contains(&(CODE, ".claude/skills/tone/examples.md")), "{paths:?}");
    let factory_file = &v.files.iter().find(|x| x.path == ".factory/factory.toml").unwrap().text;
    assert!(factory_file.contains("acme/site"), "the repo it came from is kept: {factory_file}");
    assert!(fakes.repo.list_all().is_empty());
}

#[test]
fn create_writes_what_was_shown_and_the_factory_is_the_one_in_the_bundle() {
    let fakes = Fakes::new();
    let mut f = factories(&fakes);
    import(&mut f, bundle_text(true));
    finish(&mut f);
    say(&mut f, FactoryCommand::ReviewDraft);
    say(&mut f, FactoryCommand::CreateFactory);
    assert_eq!(fakes.repo.get(".factory/blueprint.toml").unwrap().trim(), BLUEPRINT.trim());
    assert_eq!(fakes.repo.get(".factory/orchestrator/writing.md").as_deref(), Some(INSTRUCTIONS));
    assert_eq!(fakes.repo.get(".claude/skills/tone/SKILL.md").as_deref(), Some(TONE));
    let made = &f.list()[0];
    assert_eq!(made.name, "Essay factory");
    assert_eq!(made.codebases[0].owns, "The website and its posts");
}

#[test]
fn a_blueprint_only_bundle_still_imports() {
    let fakes = Fakes::new();
    let mut f = factories(&fakes);
    let text = bundle_text(false);
    assert!(f.preview_bundle(&text).factory.is_none());
    import(&mut f, text);
    let v = view(&f);
    assert!(v.draft.name.is_empty() && v.draft.codebases.is_empty());
    assert!(v.done.contains(&DraftStep::Blueprint));
    say(&mut f, FactoryCommand::SetDraftHome { home: DraftHome::Local { folder: HOME.into() } });
    say(&mut f, FactoryCommand::SetDraftFactory { name: "Essays".into(), description: String::new() });
    say(&mut f, FactoryCommand::SetDraftCodebases { codebases: vec![DraftCodebase { name: "site".into(), folder: CODE.into(), repo: None, owns: String::new() }] });
    say(&mut f, FactoryCommand::ChooseDraftSource { source: SourceChoice::None });
    say(&mut f, FactoryCommand::ReviewDraft);
    say(&mut f, FactoryCommand::CreateFactory);
    assert_eq!(fakes.repo.get(".factory/blueprint.toml").unwrap().trim(), BLUEPRINT.trim());

    // A plain Blueprint file, shared the old way, is a Blueprint-only Bundle too.
    let mut again = factories(&Fakes::new());
    import(&mut again, BLUEPRINT.to_string());
    assert!(view(&again).done.contains(&DraftStep::Blueprint));
}

#[test]
fn a_bundle_that_cannot_be_added_starts_nothing() {
    let fakes = Fakes::new();
    let mut f = factories(&fakes);
    let bad = bundle_text(true).replace("Short sentences.", "api_key = \"sk-abcdefghijklmnopqrstuvwxyz0123456789\"");
    let why = f.dispatch(FactoryCommand::StartDraft { start: DraftStart::Bundle { text: bad } }).expect_err("refused").to_string();
    assert!(!why.contains("sk-abcdef"), "a credential is never repeated: {why}");
    assert!(f.draft_view().unwrap().is_none());
    let why = f.dispatch(FactoryCommand::StartDraft { start: DraftStart::Bundle { text: "not a blueprint {".into() } }).expect_err("refused").to_string();
    assert!(why.contains("Fix"), "{why}");
}

#[test]
fn skills_and_instructions_that_are_already_there_are_never_replaced() {
    let fakes = Fakes::new();
    fakes.repo.put(".claude/skills/tone/SKILL.md", "---\nname: tone\ndescription: Mine\n---\nMy tone.\n");
    fakes.repo.put(".factory/orchestrator/writing.md", "My own instructions.\n");
    let mut f = factories(&fakes);
    import(&mut f, bundle_text(true));
    finish(&mut f);

    let v = view(&f);
    let skill = &v.import.as_ref().unwrap().blueprint.skills[0];
    assert!(skill.taken, "the review says a skill of this name is already here");
    assert!(v.import.as_ref().unwrap().blueprint.instructions.as_ref().unwrap().taken);
    assert!(v.notes.iter().any(|n| n.contains("tone") && n.contains("kept")), "{:?}", v.notes);
    assert!(v.notes.iter().any(|n| n.contains("instructions") && n.contains("kept")), "{:?}", v.notes);
    let paths: Vec<&str> = v.files.iter().map(|x| x.path.as_str()).collect();
    assert!(!paths.iter().any(|p| p.starts_with(".claude/skills/tone") || p.ends_with("orchestrator/writing.md")), "{paths:?}");

    say(&mut f, FactoryCommand::ReviewDraft);
    say(&mut f, FactoryCommand::CreateFactory);
    assert_eq!(fakes.repo.get(".claude/skills/tone/SKILL.md").unwrap(), "---\nname: tone\ndescription: Mine\n---\nMy tone.\n");
    assert_eq!(fakes.repo.get(".factory/orchestrator/writing.md").as_deref(), Some("My own instructions.\n"));
    // Not even a supporting file of the skill is added beside yours.
    assert!(fakes.repo.get(".claude/skills/tone/examples.md").is_none());
}

#[test]
fn an_import_does_not_lay_a_blueprint_over_one_that_is_there() {
    let fakes = Fakes::new();
    fakes.repo.put(".factory/blueprint.toml", "mine\n");
    let mut f = factories(&fakes);
    import(&mut f, bundle_text(true));
    finish(&mut f);
    assert!(view(&f).problems.iter().any(|p| p.contains("already holds a Blueprint")), "{:?}", view(&f).problems);
    assert!(f.dispatch(FactoryCommand::ReviewDraft).is_err());
    assert_eq!(fakes.repo.get(".factory/blueprint.toml").as_deref(), Some("mine\n"));
}

#[test]
fn choosing_a_template_instead_leaves_the_bundles_blueprint_behind() {
    let fakes = Fakes::new();
    let mut f = factories(&fakes);
    import(&mut f, bundle_text(true));
    say(&mut f, FactoryCommand::ChooseDraftTemplate { template: "software".into() });
    let v = view(&f);
    assert!(v.draft.bundle.is_none() && v.import.is_none());
    assert_eq!(v.draft.name, "Essay factory", "the Factory part of the import stays");
}

#[test]
fn the_draft_with_an_import_survives_a_reload() {
    let fakes = Fakes::new();
    let mut f = factories(&fakes);
    import(&mut f, bundle_text(true));
    drop(f);
    let again = factories(&fakes);
    assert_eq!(view(&again).draft.name, "Essay factory");
    assert_eq!(view(&again).import.as_ref().unwrap().blueprint.skills.len(), 1);
}

#[test]
fn a_factory_exports_as_one_bundle_that_imports_back_to_the_same_factory() {
    let fakes = Fakes::new();
    let mut f = factories(&fakes);
    import(&mut f, bundle_text(true));
    finish(&mut f);
    say(&mut f, FactoryCommand::ReviewDraft);
    say(&mut f, FactoryCommand::CreateFactory);

    let text = f.export_factory().unwrap_or_else(|e| panic!("{e}"));
    assert!(text.starts_with("# factory-board blueprint bundle 1"), "{text}");
    assert!(text.contains("=== file: factory.toml ===") && text.contains("=== file: skills/tone/SKILL.md ===") && text.contains("=== file: instructions.md ==="));
    assert!(!text.contains(CODE) && !text.contains(HOME), "folders are this machine's and are not shared");

    // Into a fresh machine: the same Factory comes back.
    let other = Fakes::new();
    let mut g = factories(&other);
    import(&mut g, text.clone());
    let v = view(&g);
    assert_eq!(v.draft.name, "Essay factory");
    assert_eq!(v.draft.description, "Writes and publishes essays.");
    assert_eq!(v.draft.source, Some(SourceChoice::None));
    assert_eq!(v.draft.codebases.len(), 1);
    assert_eq!((v.draft.codebases[0].name.as_str(), v.draft.codebases[0].owns.as_str()), ("site", "The website and its posts"));
    let theirs = v.import.unwrap();
    assert_eq!(theirs.factory.unwrap().codebases[0].repo.as_deref(), Some("acme/site"));
    assert_eq!(theirs.blueprint.phases.iter().map(|p| p.phase.as_str()).collect::<Vec<_>>(), ["Draft", "Sign off", "Publish"]);
    assert_eq!(theirs.blueprint.skills[0].content, TONE);
    assert_eq!(theirs.blueprint.skills[0].files[0].content, EXAMPLES);
    assert_eq!(theirs.blueprint.instructions.unwrap().content, INSTRUCTIONS);

    // Created there, then exported again: the same file.
    finish(&mut g);
    say(&mut g, FactoryCommand::ReviewDraft);
    say(&mut g, FactoryCommand::CreateFactory);
    assert_eq!(g.export_factory().unwrap(), text);
}

#[test]
fn a_factory_with_no_codebase_cannot_be_exported() {
    let fakes = Fakes::new();
    let f = factories(&fakes);
    assert!(f.export_factory().unwrap_err().to_string().contains("Fix:"));
}
