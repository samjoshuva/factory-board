//! A person's go-ahead is enough: the board starts what it calls for, and no started,
//! unfinished card drops out of the Morning review.

use factory_board_engine::fakes::{Fakes, ScriptedRun};
use factory_board_engine::{Card, CardId, Command, Engine, Job, Mover, Phase, PlanDraft, ProofKind, Status};

const DIR: &str = "/repo";
const BODY: &str = "Export the board.\n\n## Acceptance criteria\n\n1. Export writes a file\n";

fn board(extra: &str, cards: &[CardId]) -> (Fakes, Engine) {
    let fakes = Fakes::new();
    fakes.repo.put("factory.toml", &format!("[repo]\nbase_branch = \"main\"\n\n[limits]\nconcurrency = 1\n{extra}\n"));
    {
        let mut state = fakes.store.saved.lock().unwrap();
        for &id in cards {
            state.cards.push(Card { id, title: format!("Card {id}"), phase: Phase::new("Plan"), waiting: false, status: Status::Idle, kind: Default::default(), created_at: 0, origin: Default::default() });
            state.github.issues.entry(id).or_default().body = BODY.into();
        }
    }
    let engine = Engine::new(fakes.ports(100)).unwrap();
    (fakes, engine)
}

/// Draft a plan for the card, ready for the founder to approve.
fn plan(fakes: &Fakes, engine: &mut Engine, card: CardId) {
    let draft = PlanDraft { summary: "Write the export".into(), proof_kinds: vec![ProofKind::None], ..Default::default() };
    fakes.agent.scripted.lock().unwrap().push(ScriptedRun::planning("plan", draft));
    engine.dispatch(Command::PlanCard { card, repo: DIR.into() }).unwrap();
}

fn approve(engine: &mut Engine, card: CardId) {
    engine.dispatch(Command::ApprovePlan { card }).unwrap();
}

fn status(engine: &Engine, id: CardId) -> Status {
    engine.state().cards.iter().find(|c| c.id == id).unwrap().status
}

fn started(jobs: &[Job]) -> Vec<CardId> {
    jobs.iter().filter_map(Job::card).collect()
}

/// Run a job with no engine held and record it, with nothing following.
fn finish(engine: &mut Engine, job: Job) {
    let report = job.execute(&mut |_| {}, &mut |_| vec![]);
    engine.finish_job_alone(&job, report).unwrap();
}

#[test]
fn approving_a_plan_starts_the_build_and_the_next_one_when_a_slot_is_free() {
    let (fakes, mut engine) = board("", &[1, 2]);
    plan(&fakes, &mut engine, 1);
    plan(&fakes, &mut engine, 2);
    approve(&mut engine, 1);
    approve(&mut engine, 2);

    let mut jobs = engine.take_ready_jobs().jobs;
    assert_eq!(started(&jobs), vec![1], "the limit is 1");
    assert!(engine.take_ready_jobs().jobs.is_empty(), "never twice");
    let queued = engine.morning_review();
    assert_eq!(queued.ready.iter().map(|c| c.id).collect::<Vec<_>>(), vec![2]);
    assert!(queued.why[&2].contains("by itself"));

    fakes.agent.scripted.lock().unwrap().push(ScriptedRun::clean("s1", &["Built"], 0.1, 2));
    finish(&mut engine, jobs.remove(0));
    let mut checks = engine.take_ready_jobs().jobs;
    assert_eq!(started(&checks), vec![1], "its checks come first");
    finish(&mut engine, checks.remove(0));
    assert_eq!(started(&engine.take_ready_jobs().jobs), vec![2]);
}

#[test]
fn a_card_that_was_only_saved_put_in_later_or_blocked_is_not_started() {
    let (fakes, mut engine) = board("", &[1, 2]);
    engine.dispatch(Command::CaptureIdea { title: "Keep for another day".into() }).unwrap();
    plan(&fakes, &mut engine, 1);
    approve(&mut engine, 1);
    engine.dispatch(Command::SetLater { card: 1, later: true }).unwrap();
    plan(&fakes, &mut engine, 2);
    engine.dispatch(Command::AddBlockedBy { card: 2, blocker: 1 }).unwrap();
    approve(&mut engine, 2);

    assert!(engine.take_ready_jobs().jobs.is_empty());
}

#[test]
fn an_approval_during_the_usage_pause_starts_after_the_reset() {
    let (fakes, mut engine) = board("", &[1, 2]);
    plan(&fakes, &mut engine, 1);
    plan(&fakes, &mut engine, 2);
    fakes.agent.scripted.lock().unwrap().push(ScriptedRun::at_usage_limit("s", Some(700)));
    approve(&mut engine, 1);
    let job = engine.take_ready_jobs().jobs.remove(0);
    finish(&mut engine, job);
    approve(&mut engine, 2);
    assert!(engine.take_ready_jobs().jobs.is_empty());

    let mut engine = Engine::new(fakes.ports(3600)).unwrap();
    assert_eq!(started(&engine.take_ready_jobs().jobs), vec![1], "what the limit stopped goes first");
    assert_eq!(status(&engine, 2), Status::Idle);
}

#[test]
fn an_approval_waits_for_a_project_that_is_not_ready_then_starts() {
    let (fakes, mut engine) = board("[readiness]\nbefore_build = \"hold\"\n[[checks]]\nname = \"build\"\ncommand = \"cargo build\"\n", &[1]);
    fakes.worktrees.script_check("cargo build", false, "broken");
    engine.dispatch(Command::TryProject { repo: DIR.into() }).unwrap();
    plan(&fakes, &mut engine, 1);
    approve(&mut engine, 1);

    assert!(engine.take_ready_jobs().jobs.is_empty());
    assert_eq!(status(&engine, 1), Status::Idle, "held, not Needs you");
    assert!(engine.take_ready_jobs().jobs.is_empty());

    fakes.worktrees.script_check("cargo build", true, "ok");
    engine.dispatch(Command::TryProject { repo: DIR.into() }).unwrap();
    assert_eq!(started(&engine.take_ready_jobs().jobs), vec![1]);
}

#[test]
fn taking_an_idea_on_drafts_its_plan_and_a_note_sends_the_agent_back() {
    let (fakes, mut engine) = board("[[checks]]\nname = \"build\"\ncommand = \"cargo build\"\n", &[]);
    engine.dispatch(Command::CaptureIdea { title: "Export".into() }).unwrap();
    let card = engine.state().cards[0].id;
    // The Project is known from a command that named it.
    engine.dispatch(Command::TryProject { repo: DIR.into() }).unwrap();

    engine.dispatch(Command::TakeOn { card }).unwrap();
    let mut jobs = engine.take_ready_jobs().jobs;
    assert_eq!(started(&jobs), vec![card], "the plan is drafted by itself");
    let draft = PlanDraft { summary: "Write it".into(), proof_kinds: vec![ProofKind::None], ..Default::default() };
    fakes.agent.scripted.lock().unwrap().push(ScriptedRun::planning("plan", draft));
    finish(&mut engine, jobs.remove(0));
    approve(&mut engine, card);
    fakes.agent.scripted.lock().unwrap().push(ScriptedRun::clean("s1", &["Built"], 0.1, 2));
    let job = engine.take_ready_jobs().jobs.remove(0);
    finish(&mut engine, job);
    fakes.agent.reviewer_finds_nothing();
    engine.dispatch(Command::RunProving { card, repo: DIR.into() }).unwrap();

    engine.dispatch(Command::RequestChanges { card, note: "Add a header row".into() }).unwrap();

    let mut jobs = engine.take_ready_jobs().jobs;
    assert_eq!(started(&jobs), vec![card]);
    fakes.agent.scripted.lock().unwrap().push(ScriptedRun::clean("s1", &["Added it"], 0.1, 2));
    finish(&mut engine, jobs.remove(0));
    let request = fakes.agent.requests.lock().unwrap().last().cloned().unwrap();
    assert_eq!(request.resume_session.as_deref(), Some("s1"), "it goes on where it was");
    assert!(request.prompt.contains("Add a header row"));
}

#[test]
fn a_started_card_with_nothing_running_on_it_is_in_the_morning_review_and_a_done_one_is_not() {
    let (fakes, _) = board("", &[1, 2]);
    {
        let mut state = fakes.store.saved.lock().unwrap();
        state.cards[0].phase = Phase::new("Build");
        state.cards[1].phase = Phase::new("Done");
    }
    let engine = Engine::new(fakes.ports(100)).unwrap();

    let review = engine.morning_review();

    assert_eq!(review.needs_you.iter().map(|c| c.id).collect::<Vec<_>>(), vec![1]);
    assert!(review.why[&1].contains("not running"), "{:?}", review.why);
    let listed = [review.failed, review.inbox_ideas, review.ready, review.running, review.in_review].concat();
    assert!(listed.is_empty(), "{listed:?}");
}
