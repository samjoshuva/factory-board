//! The SEO article Template: a typed brief goes through drafting, a scored checklist and approval
//! to a saved folder, in a folder Project with no Git, GitHub or password.

use factory_board_engine::fakes::{Fakes, ScriptedRun};
use factory_board_engine::ports::{AgentMessage, RunOutcome};
use factory_board_engine::{Card, Command, Engine, Event, ItemScore, Mover, Phase, ResultStatus, Status, TimelineKind};

const NOTES: &str = "/notes";
const CARD_DIR: &str = "/notes-cards/card-7";

fn board() -> (Fakes, Engine) {
    let fakes = Fakes::new();
    fakes.folders.set_folder(NOTES, false);
    let engine = Engine::new(fakes.ports(1)).unwrap();
    let added = engine.add_workflow_from_template("", "seo-article").unwrap();
    fakes.repo.put("workflow.toml", &added.text);
    fakes.store.saved.lock().unwrap().cards.push(Card {
        id: 7,
        title: "Brief: how to choose a standing desk".into(),
        phase: Phase::inbox(),
        waiting: false,
        status: Status::Idle,
        kind: Default::default(),
        created_at: 0,
    });
    let mut engine = Engine::new(fakes.ports(1)).unwrap();
    engine.dispatch(Command::ConnectFolder { folder: NOTES.into() }).unwrap();
    engine.dispatch(Command::AddTemplateSkills { repo: NOTES.into(), template: "seo-article".into() }).unwrap();
    assert_eq!(engine.workflow_problem(NOTES), None);
    engine.dispatch(Command::Tick { repo: NOTES.into() }).unwrap();
    (fakes, engine)
}

fn scores(pass: bool) -> ScriptedRun {
    let list = (1..=5).map(|n| ItemScore { number: n, pass, reason: "noted".into() }).collect();
    ScriptedRun { messages: vec![AgentMessage::Scores(list)], outcome: RunOutcome::Completed, attempts: vec![] }
}

fn phase_of(engine: &Engine) -> Phase {
    engine.state().cards.iter().find(|c| c.id == 7).unwrap().phase.clone()
}

/// The Workflow's phases in order, read from its outline rather than named here.
fn phases(engine: &Engine) -> Vec<Phase> {
    engine.workflow_outline(NOTES).workflows[0].phases.iter().map(|p| Phase::new(&p.name)).collect()
}

fn draft(fakes: &Fakes, engine: &mut Engine) {
    fakes.agent.scripted.lock().unwrap().push(ScriptedRun::clean("s1", &["Drafting"], 0.1, 2));
    engine.dispatch(Command::StartRun { card: 7, repo: NOTES.into(), prompt: None }).unwrap();
    fakes.folders.put_file(CARD_DIR, "article.md", "# Standing desks");
}

/// Drafts, then scores a pass; the Card ends at the approval phase.
fn to_approval(fakes: &Fakes, engine: &mut Engine, pass: bool) -> Vec<Phase> {
    let p = phases(engine);
    engine.dispatch(Command::MoveCard { card: 7, to: p[0].clone(), by: Mover::Founder }).unwrap();
    draft(fakes, engine);
    engine.dispatch(Command::MoveCard { card: 7, to: p[1].clone(), by: Mover::Agent }).unwrap();
    fakes.agent.scripted.lock().unwrap().push(scores(pass));
    engine.dispatch(Command::RunProving { card: 7, repo: NOTES.into() }).unwrap();
    if pass {
        // A pass leaves the card for a person to send to approval.
        engine.dispatch(Command::MoveCard { card: 7, to: p[2].clone(), by: Mover::Founder }).unwrap();
    }
    p
}

#[test]
fn a_typed_brief_is_drafted_scored_approved_and_saved() {
    let (fakes, mut engine) = board();
    let p = to_approval(&fakes, &mut engine, true);
    assert_eq!(fakes.agent.requests.lock().unwrap()[0].cwd, CARD_DIR);

    let run = &engine.card_page(7).unwrap().proving.unwrap().runs[0];
    assert!(run.passed);
    assert_eq!(run.checklist.len(), 5);
    assert!(run.checklist.iter().all(|i| i.status == ResultStatus::Passed));

    assert_eq!(phase_of(&engine), p[2]);
    let events = engine
        .dispatch(Command::SaveToFolder { card: 7, repo: NOTES.into(), folder: Some("/out/articles".into()), overwrite: false })
        .unwrap();
    assert!(events.iter().any(|e| matches!(e, Event::SavedToFolder { card: 7, .. })));
    assert_eq!(fakes.folders.file("/out/articles", "article.md").as_deref(), Some("# Standing desks"));
    assert!(phase_of(&engine).is_done());
    assert!(fakes.worktrees.worktrees().is_empty(), "no Git");
}

#[test]
fn asking_for_changes_returns_the_card_to_drafting_with_the_note() {
    let (fakes, mut engine) = board();
    let p = to_approval(&fakes, &mut engine, true);
    assert_eq!(phase_of(&engine), p[2]);

    let note = "Shorter intro and name the price range.";
    engine.dispatch(Command::AddComment { card: 7, text: note.into() }).unwrap();
    engine.dispatch(Command::MoveCard { card: 7, to: p[0].clone(), by: Mover::Founder }).unwrap();
    assert_eq!(phase_of(&engine), p[0]);

    fakes.agent.scripted.lock().unwrap().push(ScriptedRun::clean("s2", &["Redrafting"], 0.1, 2));
    engine.dispatch(Command::ResumeRun { card: 7, repo: NOTES.into() }).unwrap();
    let prompt = fakes.agent.requests.lock().unwrap().last().unwrap().prompt.clone();
    assert!(prompt.contains(note), "{prompt}");
    assert!(engine.timeline(7).iter().any(|e| e.kind == TimelineKind::Comment && e.text == note));
}

#[test]
fn a_failed_checklist_item_sends_the_card_back_to_drafting() {
    let (fakes, mut engine) = board();
    let p = to_approval(&fakes, &mut engine, false);
    assert_eq!(phase_of(&engine), p[0]);
}
