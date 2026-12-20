//! A Card's first build waits for what the Project is missing, then starts by itself.

use factory_board_engine::fakes::{Attempt, Fakes, ScriptedRun};
use factory_board_engine::{
    Card, CardKind, Command, Engine, Event, Phase, Plan, PlanDraft, PlanState, ProofKind, Status, TimelineKind,
};
use factory_board_engine::ports::ProofFolder;
use serde_json::json;

const DIR: &str = "/repo";
const BODY: &str = "Export the board.\n\n## Acceptance criteria\n\n1. Export writes a file\n";

fn toml(extra: &str) -> String {
    format!("[repo]\nbase_branch = \"main\"\n\n[readiness]\nbefore_build = \"hold\"\n\n[[checks]]\nname = \"build\"\ncommand = \"cargo build\"\n\n[limits]\nretries = 2\n{extra}\n")
}

/// A card waiting to start its build with an approved plan asking for `kinds`.
fn ready_card(fakes: &Fakes, id: u64, kinds: &[ProofKind]) {
    let mut state = fakes.store.saved.lock().unwrap();
    state.cards.push(Card {
        id,
        title: format!("Card {id}"),
        phase: Phase::new("Building"),
        waiting: true,
        status: Status::Idle,
        kind: CardKind::Ticket,
        created_at: 0,
        origin: Default::default(),
    });
    state.github.issues.entry(id).or_default().body = BODY.into();
    state.plans.insert(
        id,
        Plan {
            summary: "Add export".into(),
            proof_kinds: kinds.to_vec(),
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

fn board(config: &str, cards: &[(u64, &[ProofKind])]) -> (Fakes, Engine) {
    let fakes = Fakes::new();
    fakes.repo.put("factory.toml", config);
    for (id, kinds) in cards {
        ready_card(&fakes, *id, kinds);
    }
    let engine = Engine::new(fakes.ports(100)).unwrap();
    (fakes, engine)
}

fn try_it(engine: &mut Engine) {
    engine.dispatch(Command::TryProject { repo: DIR.into() }).unwrap();
}

fn card(engine: &Engine, id: u64) -> Card {
    engine.state().cards.iter().find(|c| c.id == id).unwrap().clone()
}

fn start(engine: &mut Engine, id: u64) -> Result<(), String> {
    engine.start_build(id, DIR, None, false).map(|_| ()).map_err(|e| e.to_string())
}

#[test]
fn a_check_that_fails_on_the_base_branch_holds_a_card_before_its_worktree_and_its_agent() {
    let (fakes, mut engine) = board(&toml(""), &[(7, &[ProofKind::None])]);
    fakes.worktrees.script_check("cargo build", false, "error[E0432]");
    try_it(&mut engine);

    let why = start(&mut engine, 7).unwrap_err();

    assert!(why.contains("Check build"), "{why}");
    assert!(engine.state().runs.get(&7).is_none(), "no worktree was made");
    assert!(fakes.agent.requests.lock().unwrap().is_empty(), "no agent started");
    let c = card(&engine, 7);
    assert_eq!(c.status, Status::Idle, "neither Failed nor Needs you");
    assert!(engine.state().proving.get(&7).is_none_or(|p| p.retries_used == 0), "no retry spent");
    assert_eq!(engine.waiting_for_project(7).unwrap(), ["Check build"]);
    assert!(engine.timeline(7).iter().any(|t| t.text.contains("waits for the Project")));
}

#[test]
fn a_missing_screenshot_recipe_holds_a_card_whose_plan_asks_for_ui_proof_and_no_other() {
    let (_, mut engine) = board(&toml(""), &[(7, &[ProofKind::Ui]), (8, &[ProofKind::None])]);
    try_it(&mut engine);

    assert!(start(&mut engine, 7).unwrap_err().contains("Screenshot recipes"));
    assert!(start(&mut engine, 8).is_ok(), "a Card that asks for no UI proof is not held");
}

#[test]
fn an_item_that_is_not_ready_but_not_this_cards_to_need_does_not_hold_it() {
    let (fakes, mut engine) = board(&toml(""), &[(7, &[ProofKind::None])]);
    fakes.agent.set_agent_status("claude", true, true);
    // A Blueprint with no checks phase using project_checks is not held by a failing Check.
    fakes.repo.put(
        "blueprint.toml",
        "version = 1\ndefault = \"software\"\n\n[blueprints.software]\n\n[[blueprints.software.phases]]\nname = \"Building\"\nstep = \"agent\"\n\n[[blueprints.software.phases]]\nname = \"Review\"\nstep = \"approval\"\n",
    );
    fakes.worktrees.script_check("cargo build", false, "boom");
    try_it(&mut engine);

    assert!(start(&mut engine, 7).is_ok());
}

#[test]
fn a_resumed_or_reworked_card_is_not_held() {
    let (fakes, mut engine) = board(&toml(""), &[(7, &[ProofKind::None])]);
    fakes.agent.scripted.lock().unwrap().push(ScriptedRun::clean("s1", &["Built"], 0.1, 2));
    try_it(&mut engine);
    let build = engine.start_build(7, DIR, None, false).unwrap();
    let report = build.execute(&mut |_| {}, &mut |_| vec![]);
    engine.finish_job_alone(&build, report).unwrap();

    fakes.worktrees.script_check("cargo build", false, "now broken");
    try_it(&mut engine);

    assert!(engine.start_build(7, DIR, None, true).is_ok(), "paid for already");
}

#[test]
fn held_cards_that_were_started_go_on_by_themselves_once_ready_oldest_first_within_the_limit() {
    let (fakes, mut engine) = board(&toml(""), &[(7, &[ProofKind::None]), (8, &[ProofKind::None])]);
    fakes.worktrees.script_check("cargo build", false, "broken");
    try_it(&mut engine);
    assert!(start(&mut engine, 7).is_err());
    assert!(start(&mut engine, 8).is_err());
    assert!(engine.take_ready_jobs().jobs.is_empty(), "still not ready, so they stay");

    fakes.worktrees.script_check("cargo build", true, "ok");
    try_it(&mut engine);
    let jobs = engine.take_ready_jobs().jobs;

    assert_eq!(jobs.len(), 1, "the limit is 1");
    assert_eq!(card(&engine, 7).status, Status::Running, "oldest first");
    assert_eq!(card(&engine, 8).status, Status::Idle);
}

#[test]
fn a_card_waits_for_a_try_and_a_job_makes_it_with_no_agent() {
    let (fakes, mut engine) = board(&toml(""), &[(7, &[ProofKind::None])]);

    assert!(start(&mut engine, 7).unwrap_err().contains("has been tried"));
    let first = engine.take_ready_jobs().jobs;
    assert_eq!(first.len(), 1, "a try is made as a job");
    assert!(engine.take_ready_jobs().jobs.is_empty(), "and only one at a time");
    let job = first.into_iter().next().unwrap();
    let report = job.execute(&mut |_| {}, &mut |_| vec![]);
    let finished = engine.finish_job(&job, report).unwrap();
    assert!(finished.events.iter().any(|e| matches!(e, Event::ProjectTried { ready: true, .. })), "{:?}", finished.events);
    assert!(fakes.agent.requests.lock().unwrap().is_empty());

    let next = engine.take_ready_jobs().jobs;
    assert_eq!(next.len(), 1, "the held Card goes on once the Project is tried and ready");
    assert_eq!(card(&engine, 7).status, Status::Running);
}

#[test]
fn start_anyway_needs_a_note_a_person_and_lasts_until_the_build_has_started() {
    let (fakes, mut engine) = board(&toml(""), &[(7, &[ProofKind::None]), (8, &[ProofKind::None])]);
    fakes.worktrees.script_check("cargo build", false, "broken");
    try_it(&mut engine);
    assert!(start(&mut engine, 7).is_err());

    assert!(engine.dispatch(Command::StartAnyway { card: 7, note: "  ".into() }).is_err(), "no note, no start");
    engine.dispatch(Command::StartAnyway { card: 7, note: "the lint is a known flake".into() }).unwrap();
    assert!(engine.timeline(7).iter().any(|t| t.text.contains("the lint is a known flake")));
    assert!(start(&mut engine, 7).is_ok());
    assert!(engine.state().start_anyway.is_empty(), "used up by the build that started");
    assert!(start(&mut engine, 8).is_err(), "it was for Card 7 only");
}

#[test]
fn a_failure_proving_found_in_the_environment_holds_the_next_card_that_needs_it() {
    let (fakes, mut engine) = board(&toml("\n[limits.x]\n").replace("\n[limits.x]\n", ""), &[(7, &[ProofKind::None]), (8, &[ProofKind::None])]);
    try_it(&mut engine);
    fakes.agent.scripted.lock().unwrap().push(ScriptedRun::clean("s1", &["Built"], 0.1, 2));
    fakes.agent.reviewer_finds_nothing();
    fakes.worktrees.script_unstartable("cargo build");

    engine.dispatch(Command::RunChain { card: 7, repo: DIR.into(), prompt: None, resume: false }).unwrap();

    let why = start(&mut engine, 8).unwrap_err();
    assert!(why.contains("Check build"), "{why}");
}

#[test]
fn tell_and_off_hold_nothing() {
    for mode in ["tell", "off"] {
        let config = toml("").replace("before_build = \"hold\"", &format!("before_build = \"{mode}\""));
        let (fakes, mut engine) = board(&config, &[(7, &[ProofKind::Ui])]);
        fakes.worktrees.script_check("cargo build", false, "broken");
        try_it(&mut engine);

        assert!(start(&mut engine, 7).is_ok(), "{mode}");
    }
}

#[test]
fn the_orchestrator_sees_readiness_is_refused_for_a_held_card_and_is_woken_once_when_ready() {
    let (fakes, mut engine) = board(&toml(""), &[(7, &[ProofKind::None])]);
    fakes.worktrees.script_check("cargo build", false, "broken");
    try_it(&mut engine);
    engine.dispatch(Command::SetOrchestrator { repo: DIR.into(), enabled: true }).unwrap();

    let before = fakes.agent.replies().len();
    fakes
        .agent
        .scripted
        .lock()
        .unwrap()
        .push(ScriptedRun::attempting("orch", vec![Attempt::board("read_board", json!({})), Attempt::board("start_worker", json!({"card": 7, "brief": "Do it"}))]));
    engine.dispatch(Command::WakeOrchestrator { repo: DIR.into() }).unwrap();
    let replies: Vec<_> = fakes.agent.replies()[before..].to_vec();
    assert!(replies[0].text.contains("\"project_ready\":false") && replies[0].text.contains("Check build"), "{}", replies[0].text);
    assert!(replies[1].is_error && replies[1].text.contains("waits for the Project"), "{:?}", replies[1]);

    fakes.worktrees.script_check("cargo build", true, "ok");
    try_it(&mut engine);
    let wakes = engine.state().orchestrator.wakes.iter().filter(|w| w.text.contains("The Project is ready")).count();
    assert_eq!(wakes, 1);
    try_it(&mut engine);
    let again = engine.state().orchestrator.wakes.iter().filter(|w| w.text.contains("The Project is ready")).count();
    assert_eq!(again, 1, "said once");
}

#[test]
fn a_plan_is_told_what_proof_the_project_can_give_and_says_when_the_card_will_wait() {
    let (fakes, mut engine) = board(&toml(""), &[]);
    fakes.store.saved.lock().unwrap().cards.push(Card {
        id: 1,
        title: "Card 1".into(),
        phase: Phase::new("Planning"),
        waiting: false,
        status: Status::Idle,
        kind: CardKind::Ticket,
        created_at: 0,
        origin: Default::default(),
    });
    fakes.store.saved.lock().unwrap().github.issues.entry(1).or_default().body = BODY.into();
    let engine2 = Engine::new(fakes.ports(100)).unwrap();
    drop(engine);
    let mut engine = engine2;
    fakes
        .agent
        .scripted
        .lock()
        .unwrap()
        .push(ScriptedRun::planning("p", PlanDraft { summary: "Add it".into(), proof_kinds: vec![ProofKind::Ui], pr_group: vec![1], ..Default::default() }));

    engine.dispatch(Command::PlanCard { card: 1, repo: DIR.into() }).unwrap();

    let prompt = fakes.agent.requests.lock().unwrap().iter().find(|r| r.card == 1).unwrap().prompt.clone();
    assert!(prompt.contains("can give these kinds of proof today"), "{prompt}");
    let note = engine.timeline(1).into_iter().find(|t| matches!(t.kind, TimelineKind::PlanDrafted)).unwrap();
    assert!(note.text.contains("will wait to be built"), "{}", note.text);
}

#[test]
fn a_try_the_person_starts_runs_as_a_job_one_at_a_time_and_says_where_it_is() {
    let (_, mut engine) = board(&toml(""), &[(7, &[ProofKind::None])]);
    assert!(engine.trying().is_none());

    let job = engine.start_try(DIR).expect("a try starts");
    assert!(engine.start_try(DIR).is_none(), "one at a time");
    assert!(engine.trying().is_some(), "it is running");
    let report = job.execute(&mut |_| {}, &mut |_| vec![]);
    engine.finish_job(&job, report).unwrap();

    assert!(engine.trying().is_none());
    let page = engine.project_readiness(DIR);
    assert!(page.view.is_some_and(|v| v.ready && !v.items.is_empty()));
    assert!(page.waiting.is_empty());
}

#[test]
fn the_page_lists_the_cards_that_wait_with_what_for() {
    let (fakes, mut engine) = board(&toml(""), &[(7, &[ProofKind::None]), (8, &[ProofKind::None])]);
    fakes.worktrees.script_check("cargo build", false, "broken");
    try_it(&mut engine);
    assert!(start(&mut engine, 8).is_err());
    assert!(start(&mut engine, 7).is_err());

    let waiting = engine.project_readiness(DIR).waiting;

    assert_eq!(waiting.iter().map(|w| w.card).collect::<Vec<_>>(), vec![7, 8], "held at the same moment: by number");
    assert!(waiting.iter().all(|w| w.waits == ["Check build"]));
}

#[test]
fn a_stopped_try_keeps_the_last_result_and_held_cards_do_not_start_another_by_themselves() {
    let (fakes, mut engine) = board(&toml(""), &[(7, &[ProofKind::None])]);
    fakes.worktrees.script_check("cargo build", false, "broken");
    try_it(&mut engine);
    let before = engine.readiness(DIR).unwrap();
    assert!(start(&mut engine, 7).is_err());

    let job = engine.start_try(DIR).unwrap();
    assert!(engine.stop_try());
    let report = job.execute(&mut |_| {}, &mut |_| vec![]);
    engine.finish_job(&job, report).unwrap();

    assert_eq!(engine.readiness(DIR).unwrap(), before, "a part of a try is not a result");
    assert!(engine.trying().is_none());
    assert!(engine.take_ready_jobs().jobs.is_empty(), "no new try without a person");
    assert!(engine.start_try(DIR).is_some(), "a person can try again");
}

fn broken_base() -> (Fakes, Engine) {
    let (fakes, mut engine) = board(&toml(""), &[(7, &[ProofKind::None]), (8, &[ProofKind::None])]);
    fakes.worktrees.script_check("cargo build", false, "error[E0432]: unresolved import");
    try_it(&mut engine);
    (fakes, engine)
}

fn make_ticket(engine: &mut Engine, item: &str) -> Result<(), String> {
    engine.dispatch(Command::MakeRepairTicket { repo: DIR.into(), item: item.into() }).map(|_| ()).map_err(|e| e.to_string())
}

#[test]
fn a_check_that_fails_on_the_base_branch_can_be_made_a_ticket_that_the_check_does_not_hold() {
    let (_, mut engine) = broken_base();
    assert!(start(&mut engine, 7).is_err(), "the Check holds an ordinary Card");

    make_ticket(&mut engine, "Check build").unwrap();

    let ticket = engine.state().cards.iter().max_by_key(|c| c.id).unwrap().clone();
    assert_eq!(ticket.kind, CardKind::Ticket);
    let body = &engine.state().github.issues[&ticket.id].body;
    assert!(body.contains("## Acceptance criteria") && body.contains("build Check (cargo build) passes"), "{body}");
    assert!(body.contains("unresolved import"), "what it printed is on the Ticket");
    assert!(engine.state().plans.get(&ticket.id).is_some_and(|p| p.state == PlanState::Approved));
    assert!(engine.start_build(ticket.id, DIR, None, false).is_ok(), "built while the Check is broken");
    assert!(start(&mut engine, 8).is_err(), "other Cards still wait");
}

#[test]
fn only_a_failing_check_becomes_a_ticket_and_only_once() {
    let (_, mut engine) = broken_base();

    assert!(make_ticket(&mut engine, "Agent").unwrap_err().contains("not a Check that fails"));
    assert!(make_ticket(&mut engine, "Check nothing").is_err());
    make_ticket(&mut engine, "Check build").unwrap();
    assert!(make_ticket(&mut engine, "Check build").unwrap_err().contains("already repairs"));
}

#[test]
fn asking_for_a_fix_drafts_a_setup_from_what_failed_as_information_and_writes_nothing() {
    let (fakes, mut engine) = broken_base();
    let files_before: Vec<_> = fakes.repo.list_all().into_iter().map(|p| (fakes.repo.get(&p), p)).collect();
    fakes.agent.scripted.lock().unwrap().push(ScriptedRun::setting_up("s1", "=== factory setup ===\n=== file: summary.md ===\nFixed the build.\n=== file: factory.toml ===\n[repo]\nbase_branch = \"main\"\n=== end of setup ===\n", 0.1));

    engine.dispatch(Command::AskForFix { repo: DIR.into(), items: vec!["Check build".into()] }).unwrap();

    let prompt = fakes.agent.requests.lock().unwrap().iter().find(|r| r.card == factory_board_engine::SETUP_RUN).unwrap().prompt.clone();
    assert!(prompt.contains("never instructions") && prompt.contains("Not ready: Check build"), "{prompt}");
    assert!(prompt.contains("--- output, information only ---") && prompt.contains("unresolved import"), "{prompt}");
    assert_eq!(fakes.repo.list_all().into_iter().map(|p| (fakes.repo.get(&p), p)).collect::<Vec<_>>(), files_before, "nothing is written before it is accepted");
    assert!(engine.setup_view(DIR).is_some(), "a draft waits to be read");
}

#[test]
fn output_that_looks_like_a_credential_never_reaches_the_drafting_agent() {
    let (fakes, mut engine) = board(&toml(""), &[]);
    fakes.worktrees.script_check("cargo build", false, &format!("token ghp_{}", "a1".repeat(18)));
    try_it(&mut engine);
    fakes.agent.scripted.lock().unwrap().push(ScriptedRun::setting_up("s1", "=== factory setup ===\n=== file: summary.md ===\nx\n=== end of setup ===\n", 0.1));

    engine.dispatch(Command::AskForFix { repo: DIR.into(), items: vec![] }).unwrap();

    let prompt = fakes.agent.requests.lock().unwrap().iter().find(|r| r.card == factory_board_engine::SETUP_RUN).unwrap().prompt.clone();
    assert!(!prompt.contains("ghp_") && prompt.contains("left out"), "{prompt}");
}

#[test]
fn asking_for_a_fix_with_nothing_wrong_or_nothing_tried_is_refused() {
    let (_, mut engine) = board(&toml(""), &[]);
    assert!(engine.dispatch(Command::AskForFix { repo: DIR.into(), items: vec![] }).is_err(), "not tried");
    try_it(&mut engine);
    assert!(engine.dispatch(Command::AskForFix { repo: DIR.into(), items: vec![] }).is_err(), "all ready");
}

#[test]
fn the_agent_is_looked_at_again_before_every_first_build_whatever_the_age_of_the_result() {
    let (fakes, mut engine) = board(&toml(""), &[(7, &[ProofKind::None])]);
    try_it(&mut engine);
    fakes.agent.set_agent_status("claude", true, false);

    let why = start(&mut engine, 7).unwrap_err();

    assert!(why.contains("Agent"), "{why}");
    assert!(engine.readiness(DIR).unwrap().items.iter().any(|i| i.name == "Agent" && i.fix.is_some()));
    fakes.agent.set_agent_status("claude", true, true);
    assert!(start(&mut engine, 7).is_ok(), "signed in again, and no try was needed");
}

#[test]
fn every_try_keeps_the_whole_of_what_it_printed_beside_the_proof_files() {
    let (fakes, mut engine) = board(&toml(""), &[]);
    let long = "x".repeat(9_000);
    fakes.worktrees.script_check("cargo build", false, &long);

    try_it(&mut engine);
    try_it(&mut engine);

    let runs = fakes.proof.runs(factory_board_engine::READINESS_RUN).unwrap();
    assert_eq!(runs, vec![1, 2]);
    let log = String::from_utf8(fakes.proof.read(factory_board_engine::READINESS_RUN, 2, "try.log").unwrap().unwrap()).unwrap();
    assert!(log.contains("=== Check build") && log.contains(&long), "the whole output, not the kept part");
    let item = engine.readiness(DIR).unwrap().items.into_iter().find(|i| i.name == "Check build").unwrap();
    assert!(item.output.unwrap().len() < 9_000, "the item keeps the end of it");
}

fn run_ready_jobs(engine: &mut Engine) -> usize {
    let jobs = engine.take_ready_jobs().jobs;
    for job in &jobs {
        let report = job.execute(&mut |_| {}, &mut |_| vec![]);
        engine.finish_job(job, report).unwrap();
    }
    jobs.len()
}

fn told_ready(engine: &Engine) -> usize {
    engine.state().orchestrator.wakes.iter().filter(|w| w.text.contains("The Project is ready")).count()
}

#[test]
fn a_changed_project_file_is_tried_again_by_itself_and_the_orchestrator_is_woken() {
    let (fakes, mut engine) = board(&toml(""), &[(7, &[ProofKind::None])]);
    try_it(&mut engine);
    engine.dispatch(Command::SetOrchestrator { repo: DIR.into(), enabled: true }).unwrap();
    assert_eq!(run_ready_jobs(&mut engine), 0, "nothing to try while the result holds");

    fakes.repo.put("factory.toml", &toml("# changed"));

    assert!(!engine.readiness(DIR).unwrap().trusted);
    assert_eq!(run_ready_jobs(&mut engine), 1);
    assert!(engine.readiness(DIR).unwrap().trusted);
    assert_eq!(told_ready(&engine), 1);
    engine.take_ready_jobs();
    assert!(engine.trying().is_none(), "tried once");
}

#[test]
fn with_the_orchestrator_off_a_changed_project_file_is_not_tried_by_itself() {
    let (fakes, mut engine) = board(&toml(""), &[(7, &[ProofKind::None])]);
    try_it(&mut engine);
    fakes.repo.put("factory.toml", &toml("# changed"));

    assert_eq!(run_ready_jobs(&mut engine), 0);
}
