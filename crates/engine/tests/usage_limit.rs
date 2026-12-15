//! Claude's usage limit: every agent run that can meet it is paused, not failed, and carries on by
//! itself once the limit has reset. Each reopened `Engine` is also a restart of the app.

use factory_board_engine::done_check::{DoneAnswer, DoneState};
use factory_board_engine::fakes::{Attempt, Fakes, ScriptedRun};
use factory_board_engine::ports::{AgentMessage, RunOutcome};
use factory_board_engine::{
    says_usage_limit, Card, CardKind, Command, Engine, Event, Phase, Plan, PlanDraft, PlanState, ProofKind, ResumedJob, RunState,
    Status, StatusKind, TimelineKind,
};
use serde_json::json;

const REPO: &str = "/repo";
const NOW: u64 = 1_000;
const RESET: u64 = 9_000;
const AFTER: u64 = RESET + 60;
const BODY: &str = "Export the board.\n\n## Acceptance criteria\n\n1. Export writes a file\n";

fn put(fakes: &Fakes, id: u64, phase: &str, waiting: bool) {
    let mut state = fakes.store.saved.lock().unwrap();
    state.cards.push(Card {
        id,
        title: format!("card {id}"),
        phase: Phase::new(phase),
        waiting,
        status: Status::Idle,
        kind: CardKind::Ticket,
        created_at: 0,
        origin: Default::default(),
    });
    state.github.issues.entry(id).or_default().body = BODY.into();
    if phase == "Building" {
        state.plans.insert(
            id,
            Plan {
                summary: "Write the export module".into(),
                proof_kinds: vec![ProofKind::None],
                criteria: vec![],
                split: Default::default(),
                pr_group: vec![],
                state: PlanState::Approved,
                notes: vec![],
                approved_at: Some(1),
            },
        );
        state.waiting_order.push(id);
    }
}

fn project(fakes: &Fakes, concurrency: u32) {
    fakes.repo.put(
        "factory.toml",
        &format!("[repo]\nbase_branch = \"main\"\n\n[[checks]]\nname = \"build\"\ncommand = \"cargo build\"\n\n[limits]\nretries = 2\nconcurrency = {concurrency}\n"),
    );
}

fn script(fakes: &Fakes, runs: impl IntoIterator<Item = ScriptedRun>) {
    fakes.agent.scripted.lock().unwrap().extend(runs);
}

fn limited(session: &str) -> ScriptedRun {
    ScriptedRun::at_usage_limit(session, Some(RESET))
}

fn built(session: &str) -> ScriptedRun {
    ScriptedRun::clean(session, &["Working"], 0.1, 2)
}

fn open(fakes: &Fakes, now: u64) -> Engine {
    Engine::new(fakes.ports(now)).unwrap()
}

fn status(engine: &Engine, id: u64) -> Status {
    engine.state().cards.iter().find(|c| c.id == id).unwrap().status
}

fn build(engine: &mut Engine, card: u64) -> Result<Vec<Event>, String> {
    engine.dispatch(Command::StartRun { card, repo: REPO.into(), prompt: None }).map_err(|e| e.to_string())
}

fn runs_of(fakes: &Fakes, card: u64) -> usize {
    fakes.agent.requests.lock().unwrap().iter().filter(|r| r.card == card).count()
}

/// What the shell does on its clock: prepare what is due, run it, record it. Returns the cards.
fn carry_on(engine: &mut Engine) -> Vec<u64> {
    let (resumed, _) = engine.resume_held_work();
    let cards = resumed.iter().map(|r| r.card).collect();
    for work in resumed {
        let quiet = &mut |_: Event| {};
        match work.job {
            ResumedJob::Build(p) => {
                let r = p.execute(quiet);
                engine.finish_run(&p, r).map(|_| ()).unwrap()
            }
            ResumedJob::Plan(p) => {
                let r = p.execute(quiet);
                engine.finish_plan(&p, r).map(|_| ()).unwrap()
            }
            ResumedJob::Proving(p) => {
                let r = p.execute(quiet);
                engine.finish_proving(&p, r).map(|_| ()).unwrap()
            }
            ResumedJob::Retro(p) => {
                let r = p.execute(quiet);
                engine.finish_retro(&p, r).map(|_| ()).unwrap()
            }
            ResumedJob::DoneCheck => {
                let p = engine.prepare_done_check(work.card, &work.repo).unwrap().expect("the check is still due");
                let r = p.execute(quiet);
                engine.finish_done_check(&p, r).map(|_| ()).unwrap()
            }
        }
    }
    cards
}

#[test]
fn a_build_stopped_by_the_limit_is_paused_and_carries_on_in_its_session_after_the_reset() {
    let fakes = Fakes::new();
    project(&fakes, 1);
    put(&fakes, 7, "Building", true);
    script(&fakes, [limited("s1")]);
    let mut engine = open(&fakes, NOW);

    let events = build(&mut engine, 7).unwrap();

    assert!(events.contains(&Event::UsagePaused { until: RESET, exact: true }), "{events:?}");
    assert!(!events.iter().any(|e| matches!(e, Event::NeedsYou { .. })), "nothing is asked of anyone");
    assert_eq!(status(&engine, 7), Status::Idle);
    assert_eq!(engine.state().runs[&7].state, RunState::Stopped);
    assert!(engine.timeline(7).iter().any(|e| e.kind == TimelineKind::UsageLimit));
    assert_eq!(engine.kanban().usage.held, [7]);
    assert_eq!(engine.kanban().usage.pause.unwrap().until, RESET);

    // Closed and opened again before the reset: still paused, and nothing starts.
    let mut engine = open(&fakes, RESET - 1);
    assert_eq!(carry_on(&mut engine), Vec::<u64>::new());
    assert_eq!(runs_of(&fakes, 7), 1);

    script(&fakes, [built("s1")]);
    let mut engine = open(&fakes, AFTER);
    assert_eq!(carry_on(&mut engine), [7]);

    let requests = fakes.agent.requests.lock().unwrap();
    let again = requests.iter().filter(|r| r.card == 7).nth(1).unwrap();
    assert_eq!(again.resume_session.as_deref(), Some("s1"));
    assert!(again.prompt.contains("carry on from there") && again.prompt.contains("Write the export module"), "{}", again.prompt);
    assert_eq!(engine.state().runs[&7].state, RunState::Completed);
    assert!(engine.kanban().usage.pause.is_none() && engine.kanban().usage.held.is_empty());
}

#[test]
fn meeting_the_limit_again_waits_again_and_repeats_the_task_once() {
    let fakes = Fakes::new();
    project(&fakes, 1);
    put(&fakes, 7, "Building", true);
    script(&fakes, [limited("s1"), ScriptedRun::at_usage_limit("s1", Some(AFTER + 5_000)), built("s1")]);
    build(&mut open(&fakes, NOW), 7).unwrap();

    let mut engine = open(&fakes, AFTER);
    assert_eq!(carry_on(&mut engine), [7]);
    assert_eq!(engine.kanban().usage.pause.unwrap().until, AFTER + 5_000);
    assert_eq!(carry_on(&mut open(&fakes, AFTER + 6_000)), [7]);

    let requests = fakes.agent.requests.lock().unwrap();
    assert_eq!(requests.last().unwrap().prompt.matches("stopped you before you finished").count(), 1);
}

#[test]
fn work_asked_for_during_the_pause_is_kept_and_started_a_few_at_a_time() {
    let fakes = Fakes::new();
    project(&fakes, 1);
    for id in [7, 8] {
        put(&fakes, id, "Building", true);
    }
    put(&fakes, 9, "Planning", false);
    script(&fakes, [limited("s1")]);
    let mut engine = open(&fakes, NOW);
    build(&mut engine, 7).unwrap();

    let refused = build(&mut engine, 8).unwrap_err();
    assert!(refused.contains("usage limit") && refused.contains("starts by itself"), "{refused}");
    assert!(engine.dispatch(Command::PlanCard { card: 9, repo: REPO.into() }).is_err());
    assert_eq!((runs_of(&fakes, 8), runs_of(&fakes, 9)), (0, 0));
    assert_eq!(engine.kanban().usage.held, [7, 8, 9]);
    assert!(engine.build_candidates(REPO).unwrap().is_empty());

    let draft = PlanDraft { summary: "Add export".into(), proof_kinds: vec![ProofKind::None], pr_group: vec![], ..Default::default() };
    script(&fakes, [built("s1"), built("s2"), ScriptedRun::planning("p", draft)]);
    let mut engine = open(&fakes, AFTER);
    assert_eq!(carry_on(&mut engine), [7], "one at a time, as the project says");
    assert_eq!(carry_on(&mut engine), [8]);
    assert_eq!(carry_on(&mut engine), [9]);
    assert_eq!(status(&engine, 9), Status::NeedsYou, "the plan is there to approve");
    assert_eq!(carry_on(&mut engine), Vec::<u64>::new());
}

#[test]
fn a_person_who_moves_or_puts_off_a_held_card_decides() {
    let fakes = Fakes::new();
    project(&fakes, 2);
    put(&fakes, 7, "Building", true);
    script(&fakes, [limited("s1")]);
    let mut engine = open(&fakes, NOW);
    build(&mut engine, 7).unwrap();

    engine.dispatch(Command::SetLater { card: 7, later: true }).unwrap();

    assert!(engine.kanban().usage.held.is_empty());
    assert_eq!(carry_on(&mut open(&fakes, AFTER)), Vec::<u64>::new());
}

#[test]
fn proving_stopped_by_the_limit_spends_no_retry_and_runs_again() {
    let fakes = Fakes::new();
    project(&fakes, 1);
    put(&fakes, 7, "Building", true);
    // The build, then the reviewer that reads its change.
    script(&fakes, [built("s1"), limited("review")]);
    let mut engine = open(&fakes, NOW);
    build(&mut engine, 7).unwrap();
    let prepared = engine.prepare_follow_up(7, REPO).unwrap().expect("a clean build is proved");
    let report = prepared.execute(&mut |_| {});
    let events = engine.finish_proving(&prepared, report).unwrap();

    assert_eq!(events, [Event::UsagePaused { until: RESET, exact: true }]);
    let record = &engine.state().proving[&7];
    assert_eq!((record.retries_used, record.stopped.clone(), record.runs.len()), (0, None, 0));
    assert_eq!(status(&engine, 7), Status::Idle);
    assert_eq!(engine.state().cards[0].phase, "Proving");

    fakes.agent.reviewer_finds_nothing();
    let mut engine = open(&fakes, AFTER);
    assert_eq!(carry_on(&mut engine), [7]);
    assert!(engine.state().proving[&7].runs[0].passed, "{:?}", engine.state().proving[&7].runs[0].explanation);
}

fn orchestrated(fakes: &Fakes, now: u64) -> Engine {
    let mut engine = open(fakes, now);
    engine.dispatch(Command::SetOrchestrator { repo: REPO.into(), enabled: true }).unwrap();
    engine
}

#[test]
fn the_orchestrator_pauses_without_counting_a_failure_and_looks_again_after_the_reset() {
    let fakes = Fakes::new();
    project(&fakes, 1);
    let mut engine = orchestrated(&fakes, NOW);
    engine.dispatch(Command::SendInstruction { text: "Do the login work first.".into() }).unwrap();
    script(&fakes, [limited("o")]);

    engine.dispatch(Command::WakeOrchestrator { repo: REPO.into() }).unwrap();

    let o = &engine.state().orchestrator;
    assert_eq!((o.failures, o.failure.clone(), o.working), (0, None, false));
    assert!(o.wakes.iter().any(|w| w.founder), "what the founder said is not lost");
    let status = engine.orchestrator_status();
    assert_eq!((status.state, status.can_wake), (StatusKind::Paused, false));
    assert!(!engine.orchestrator_wanted());
    let refused = engine.dispatch(Command::WakeOrchestrator { repo: REPO.into() }).unwrap_err().to_string();
    assert!(refused.contains("usage limit"), "{refused}");

    assert!(!open(&fakes, RESET).orchestrator_wanted());
    assert!(open(&fakes, AFTER).orchestrator_wanted());
}

#[test]
fn a_worker_at_the_limit_is_left_to_carry_on_and_is_no_news_to_the_orchestrator() {
    let fakes = Fakes::new();
    project(&fakes, 1);
    put(&fakes, 7, "Building", true);
    put(&fakes, 8, "Building", true);
    let mut engine = orchestrated(&fakes, NOW);
    let start = Attempt::board("start_worker", json!({"card": 7, "brief": "Add the export first."}));
    script(&fakes, [ScriptedRun::attempting("o", vec![start]), limited("s1")]);
    engine.dispatch(Command::WakeOrchestrator { repo: REPO.into() }).unwrap();

    assert!(engine.state().orchestrator.wakes.is_empty(), "{:?}", engine.state().orchestrator.wakes);
    engine.dispatch(Command::CheckWaits).unwrap();
    assert!(engine.state().orchestrator.wakes.is_empty(), "it is not pressed to fill slots during the pause");

    // After the reset the Worker's card is not the Orchestrator's to touch.
    let mut engine = open(&fakes, AFTER);
    let resume = Attempt::board("resume_worker", json!({"card": 7, "feedback": "Go on."}));
    script(&fakes, [ScriptedRun::attempting("o", vec![resume])]);
    engine.dispatch(Command::WakeOrchestrator { repo: REPO.into() }).unwrap();
    let reply = fakes.agent.replies().last().unwrap().clone();
    assert!(reply.is_error && reply.text.contains("carries on by itself"), "{reply:?}");

    script(&fakes, [built("s1")]);
    assert_eq!(carry_on(&mut engine), [7]);
    assert!(engine.directed_by_orchestrator(7), "still its Worker");
    assert!(engine.orchestrator_wanted(), "a finished run is news");
}

#[test]
fn work_the_orchestrator_asked_for_waits_for_the_reset_with_its_brief() {
    let fakes = Fakes::new();
    project(&fakes, 2);
    put(&fakes, 7, "Building", true);
    put(&fakes, 8, "Building", true);
    let mut engine = orchestrated(&fakes, NOW);
    let start = |card: u64| Attempt::board("start_worker", json!({"card": card, "brief": format!("Brief for {card}.")}));
    script(&fakes, [ScriptedRun::attempting("o", vec![start(7), start(8)]), limited("s1")]);

    engine.dispatch(Command::WakeOrchestrator { repo: REPO.into() }).unwrap();

    assert_eq!(status(&engine, 8), Status::Idle, "not put in front of the founder");
    assert_eq!(engine.kanban().usage.held, [7, 8]);
    script(&fakes, [built("s1"), built("s2")]);
    assert_eq!(carry_on(&mut open(&fakes, AFTER)), [7, 8]);
    let requests = fakes.agent.requests.lock().unwrap();
    assert!(requests.iter().any(|r| r.card == 8 && r.prompt.contains("Brief for 8.")));
}

#[test]
fn with_no_reset_time_it_tries_again_later_and_later() {
    let fakes = Fakes::new();
    project(&fakes, 1);
    put(&fakes, 7, "Building", true);
    script(&fakes, (0..5).map(|_| ScriptedRun::at_usage_limit("s1", None)));
    let mut engine = open(&fakes, NOW);
    let events = build(&mut engine, 7).unwrap();
    assert!(events.contains(&Event::UsagePaused { until: NOW + 900, exact: false }), "{events:?}");

    let mut now = NOW;
    for minutes in [15, 30, 60, 60] {
        let pause = open(&fakes, now).state().usage.pause.unwrap();
        assert_eq!(pause.until - now, minutes * 60);
        now = pause.until;
        assert_eq!(carry_on(&mut open(&fakes, now)), [7]);
    }
}

#[test]
fn the_founder_can_end_the_pause() {
    let fakes = Fakes::new();
    project(&fakes, 1);
    put(&fakes, 7, "Building", true);
    script(&fakes, [limited("s1"), built("s1")]);
    let mut engine = open(&fakes, NOW);
    build(&mut engine, 7).unwrap();

    assert_eq!(engine.dispatch(Command::EndUsagePause).unwrap(), [Event::UsageResumed]);

    assert_eq!(carry_on(&mut engine), [7]);
}

#[test]
fn a_done_check_at_the_limit_is_still_due() {
    const NOTES: &str = "/notes";
    const FLOW: &str = "version = 1\ndefault = \"letter\"\n\n[workflows.letter]\n\n[[workflows.letter.phases]]\nname = \"Reply\"\nstep = \"agent\"\ndone_when = \"reply.txt answers the letter\"\n\n[[workflows.letter.phases]]\nname = \"Read\"\nstep = \"approval\"\n";
    let fakes = Fakes::new();
    fakes.folders.set_folder(NOTES, false);
    fakes.repo.put("workflow.toml", FLOW);
    script(&fakes, [built("s1"), limited("check")]);
    let mut engine = open(&fakes, NOW);
    engine.dispatch(Command::ConnectFolder { folder: NOTES.into() }).unwrap();
    engine.dispatch(Command::CaptureIdea { title: "Reply to the tenant".into() }).unwrap();
    let card = engine.state().cards[0].id;
    engine.dispatch(Command::TakeOn { card }).unwrap();
    engine.dispatch(Command::StartRun { card, repo: NOTES.into(), prompt: None }).unwrap();
    assert_eq!((status(&engine, card), engine.state().cards[0].phase.to_string()), (Status::Idle, "Reply".into()));

    let done = DoneAnswer { verdict: DoneState::Done, reason: "all there".into() };
    script(&fakes, [ScriptedRun { messages: vec![AgentMessage::Done(done)], outcome: RunOutcome::Completed, attempts: vec![] }]);
    let mut engine = open(&fakes, AFTER);
    assert_eq!(carry_on(&mut engine), [card]);
    assert_eq!(engine.state().cards[0].phase, "Read");
}

#[test]
fn a_retro_at_the_limit_runs_again_on_the_same_card() {
    let fakes = Fakes::new();
    project(&fakes, 1);
    put(&fakes, 7, "Building", true);
    let mut engine = open(&fakes, NOW);
    engine.dispatch(Command::ConnectRepo { repo: "me/board".into() }).unwrap();
    script(&fakes, [limited("r")]);
    engine.dispatch(Command::RunRetroNow { repo: REPO.into() }).unwrap();
    let retros = |e: &Engine| e.state().cards.iter().filter(|c| c.kind == CardKind::Retro).map(|c| c.id).collect::<Vec<_>>();
    let before = retros(&engine);
    assert_eq!(engine.kanban().usage.held, before);

    let mut engine = open(&fakes, AFTER);
    assert_eq!(carry_on(&mut engine), before);
    assert_eq!(retros(&engine), before);
    assert_eq!(runs_of(&fakes, before[0]), 2);
}

#[test]
fn a_setup_at_the_limit_keeps_the_words_and_says_why() {
    let fakes = Fakes::new();
    script(&fakes, [limited("s")]);
    let mut engine = open(&fakes, NOW);
    let draft = || Command::DraftSetup { repo: REPO.into(), words: "You build it, I look at it.".into() };
    engine.dispatch(draft()).unwrap();

    let view = engine.setup_view(REPO).unwrap();
    assert!(view.failure.unwrap().contains("usage limit"));
    assert_eq!(view.asked.as_deref(), Some("You build it, I look at it."));
    assert!(engine.dispatch(draft()).unwrap_err().to_string().contains("usage limit"));
}

#[test]
fn what_an_older_version_recorded_as_failed_at_the_limit_carries_on_too() {
    let fakes = Fakes::new();
    project(&fakes, 2);
    put(&fakes, 7, "Building", true);
    script(&fakes, [built("s1")]);
    let mut engine = orchestrated(&fakes, NOW);
    build(&mut engine, 7).unwrap();
    {
        let mut saved = fakes.store.saved.lock().unwrap();
        saved.cards[0].phase = Phase::new("Proving");
        saved.cards[0].status = Status::NeedsYou;
        saved.proving.entry(7).or_default().stopped = Some("Environment problem, no retry spent: The criteria judge failed: You've hit your 5-hour limit \u{b7} resets 6:40pm (Asia/Calcutta) Then run Proving again.".into());
        saved.orchestrator.failure = Some("The Orchestrator failed: You've hit your 5-hour limit \u{b7} resets 6:40pm (Asia/Calcutta). Fix: check that Claude Code is installed.".into());
        saved.orchestrator.failures = 4;
    }

    fakes.agent.reviewer_finds_nothing();
    let mut engine = open(&fakes, AFTER);

    assert!(engine.orchestrator_wanted());
    assert_eq!(carry_on(&mut engine), [7]);
    assert!(engine.state().proving[&7].runs.last().unwrap().passed);
}

#[test]
fn closing_the_app_during_a_turn_does_not_stop_the_orchestrator_for_good() {
    let fakes = Fakes::new();
    project(&fakes, 1);
    let mut engine = orchestrated(&fakes, NOW);
    engine.prepare_turn(REPO).unwrap();

    assert!(!open(&fakes, NOW).orchestrator_wanted(), "not at once, in case the turn is what closed it");
    assert!(open(&fakes, NOW + 5 * 60).orchestrator_wanted());
}

#[test]
fn only_the_usage_limit_reads_as_one() {
    for yes in [
        "You've hit your 5-hour limit \u{b7} resets 6:40pm (Asia/Calcutta)",
        "You've hit your session limit \u{b7} resets 3pm",
        "You\u{2019}ve hit your weekly limit",
        "Claude AI usage limit reached|1760000000",
    ] {
        assert!(says_usage_limit(yes), "{yes}");
    }
    for no in ["API Error: 529 Overloaded", "Invalid API key", "The reviewer hit the cost limit before it finished.", "You've hit your stride. The limit is fine."] {
        assert!(!says_usage_limit(no), "{no}");
    }
}
