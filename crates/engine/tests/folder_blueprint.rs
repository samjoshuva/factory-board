//! Work saved to a folder: a typed brief goes through drafting, a check of the draft and your review,
//! in a folder Project with no Git, GitHub or password. The Blueprint is one an earlier version
//! copied into projects (the SEO article), which must go on loading and running.

use factory_board_engine::done_check::{DoneAnswer, DoneState};
use factory_board_engine::fakes::{Fakes, ScriptedRun};
use factory_board_engine::ports::{AgentMessage, RunOutcome};
use factory_board_engine::{Card, Command, Engine, Event, Mover, Phase, Status, TimelineKind};

/// A full folder path: Windows wants a drive in front.
fn full(path: &str) -> String {
    if cfg!(windows) { format!("C:{path}") } else { path.into() }
}

const NOTES: &str = "/notes";
const CARD_DIR: &str = "/notes-cards/card-7";
const COPIED: &str = r#"version = 2

[blueprints.seo-article]
labels = ["article", "seo"]
deliver = "folder"

[[blueprints.seo-article.steps]]
name = "Draft"
do = "Turn the brief on the card into a finished article in article.md. If a note from the writer is attached, change the draft to answer it."
skills = ["read-seo-brief", "write-seo-article"]
check = [
  "article.md has one H1, and it names the target keyword",
  "It has a short intro, sections that answer the brief for its audience and a closing call to action",
  "Every claim or figure names a source",
  "The length is within what the brief asked for",
  "The last line is a meta description of at most 155 characters",
]
"#;

fn board() -> (Fakes, Engine) {
    let fakes = Fakes::new();
    fakes.folders.set_folder(NOTES, false);
    fakes.store.saved.lock().unwrap().cards.push(Card {
        id: 7,
        title: "Brief: how to choose a standing desk".into(),
        phase: Phase::inbox(),
        waiting: false,
        status: Status::Idle,
        kind: Default::default(),
        created_at: 0, origin: Default::default(),
    });
    fakes.repo.put("blueprint.toml", COPIED);
    for name in ["read-seo-brief", "write-seo-article"] {
        fakes.repo.put(&format!(".claude/skills/{name}/SKILL.md"), &format!("---\nname: {name}\ndescription: Ours.\n---\nOur way.\n"));
    }
    let mut engine = Engine::new(fakes.ports(1)).unwrap();
    engine.dispatch(Command::ConnectFolder { folder: NOTES.into() }).unwrap();
    assert_eq!(engine.blueprint_problem(NOTES), None);
    engine.dispatch(Command::Tick { repo: NOTES.into() }).unwrap();
    (fakes, engine)
}

/// The second agent's answer about the draft.
fn checked(verdict: DoneState) -> ScriptedRun {
    ScriptedRun { messages: vec![AgentMessage::Done(DoneAnswer { verdict, reason: "noted".into() })], outcome: RunOutcome::Completed, attempts: vec![] }
}

fn phase_of(engine: &Engine) -> Phase {
    engine.state().cards.iter().find(|c| c.id == 7).unwrap().phase.clone()
}

/// Drafts, and the draft is checked where it was made: a pass goes on to the person.
fn to_review(fakes: &Fakes, engine: &mut Engine) {
    engine.dispatch(Command::MoveCard { card: 7, to: Phase::new("Draft"), by: Mover::Founder }).unwrap();
    fakes.agent.scripted.lock().unwrap().extend([ScriptedRun::clean("s1", &["Drafting"], 0.1, 2), checked(DoneState::Done)]);
    fakes.folders.put_file(CARD_DIR, "article.md", "# Standing desks");
    engine.dispatch(Command::RunChain { card: 7, repo: NOTES.into(), prompt: None, resume: false }).unwrap();
}

#[test]
fn a_typed_brief_is_drafted_scored_approved_and_saved() {
    let (fakes, mut engine) = board();
    to_review(&fakes, &mut engine);
    assert_eq!(fakes.agent.requests.lock().unwrap()[0].cwd, CARD_DIR);

    // A second agent read the draft against the step's five lines.
    let checked = fakes.agent.requests.lock().unwrap()[1].clone();
    assert!(checked.gate.read_only && checked.prompt.matches("\n- ").count() >= 5, "{}", checked.prompt);

    assert_eq!(phase_of(&engine), Phase::new("Review"));
    let events = engine
        .dispatch(Command::SaveToFolder { card: 7, repo: NOTES.into(), folder: Some(full("/out/articles")), overwrite: false })
        .unwrap();
    assert!(events.iter().any(|e| matches!(e, Event::SavedToFolder { card: 7, .. })));
    assert_eq!(fakes.folders.file(&full("/out/articles"), "article.md").as_deref(), Some("# Standing desks"));
    assert!(phase_of(&engine).is_done());
    assert!(fakes.worktrees.worktrees().is_empty(), "no Git");
}

#[test]
fn asking_for_changes_returns_the_card_to_drafting_with_the_note() {
    let (fakes, mut engine) = board();
    to_review(&fakes, &mut engine);
    assert_eq!(phase_of(&engine), Phase::new("Review"));

    let note = "Shorter intro and name the price range.";
    engine.dispatch(Command::AddComment { card: 7, text: note.into() }).unwrap();
    engine.dispatch(Command::MoveCard { card: 7, to: Phase::new("Draft"), by: Mover::Founder }).unwrap();
    assert_eq!(phase_of(&engine), Phase::new("Draft"));

    fakes.agent.scripted.lock().unwrap().push(ScriptedRun::clean("s2", &["Redrafting"], 0.1, 2));
    engine.dispatch(Command::ResumeRun { card: 7, repo: NOTES.into() }).unwrap();
    let prompt = fakes.agent.requests.lock().unwrap().last().unwrap().prompt.clone();
    assert!(prompt.contains(note), "{prompt}");
    assert!(engine.timeline(7).iter().any(|e| e.kind == TimelineKind::Comment && e.text == note));
}

#[test]
fn a_draft_that_falls_short_is_drafted_again_with_the_reason() {
    let (fakes, mut engine) = board();
    fakes.agent.scripted.lock().unwrap().extend([ScriptedRun::clean("s1", &["Drafting"], 0.1, 2), checked(DoneState::NotDone)]);
    to_review(&fakes, &mut engine);
    let requests = fakes.agent.requests.lock().unwrap();
    assert_eq!(requests.len(), 4);
    assert!(requests[2].prompt.contains("noted"), "{}", requests[2].prompt);
    assert_eq!(phase_of(&engine), Phase::new("Review"));
}
