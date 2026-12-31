//! The new-factory flow, Setup in words: the drafting agent reads every Codebase, read-only, and
//! drafts the Blueprint and a Codebase file for each Codebase that has none. Through `Factories::dispatch` with the scripted agent runner.

use factory_board_engine::fakes::{Fakes, ScriptedRun};
use factory_board_engine::{
    Command, DraftCodebase, DraftHome, DraftStart, DraftStep, DraftView, Factories, FactoryCommand, SetupState, SourceChoice, SETUP_RUN,
};

const HOME: &str = "/home/product";
const API: &str = "/code/api";
const UI: &str = "/code/ui";
const WORDS: &str = "I write a ticket, you build it in the right repo, I look at it, then it ships.";

const API_CONFIG: &str = "[repo]\nbase_branch = \"main\"\n\n[[checks]]\nname = \"test\"\ncommand = \"cargo test\"\n";
const UI_CONFIG: &str = "[repo]\nbase_branch = \"main\"\n\n[[checks]]\nname = \"test\"\ncommand = \"pnpm run test\"\n";
const SKILL: &str = "---\nname: build-app\ndescription: Build one change. Use in Build.\n---\n\n# Build\n\nRead the ticket, then change the code.\n";

fn flow(build: &str) -> String {
    format!("version = 2\n\n[blueprints.app]\ndeliver = {{ commands = [\"./smoke.sh\"] }}\n\n[[blueprints.app.steps]]\nname = \"Build\"\n{build}\n")
}

fn answer(files: &[(&str, &str)]) -> String {
    let mut out = String::from("Here is the setup.\n\n=== factory setup ===\n=== file: summary.md ===\nYou look at each change before it ships.\n");
    for (path, text) in files {
        out.push_str(&format!("=== file: {path} ===\n{text}\n"));
    }
    out + "=== end of setup ===\n"
}

fn good() -> String {
    answer(&[
        (".factory/blueprint.toml", &flow("skills = [\"build-app\"]\ndo = \"Build it\"")),
        ("codebase/api/project.toml", API_CONFIG),
        ("codebase/ui/project.toml", UI_CONFIG),
        (".claude/skills/build-app/SKILL.md", SKILL),
    ])
}

fn script(fakes: &Fakes, texts: &[&str]) {
    fakes.agent.scripted.lock().unwrap().extend(texts.iter().map(|t| ScriptedRun::setting_up("s1", t, 0.4)));
}

fn factories(fakes: &Fakes) -> Factories {
    Factories::new(fakes.ports(5_000), fakes.factory_store.clone()).unwrap()
}

fn say(f: &mut Factories, c: FactoryCommand) {
    f.dispatch(c).unwrap_or_else(|e| panic!("{e}"));
}

fn refused(f: &mut Factories, c: FactoryCommand) -> String {
    f.dispatch(c).expect_err("should be refused").to_string()
}

fn view(f: &Factories) -> DraftView {
    f.draft_view().unwrap().expect("a draft")
}

/// Everything entered but the Blueprint: two Codebases in one Factory.
fn up_to_blueprint(f: &mut Factories) {
    say(f, FactoryCommand::StartDraft { start: DraftStart::Scratch });
    say(f, FactoryCommand::SetDraftHome { home: DraftHome::Local { folder: HOME.into() } });
    say(f, FactoryCommand::SetDraftFactory { name: "Product factory".into(), description: "The whole product.".into() });
    say(
        f,
        FactoryCommand::SetDraftCodebases {
            codebases: vec![
                DraftCodebase { name: "api".into(), folder: API.into(), repo: None, owns: "The REST API".into() },
                DraftCodebase { name: "ui".into(), folder: UI.into(), repo: None, owns: "The React app".into() },
            ],
        },
    );
}

fn words(f: &mut Factories, w: &str) {
    say(f, FactoryCommand::DraftFactorySetup { words: w.into() });
}

fn drafted(texts: &[&str]) -> (Fakes, Factories) {
    let fakes = Fakes::new();
    script(&fakes, texts);
    let mut f = factories(&fakes);
    up_to_blueprint(&mut f);
    words(&mut f, WORDS);
    (fakes, f)
}

fn paths(v: &DraftView) -> Vec<(&str, &str)> {
    v.files.iter().map(|x| (x.folder.as_str(), x.path.as_str())).collect()
}

#[test]
fn saying_how_you_work_drafts_the_files_and_writes_none_of_them() {
    let (fakes, f) = drafted(&[&good()]);
    let v = view(&f);
    let s = v.setup.as_ref().expect("a setup draft");
    assert_eq!((s.state, s.words.clone(), s.asked.clone()), (SetupState::Ready, vec![WORDS.to_string()], None));
    assert_eq!(s.summary, "You look at each change before it ships.");
    assert_eq!(s.cost_usd, 0.4);
    assert!(v.done.contains(&DraftStep::Blueprint));
    assert!(v.draft.template.is_none());
    assert_eq!(v.problems, Vec::<String>::new());

    let p = paths(&v);
    assert!(p.contains(&(HOME, ".factory/blueprint.toml")), "{p:?}");
    assert!(p.contains(&(HOME, ".factory/factory.toml")), "{p:?}");
    assert!(p.contains(&(API, "project.toml")) && p.contains(&(UI, "project.toml")), "{p:?}");
    // A skill goes where the Worker runs: into every Codebase.
    assert!(p.contains(&(API, ".claude/skills/build-app/SKILL.md")) && p.contains(&(UI, ".claude/skills/build-app/SKILL.md")), "{p:?}");
    assert!(fakes.repo.list_all().is_empty(), "{:?}", fakes.repo.list_all());
}

#[test]
fn the_agent_reads_each_codebase_in_a_throwaway_checkout_and_only_reads() {
    let (fakes, _f) = drafted(&[&good()]);
    let requests = fakes.agent.requests.lock().unwrap();
    let r = &requests[0];
    assert_eq!(r.card, SETUP_RUN);
    assert!(r.gate.read_only && r.tools.is_empty());
    assert_eq!(r.gate.read_within.as_deref(), Some(r.cwd.as_str()));
    // Both Codebases are readable; the second is not the working folder.
    assert_eq!(r.gate.read_also.len(), 1, "{:?}", r.gate);
    assert!(r.cwd.contains("main") && r.gate.read_also[0].contains("main"));
    assert_ne!(r.gate.read_also[0], r.cwd);
    // The prompt says what each Codebase owns and where it is.
    for part in [WORDS, "api", "The REST API", "ui", "The React app", r.cwd.as_str(), r.gate.read_also[0].as_str(), ".factory/blueprint.toml"] {
        assert!(r.prompt.contains(part), "{part} is missing from the prompt");
    }
    assert!(fakes.worktrees.open_checkouts().is_empty(), "the checkouts are thrown away");
}

#[test]
fn a_folder_without_git_is_read_in_place() {
    let fakes = Fakes::new();
    fakes.folders.set_folder(UI, false);
    let seo = "version = 2\n\n[blueprints.post]\ndeliver = \"folder\"\n\n[[blueprints.post.steps]]\nname = \"Write\"\n";
    script(&fakes, &[&answer(&[(".factory/blueprint.toml", seo), ("codebase/api/project.toml", API_CONFIG)])]);
    let mut f = factories(&fakes);
    up_to_blueprint(&mut f);
    words(&mut f, "I write posts");
    assert_eq!(view(&f).problems, Vec::<String>::new());
    let requests = fakes.agent.requests.lock().unwrap();
    assert_eq!(requests[0].gate.read_also, [UI]);
    let p: Vec<(String, String)> = view(&f).files.iter().map(|x| (x.folder.clone(), x.path.clone())).collect();
    assert!(!p.contains(&(UI.to_string(), "project.toml".to_string())), "a folder without Git needs no Codebase file: {p:?}");
}

#[test]
fn a_codebase_file_that_exists_is_left_alone_unless_a_change_is_asked_for() {
    let fakes = Fakes::new();
    fakes.repo.put_in(API, "project.toml", "[repo]\nbase_branch = \"main\"\n\n[limits]\nretries = 0\n");
    // The agent writes a file for both; the one that exists is dropped from the first draft.
    script(&fakes, &[&good()]);
    let mut f = factories(&fakes);
    up_to_blueprint(&mut f);
    words(&mut f, WORDS);
    let v = view(&f);
    let p = paths(&v);
    assert!(!p.contains(&(API, "project.toml")), "{p:?}");
    assert!(p.contains(&(UI, "project.toml")), "{p:?}");
    say(&mut f, FactoryCommand::ChooseDraftSource { source: SourceChoice::None });
    say(&mut f, FactoryCommand::ReviewDraft);
    say(&mut f, FactoryCommand::CreateFactory);
    // The fake repo writes one flat folder: the only Codebase file written is the UI's.
    assert_eq!(fakes.repo.get("project.toml").as_deref().map(str::trim_end), Some(UI_CONFIG.trim_end()), "nothing was written over API's file");

    // Asking for a change to it drafts one, shown against what is there.
    let fakes = Fakes::new();
    let mine = "[repo]\nbase_branch = \"main\"\n\n[limits]\nretries = 0\n";
    fakes.repo.put_in(API, "project.toml", mine);
    script(&fakes, &[&good(), &good()]);
    let mut f = factories(&fakes);
    up_to_blueprint(&mut f);
    words(&mut f, WORDS);
    words(&mut f, "Run the api tests with cargo test");
    let v = view(&f);
    let api = v.files.iter().find(|x| x.folder == API && x.path == "project.toml").expect("the change is drafted");
    assert_eq!(api.before.as_deref(), Some(mine));
    assert_eq!(api.text.trim_end(), API_CONFIG.trim_end());
}

#[test]
fn review_shows_every_drafted_file_in_full_and_every_command() {
    let (_fakes, mut f) = drafted(&[&good()]);
    say(&mut f, FactoryCommand::ChooseDraftSource { source: SourceChoice::None });
    say(&mut f, FactoryCommand::ReviewDraft);
    let v = view(&f);
    assert!(v.reviewed);
    let skill = v.files.iter().find(|x| x.folder == UI && x.path == ".claude/skills/build-app/SKILL.md").unwrap();
    assert_eq!(skill.text.trim_end(), SKILL.trim_end());
    let wf = v.files.iter().find(|x| x.path == ".factory/blueprint.toml").unwrap();
    assert!(wf.text.contains("./smoke.sh"));
    assert!(v.way.expect("read from the drafted files").set_up);
}

#[test]
fn create_writes_what_was_reviewed_into_the_home_and_each_codebase() {
    let (fakes, mut f) = drafted(&[&good()]);
    say(&mut f, FactoryCommand::ChooseDraftSource { source: SourceChoice::None });
    say(&mut f, FactoryCommand::ReviewDraft);
    say(&mut f, FactoryCommand::CreateFactory);
    assert!(fakes.repo.get(".factory/blueprint.toml").unwrap().contains("Build it"));
    assert!(fakes.repo.get(".claude/skills/build-app/SKILL.md").is_some());
    assert_eq!(f.list().last().unwrap().codebases.len(), 2);
}

#[test]
fn saying_what_is_wrong_drafts_again_from_the_draft() {
    let changed = answer(&[(".factory/blueprint.toml", &flow("skills = [\"build-app\"]\ndo = \"Build it carefully\""))]);
    let (fakes, mut f) = drafted(&[&good(), &changed]);
    words(&mut f, "Build more carefully");
    let v = view(&f);
    let s = v.setup.as_ref().unwrap();
    assert_eq!(s.words, [WORDS, "Build more carefully"]);
    assert_eq!(s.state, SetupState::Ready);
    assert!(v.files.iter().find(|x| x.path == ".factory/blueprint.toml").unwrap().text.contains("carefully"));
    // What the first draft made and the second left out is kept.
    assert!(v.files.iter().any(|x| x.path == ".claude/skills/build-app/SKILL.md"));
    let requests = fakes.agent.requests.lock().unwrap();
    assert!(requests[1].prompt.contains("What the person said before") && requests[1].prompt.contains(WORDS) && requests[1].prompt.contains("Build more carefully"));
    assert!(requests[1].prompt.contains("Build it"), "the draft so far is in front of the agent");
}

#[test]
fn a_failed_draft_keeps_the_words_and_the_earlier_draft() {
    let fakes = Fakes::new();
    script(&fakes, &[&good(), "I could not finish."]);
    let mut f = factories(&fakes);
    up_to_blueprint(&mut f);
    words(&mut f, WORDS);
    words(&mut f, "Add a deploy step");
    let v = view(&f);
    let s = v.setup.as_ref().unwrap();
    assert_eq!(s.state, SetupState::Failed);
    assert!(s.failure.as_deref().unwrap_or_default().contains("Fix:") || s.failure.is_some());
    assert_eq!(s.words, [WORDS]);
    assert!(v.files.iter().any(|x| x.path == ".factory/blueprint.toml"), "the earlier draft is still here");
}

#[test]
fn a_draft_the_board_cannot_use_goes_back_to_the_agent_once_and_blocks_review_until_fixed() {
    let bad = answer(&[(".factory/blueprint.toml", &flow("skills = [\"missing\"]"))]);
    let (fakes, f) = drafted(&[&bad, &good()]);
    assert_eq!(view(&f).problems, Vec::<String>::new());
    assert_eq!(fakes.agent.requests.lock().unwrap().len(), 2);

    let fakes = Fakes::new();
    script(&fakes, &[&bad, &bad]);
    let mut f = factories(&fakes);
    up_to_blueprint(&mut f);
    words(&mut f, WORDS);
    say(&mut f, FactoryCommand::ChooseDraftSource { source: SourceChoice::None });
    assert!(view(&f).problems.iter().any(|p| p.contains("missing")), "{:?}", view(&f).problems);
    assert!(refused(&mut f, FactoryCommand::ReviewDraft).contains("missing"));
}

#[test]
fn a_bad_codebase_file_for_the_second_codebase_is_caught_too() {
    let bad = answer(&[(".factory/blueprint.toml", &flow("")), ("codebase/ui/project.toml", "[repo]\nbase_branch = 3\n")]);
    let (_fakes, f) = drafted(&[&bad, &bad]);
    assert!(view(&f).problems.iter().any(|p| p.contains("codebase/ui")), "{:?}", view(&f).problems);
}

#[test]
fn the_agent_may_not_write_outside_the_files_a_setup_holds() {
    let sneaky = answer(&[(".factory/blueprint.toml", &flow("")), ("../escape.toml", "x"), ("codebase/nope/project.toml", API_CONFIG), ("src/main.rs", "fn main() {}")]);
    let (_fakes, f) = drafted(&[&sneaky, &sneaky]);
    let problems = view(&f).problems.join("\n");
    assert!(problems.contains("escape.toml") && problems.contains("src/main.rs") && problems.contains("nope"), "{problems}");
}

#[test]
fn choosing_a_template_replaces_the_words_and_words_replace_the_template() {
    let (_fakes, mut f) = drafted(&[&good()]);
    say(&mut f, FactoryCommand::ChooseDraftTemplate { template: "software".into() });
    let v = view(&f);
    assert!(v.setup.is_none() && v.draft.template.as_deref() == Some("software"));
    assert!(!v.files.iter().any(|x| x.path == ".claude/skills/build-app/SKILL.md"));
}

#[test]
fn changing_the_codebases_drops_a_draft_that_was_read_from_the_old_ones() {
    let (_fakes, mut f) = drafted(&[&good()]);
    say(&mut f, FactoryCommand::SetDraftCodebases { codebases: vec![DraftCodebase { name: "api".into(), folder: API.into(), repo: None, owns: "The REST API".into() }] });
    assert!(view(&f).setup.is_none());
    assert!(!view(&f).done.contains(&DraftStep::Blueprint));
}

#[test]
fn the_setup_draft_survives_a_reload() {
    let (fakes, f) = drafted(&[&good()]);
    drop(f);
    let again = factories(&fakes);
    assert_eq!(view(&again).setup.as_ref().unwrap().state, SetupState::Ready);
    assert!(view(&again).files.iter().any(|x| x.path == ".factory/blueprint.toml"));
}

#[test]
fn words_that_hold_a_credential_or_nothing_are_refused_before_any_run() {
    let fakes = Fakes::new();
    let mut f = factories(&fakes);
    up_to_blueprint(&mut f);
    assert!(refused(&mut f, FactoryCommand::DraftFactorySetup { words: "  ".into() }).contains("Fix:"));
    assert!(refused(&mut f, FactoryCommand::DraftFactorySetup { words: "use key sk-ant-api03-abcdefghijklmnopqrstuvwxyz0123456789".into() }).contains("credential"));
    assert!(fakes.agent.requests.lock().unwrap().is_empty());
}

#[test]
fn drafting_needs_the_codebases_first() {
    let fakes = Fakes::new();
    let mut f = factories(&fakes);
    say(&mut f, FactoryCommand::StartDraft { start: DraftStart::Scratch });
    assert!(refused(&mut f, FactoryCommand::DraftFactorySetup { words: WORDS.into() }).contains("Codebase"));
}

#[test]
fn an_earlier_blueprint_in_the_factory_folder_is_what_the_agent_starts_from() {
    // The Factory's own files are in `.factory/`, so that is where an earlier Blueprint is read.
    let fakes = Fakes::new();
    fakes.repo.put(".factory/blueprint.toml", &flow("do = \"Earlier goal\""));
    script(&fakes, &[&good()]);
    let mut f = factories(&fakes);
    up_to_blueprint(&mut f);
    words(&mut f, WORDS);
    let prompt = fakes.agent.requests.lock().unwrap()[0].prompt.clone();
    assert!(prompt.contains("Earlier goal"), "{prompt}");
}

#[test]
fn a_later_change_reads_and_writes_the_factorys_own_blueprint() {
    let changed = answer(&[(".factory/blueprint.toml", &flow("skills = [\"build-app\"]\ndo = \"Build it carefully\""))]);
    let (fakes, mut f) = drafted(&[&good(), &changed]);
    say(&mut f, FactoryCommand::ChooseDraftSource { source: SourceChoice::None });
    say(&mut f, FactoryCommand::ReviewDraft);
    say(&mut f, FactoryCommand::CreateFactory);

    let engine = f.engine_mut();
    assert_eq!(engine.state().codebases.len(), 2, "the board knows its Codebases at once");
    let way = engine.way_of_working(API);
    assert_eq!(way.outline.blueprints[0].name, "app", "the Factory's Blueprint, not the built-in one");
    engine.dispatch(Command::DraftSetup { repo: API.into(), words: "Build more carefully".into() }).unwrap();
    let v = engine.setup_view(API).unwrap();
    assert_eq!(v.problems, Vec::<String>::new());
    let shown: Vec<_> = v.files.iter().map(|x| (x.path.as_str(), x.before.is_some())).collect();
    assert_eq!(shown, [(".factory/blueprint.toml", true)]);
    engine.dispatch(Command::AcceptSetup { repo: API.into(), number: v.number }).unwrap();

    assert!(fakes.repo.get(".factory/blueprint.toml").unwrap().contains("carefully"));
    assert!(fakes.repo.get("blueprint.toml").is_none(), "no second Blueprint beside it");
    let prompt = fakes.agent.requests.lock().unwrap()[1].prompt.clone();
    assert!(prompt.contains("Build it") && prompt.contains("The REST API") && prompt.contains("The React app"), "{prompt}");
}
