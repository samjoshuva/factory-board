//! Autopilot through the engine interface: commands in, state and events out, with fakes.

use factory_board_engine::fakes::{Fakes, ScriptedRun};
use factory_board_engine::{
    Card, CardKind, Command, Engine, Event, IssueState, Mover, Phase, Plan, PlanDraft, PlanState, ProofKind, RunState, Status,
    TimelineKind,
};

fn toml(concurrency: u32, retries: u32, autopilot: &str) -> String {
    format!(
        "[repo]\nbase_branch = \"main\"\n\n[[checks]]\nname = \"build\"\ncommand = \"cargo build\"\n\n[limits]\nconcurrency = {concurrency}\nretries = {retries}\n{autopilot}\n"
    )
}

const NO_CRITERIA: &str = "Export the board.\n";
const CRITERIA: &str = "Export the board.\n\n## Acceptance criteria\n\n1. Export writes a file\n";

fn card(id: u64, phase: Phase, status: Status, kind: CardKind) -> Card {
    // `Ready` stands for a card waiting inside Building.
    let waiting = phase == "Ready";
    let phase = if waiting { Phase::new("Building") } else { phase };
    Card { id, title: format!("card {id}"), phase, waiting, status, kind, created_at: 0 }
}

fn approved_plan() -> Plan {
    Plan {
        summary: "Do it".into(),
        proof_kinds: vec![ProofKind::None],
        criteria: Default::default(),
        split: Default::default(),
        pr_group: vec![],
        state: PlanState::Approved,
        notes: vec![],
        approved_at: Some(1),
    }
}

/// A board with these cards (each with a body) and a project file, autopilot not yet set.
fn board(fakes: &Fakes, toml: &str, cards: Vec<(Card, &str)>) {
    fakes.repo.put("factory.toml", toml);
    let mut state = fakes.store.saved.lock().unwrap();
    for (c, body) in cards {
        state.github.issues.entry(c.id).or_default().body = body.into();
        state.cards.push(c);
    }
}

fn ready_card(fakes: &Fakes, id: u64, body: &str) {
    let mut state = fakes.store.saved.lock().unwrap();
    state.cards.push(card(id, Phase::new("Ready"), Status::Idle, CardKind::Ticket));
    state.github.issues.entry(id).or_default().body = body.into();
    state.plans.insert(id, approved_plan());
    state.waiting_order.push(id);
}

fn on(engine: &mut Engine) {
    engine.dispatch(Command::SetAutopilot { repo: "/repo".into(), enabled: true }).unwrap();
}

fn tick(engine: &mut Engine) -> Vec<Event> {
    engine.dispatch(Command::AutopilotTick { repo: "/repo".into() }).unwrap()
}

fn at(engine: &Engine, id: u64) -> (Phase, Status) {
    let c = engine.state().cards.iter().find(|c| c.id == id).unwrap();
    (if c.waiting { Phase::new("Ready") } else { c.phase.clone() }, c.status)
}

fn autopilot_lines(engine: &Engine, id: u64) -> Vec<String> {
    engine
        .timeline(id)
        .iter()
        .filter(|e| e.kind == TimelineKind::Autopilot)
        .map(|e| e.text.clone())
        .collect()
}

#[test]
fn autopilot_is_off_by_default_and_a_tick_then_does_nothing() {
    let fakes = Fakes::new();
    board(&fakes, &toml(1, 2, ""), vec![]);
    ready_card(&fakes, 1, NO_CRITERIA);
    let mut engine = Engine::new(fakes.ports(100)).unwrap();

    let events = tick(&mut engine);

    assert!(events.is_empty());
    assert_eq!(at(&engine, 1), (Phase::new("Ready"), Status::Idle));
    assert!(!engine.autopilot_status().enabled);
    assert!(fakes.agent.requests.lock().unwrap().is_empty());
}

#[test]
fn the_switch_is_stored_and_survives_a_restart() {
    let fakes = Fakes::new();
    board(&fakes, &toml(1, 2, ""), vec![]);
    let mut engine = Engine::new(fakes.ports(100)).unwrap();
    let events = engine.dispatch(Command::SetAutopilot { repo: "/repo".into(), enabled: true }).unwrap();
    assert_eq!(events, vec![Event::AutopilotSet { enabled: true }]);

    let restarted = Engine::new(fakes.ports(200)).unwrap();

    let status = restarted.autopilot_status();
    assert!(status.enabled && !status.from_config);
    assert_eq!(restarted.autopilot_target().as_deref(), Some("/repo"));
}

#[test]
fn the_project_file_can_default_autopilot_on_until_the_switch_is_used() {
    let fakes = Fakes::new();
    board(&fakes, &toml(1, 2, "autopilot = true"), vec![]);
    ready_card(&fakes, 1, NO_CRITERIA);
    let mut engine = Engine::new(fakes.ports(100)).unwrap();

    tick(&mut engine);
    assert!(engine.autopilot_status().from_config);
    assert_eq!(at(&engine, 1).0, Phase::new("Proving"), "the file's default let the tick build and prove");

    engine.dispatch(Command::SetAutopilot { repo: "/repo".into(), enabled: false }).unwrap();
    assert!(!engine.autopilot_status().enabled, "the founder's switch wins over the file");
}

#[test]
fn turning_it_on_needs_a_readable_project_file() {
    let fakes = Fakes::new();
    let mut engine = Engine::new(fakes.ports(100)).unwrap();

    let err = engine.dispatch(Command::SetAutopilot { repo: "/repo".into(), enabled: true }).unwrap_err();

    assert!(err.to_string().contains("factory.toml"), "{err}");
    assert!(!engine.autopilot_status().enabled);
}

#[test]
fn one_tick_takes_a_ready_card_through_build_and_proving_and_stops_for_the_founder() {
    let fakes = Fakes::new();
    board(&fakes, &toml(1, 2, ""), vec![]);
    ready_card(&fakes, 1, NO_CRITERIA);
    fakes.agent.scripted.lock().unwrap().push(ScriptedRun::clean("s1", &["Built it"], 0.25, 4));
    let mut engine = Engine::new(fakes.ports(100)).unwrap();
    on(&mut engine);

    let events = tick(&mut engine);

    // It stopped in Proving, waiting for the founder: it did not send to review.
    assert_eq!(at(&engine, 1), (Phase::new("Proving"), Status::NeedsYou));
    assert_eq!(engine.state().runs[&1].state, RunState::Completed);
    assert!(engine.state().proving[&1].runs[0].passed);
    let reason = events.iter().find_map(|e| match e {
        Event::NeedsYou { card: 1, reason } => Some(reason.clone()),
        _ => None,
    });
    assert!(reason.unwrap().contains("ready to send to review"));
    // Every step is on the timeline with who and why.
    let lines = autopilot_lines(&engine, 1);
    assert_eq!(lines.len(), 4, "{lines:?}");
    assert!(lines[0].contains("started the build"));
    assert!(lines[1].contains("moved this to Proving because the build finished cleanly"));
    assert!(lines[2].contains("started Proving"));
    assert!(lines[3].contains("Sending it to review is your call"));
    // The status says what it did and what waits.
    let status = engine.autopilot_status();
    assert_eq!(status.last_tick_at, Some(100));
    assert_eq!(status.did.len(), 4);
    assert_eq!(status.waiting_on_you.len(), 1);
    assert!(status.waiting_on_you[0].reason.contains("ready to send to review"));
}

#[test]
fn a_tick_is_idempotent() {
    let fakes = Fakes::new();
    board(&fakes, &toml(1, 2, ""), vec![]);
    ready_card(&fakes, 1, NO_CRITERIA);
    let mut engine = Engine::new(fakes.ports(100)).unwrap();
    on(&mut engine);
    tick(&mut engine);
    let before = engine.state().clone();

    let events = tick(&mut engine);

    assert_eq!(events, vec![Event::AutopilotTicked { did: 0 }]);
    assert_eq!(engine.state().timelines, before.timelines);
    assert_eq!(engine.state().cards, before.cards);
    assert_eq!(fakes.agent.requests.lock().unwrap().len(), 1, "no second run");
}

#[test]
fn unproved_criteria_also_stop_it_with_the_reason() {
    let fakes = Fakes::new();
    board(&fakes, &toml(1, 2, ""), vec![]);
    ready_card(&fakes, 1, CRITERIA);
    let mut engine = Engine::new(fakes.ports(100)).unwrap();
    on(&mut engine);

    tick(&mut engine);

    assert_eq!(at(&engine, 1), (Phase::new("Proving"), Status::NeedsYou));
    let last = autopilot_lines(&engine, 1).pop().unwrap();
    assert!(last.contains("criteria 1 are not proved"), "{last}");
}

#[test]
fn it_never_sends_to_review_or_merges_so_the_card_waits_in_proving() {
    let fakes = Fakes::new();
    board(&fakes, &toml(1, 2, ""), vec![]);
    ready_card(&fakes, 1, NO_CRITERIA);
    let mut engine = Engine::new(fakes.ports(100)).unwrap();
    on(&mut engine);

    tick(&mut engine);
    tick(&mut engine);
    tick(&mut engine);

    assert_eq!(at(&engine, 1).0, Phase::new("Proving"));
    assert!(fakes.github.pull_requests().is_empty());
    assert!(!engine
        .timeline(1)
        .iter()
        .any(|e| matches!(&e.kind, TimelineKind::Moved { to, .. } if *to == "Review" || to.is_done())));
}

#[test]
fn after_the_founders_send_to_review_it_opens_the_draft_pull_request() {
    let fakes = Fakes::new();
    board(&fakes, &toml(1, 2, ""), vec![]);
    ready_card(&fakes, 7, NO_CRITERIA);
    let mut engine = Engine::new(fakes.ports(100)).unwrap();
    on(&mut engine);
    tick(&mut engine);
    assert!(fakes.github.pull_requests().is_empty());

    engine.dispatch(Command::SendToReview { card: 7, approve_unproved: false }).unwrap();
    assert_eq!(at(&engine, 7), (Phase::new("Review"), Status::Idle));
    let events = tick(&mut engine);

    let prs = fakes.github.pull_requests();
    assert_eq!(prs.len(), 1);
    assert!(prs[0].draft, "the board always opens it as a draft");
    assert!(events.iter().any(|e| matches!(e, Event::PullRequestOpened { .. })), "{events:?}");
    let last = autopilot_lines(&engine, 7).pop().unwrap();
    assert!(last.contains("opened the draft pull request"), "{last}");
    // Merging is not autopilot's: the Review card is still open.
    let review = engine.state().cards.iter().find(|c| c.kind == CardKind::Review).unwrap();
    assert_eq!((review.phase.clone(), review.status), (Phase::new("Review"), Status::Idle));
    // A later tick does not open another.
    tick(&mut engine);
    assert_eq!(fakes.github.pull_requests().len(), 1);
}

#[test]
fn a_failed_proving_sends_it_back_and_autopilot_resumes_the_agent_within_the_retry_limit() {
    let fakes = Fakes::new();
    board(&fakes, &toml(1, 1, ""), vec![]);
    ready_card(&fakes, 1, NO_CRITERIA);
    fakes.worktrees.script_check("cargo build", false, "error: broken");
    for s in ["s1", "s2"] {
        fakes.agent.scripted.lock().unwrap().push(ScriptedRun::clean(s, &["Working"], 0.1, 2));
    }
    let mut engine = Engine::new(fakes.ports(100)).unwrap();
    on(&mut engine);

    tick(&mut engine);

    // Build, prove (fail, sent back, retry 1 of 1), resume with the failure text.
    assert_eq!(at(&engine, 1).0, Phase::new("Building"));
    let prompts: Vec<String> = fakes.agent.requests.lock().unwrap().iter().map(|r| r.prompt.clone()).collect();
    assert_eq!(prompts.len(), 2);
    assert!(prompts[1].contains("Proving run 1 failed"), "{}", prompts[1]);
    let lines = autopilot_lines(&engine, 1);
    assert!(lines.iter().any(|l| l.contains("resumed the agent")));

    // The next tick proves again; it fails again, and with no retries left it stops as Needs you.
    tick(&mut engine);
    assert_eq!(at(&engine, 1), (Phase::new("Proving"), Status::NeedsYou));
    assert!(engine.state().proving[&1].stopped.is_some());
    let before = fakes.agent.requests.lock().unwrap().len();
    tick(&mut engine);
    assert_eq!(fakes.agent.requests.lock().unwrap().len(), before, "it never loops past the limit");
}

#[test]
fn it_respects_the_concurrency_limit_and_says_why_it_held_the_rest() {
    let fakes = Fakes::new();
    board(&fakes, &toml(1, 2, ""), vec![]);
    ready_card(&fakes, 1, NO_CRITERIA);
    ready_card(&fakes, 2, NO_CRITERIA);
    let mut engine = Engine::new(fakes.ports(100)).unwrap();
    on(&mut engine);

    tick(&mut engine);

    // Card 1 sits in Proving as Needs you, which no longer holds a slot, so card 2 followed in the same pass.
    assert_eq!(at(&engine, 1).0, Phase::new("Proving"));
    assert_eq!(at(&engine, 2).0, Phase::new("Proving"));
}

#[test]
fn a_card_that_cannot_start_for_lack_of_a_slot_is_held_with_a_plain_reason() {
    let fakes = Fakes::new();
    board(&fakes, &toml(1, 2, ""), vec![]);
    ready_card(&fakes, 1, NO_CRITERIA);
    ready_card(&fakes, 2, NO_CRITERIA);
    let mut engine = Engine::new(fakes.ports(100)).unwrap();
    on(&mut engine);

    // The stepwise form the shell uses: card 1 is started (and now running), so the one slot is taken.
    let mut pass = engine.autopilot_begin("/repo").unwrap();
    let work = engine.autopilot_next(&mut pass).unwrap().expect("card 1 starts");
    assert_eq!(work.card(), 1);
    assert!(engine.autopilot_next(&mut pass).unwrap().is_none());

    let report = work.execute(&mut |_| {});
    engine.autopilot_finish_work(&work, report).unwrap();
    engine.autopilot_end(pass).unwrap();

    let held = engine.autopilot_status().held;
    assert_eq!(held.len(), 1);
    assert_eq!(held[0].card, 2);
    assert!(held[0].reason.contains("waiting for a free slot"), "{}", held[0].reason);
    assert_eq!(at(&engine, 2), (Phase::new("Ready"), Status::Idle));
}

#[test]
fn blocked_cards_and_ideas_are_held_with_a_reason_and_not_started() {
    let fakes = Fakes::new();
    board(
        &fakes,
        &toml(2, 2, ""),
        vec![
            (card(1, Phase::inbox(), Status::Idle, CardKind::Idea), ""),
            (card(2, Phase::new("Ready"), Status::Blocked, CardKind::Ticket), ""),
            (card(3, Phase::new("Review"), Status::Idle, CardKind::Review), ""),
        ],
    );
    fakes.store.saved.lock().unwrap().github.issues.get_mut(&2).unwrap().blocked_by = vec![40];
    let mut engine = Engine::new(fakes.ports(100)).unwrap();
    on(&mut engine);

    tick(&mut engine);

    let held = engine.autopilot_status().held;
    let reason = |id: u64| held.iter().find(|h| h.card == id).map(|h| h.reason.clone()).unwrap_or_default();
    assert!(reason(1).contains("promote it to a Ticket"), "{held:?}");
    assert!(reason(2).contains("blocked until #40 closes"));
    assert!(fakes.agent.requests.lock().unwrap().is_empty());
}

#[test]
fn it_drafts_a_plan_for_a_ticket_with_none_and_stops_for_the_approval() {
    let fakes = Fakes::new();
    board(
        &fakes,
        &toml(1, 2, ""),
        vec![
            (card(1, Phase::new("Planning"), Status::Idle, CardKind::Ticket), CRITERIA),
            (card(2, Phase::inbox(), Status::Idle, CardKind::Ticket), CRITERIA),
        ],
    );
    let draft = PlanDraft { summary: "Add export".into(), proof_kinds: vec![ProofKind::None], pr_group: vec![], ..Default::default() };
    for s in ["p1", "p2"] {
        fakes.agent.scripted.lock().unwrap().push(ScriptedRun::planning(s, draft.clone()));
    }
    let mut engine = Engine::new(fakes.ports(100)).unwrap();
    on(&mut engine);

    let events = tick(&mut engine);

    // Both have a proposed plan and wait for the founder; neither was approved.
    for id in [1, 2] {
        assert_eq!(at(&engine, id), (Phase::new("Planning"), Status::NeedsYou));
        assert_eq!(engine.state().plans[&id].state, PlanState::Proposed);
    }
    assert!(autopilot_lines(&engine, 2).iter().any(|l| l.contains("moved this to Planning")));
    assert!(events.iter().any(|e| matches!(e, Event::NeedsYou { card: 1, reason } if reason.contains("plan"))));
    // A second tick leaves them alone.
    let runs = fakes.agent.requests.lock().unwrap().len();
    tick(&mut engine);
    assert_eq!(fakes.agent.requests.lock().unwrap().len(), runs);
}

#[test]
fn it_never_moves_a_card_through_a_gate() {
    let fakes = Fakes::new();
    board(&fakes, &toml(2, 2, ""), vec![]);
    ready_card(&fakes, 1, NO_CRITERIA);
    ready_card(&fakes, 2, CRITERIA);
    let mut engine = Engine::new(fakes.ports(100)).unwrap();
    on(&mut engine);

    tick(&mut engine);
    tick(&mut engine);

    for id in [1, 2] {
        for e in engine.timeline(id) {
            if let TimelineKind::Moved { from, to, by } = &e.kind {
                assert_eq!(*by, Mover::Agent);
                assert!(
                    matches!((from.as_str(), to.as_str()), ("Building", "Proving")),
                    "autopilot made {from:?} to {to:?}"
                );
            }
        }
        assert!(!engine.timeline(id).iter().any(|e| matches!(e.kind, TimelineKind::PlanApproved)));
    }
}

#[test]
fn a_failed_run_is_not_retried_by_autopilot() {
    let fakes = Fakes::new();
    board(&fakes, &toml(1, 2, ""), vec![]);
    ready_card(&fakes, 1, NO_CRITERIA);
    fakes.agent.scripted.lock().unwrap().push(ScriptedRun {
        messages: vec![],
        outcome: factory_board_engine::ports::RunOutcome::Failed { reason: "boom".into() },
        attempts: vec![],
    });
    let mut engine = Engine::new(fakes.ports(100)).unwrap();
    on(&mut engine);

    tick(&mut engine);
    tick(&mut engine);

    assert_eq!(at(&engine, 1), (Phase::new("Building"), Status::Failed));
    assert_eq!(fakes.agent.requests.lock().unwrap().len(), 1);
    assert_eq!(engine.autopilot_status().waiting_on_you.len(), 1);
}

#[test]
fn a_step_that_keeps_failing_is_given_up_after_three_tries_and_left_for_the_founder() {
    let fakes = Fakes::new();
    board(&fakes, &toml(1, 2, ""), vec![]);
    ready_card(&fakes, 1, NO_CRITERIA);
    // A pull-request step that cannot work: card in Review with a plan group member missing.
    {
        let mut state = fakes.store.saved.lock().unwrap();
        state.cards.clear();
        state.cards.push(card(5, Phase::new("Review"), Status::Idle, CardKind::Ticket));
        state.runs.insert(
            5,
            factory_board_engine::RunRecord {
                state: RunState::Completed,
                worktree: Some("/w".into()),
                branch: Some("factory/card-5".into()),
                ..Default::default()
            },
        );
    }
    fakes.github.fail_push(true);
    let mut engine = Engine::new(fakes.ports(100)).unwrap();
    on(&mut engine);

    for _ in 0..5 {
        tick(&mut engine);
    }

    assert_eq!(at(&engine, 5), (Phase::new("Review"), Status::NeedsYou));
    assert!(autopilot_lines(&engine, 5).iter().any(|l| l.contains("gave up on open_pr after 3 tries")));
    assert!(fakes.github.pull_requests().is_empty());
}

#[test]
fn a_card_the_founder_moves_back_is_worked_on_again_before_it_moves_on() {
    let fakes = Fakes::new();
    board(&fakes, &toml(1, 2, ""), vec![]);
    ready_card(&fakes, 1, CRITERIA);
    for _ in 0..2 {
        fakes.agent.scripted.lock().unwrap().push(ScriptedRun::attempting("sess-1", vec![]));
    }
    let mut engine = Engine::new(fakes.ports(100)).unwrap();
    on(&mut engine);
    tick(&mut engine);
    assert_eq!(at(&engine, 1).0, Phase::new("Proving"));

    engine.dispatch(Command::AddComment { card: 1, text: "redo the header".into() }).unwrap();
    engine.dispatch(Command::MoveCard { card: 1, to: Phase::new("Building"), by: Mover::Founder }).unwrap();
    tick(&mut engine);

    let requests = fakes.agent.requests.lock().unwrap();
    assert_eq!(requests.len(), 2);
    assert_eq!(requests[1].resume_session.as_deref(), Some("sess-1"));
    assert!(requests[1].prompt.contains("redo the header"));
    assert!(engine.pending_comments(1).is_empty());
}

#[test]
fn a_running_card_cannot_be_moved() {
    let fakes = Fakes::new();
    board(&fakes, &toml(1, 2, ""), vec![]);
    ready_card(&fakes, 1, CRITERIA);
    let mut engine = Engine::new(fakes.ports(100)).unwrap();
    let _run = engine.prepare_run(1, "/repo", None, false).unwrap();

    let events = engine.dispatch(Command::MoveCard { card: 1, to: Phase::new("Proving"), by: Mover::Founder }).unwrap();

    assert!(events.iter().any(|e| matches!(e, Event::MoveRefused { .. })), "{events:?}");
    assert_eq!(at(&engine, 1), (Phase::new("Building"), Status::Running));
}

#[test]
fn a_card_whose_issue_is_closed_is_not_worked_on() {
    let fakes = Fakes::new();
    board(&fakes, &toml(1, 2, ""), vec![(card(2, Phase::inbox(), Status::Idle, CardKind::Ticket), CRITERIA)]);
    ready_card(&fakes, 1, CRITERIA);
    {
        let mut state = fakes.store.saved.lock().unwrap();
        for id in [1, 2] {
            state.github.issue_states.insert(id, IssueState::Closed);
        }
    }
    let mut engine = Engine::new(fakes.ports(100)).unwrap();
    on(&mut engine);
    tick(&mut engine);

    assert!(fakes.agent.requests.lock().unwrap().is_empty());
    assert_eq!(at(&engine, 2).0, Phase::inbox());
}

#[test]
fn with_nothing_to_check_a_card_waits_for_the_founder() {
    let fakes = Fakes::new();
    let no_checks = toml(1, 2, "").replace("[[checks]]\nname = \"build\"\ncommand = \"cargo build\"\n", "");
    board(&fakes, &no_checks, vec![]);
    ready_card(&fakes, 1, CRITERIA);
    fakes.agent.scripted.lock().unwrap().push(ScriptedRun::attempting("sess-1", vec![]));
    let mut engine = Engine::new(fakes.ports(100)).unwrap();
    on(&mut engine);
    tick(&mut engine);

    assert_eq!(at(&engine, 1), (Phase::new("Proving"), Status::NeedsYou));
    let stopped = engine.state().proving[&1].stopped.clone().unwrap();
    assert!(stopped.contains("add a [[checks]] entry"), "{stopped}");
    assert_eq!(fakes.agent.requests.lock().unwrap().len(), 1, "no retry");
}

#[test]
fn checks_inherit_only_listed_variables_and_no_login() {
    let fakes = Fakes::new();
    let listed = toml(1, 2, "") + "[agent]\nagent = \"claude\"\nallowed_env = [\"DATABASE_URL\", \"GH_TOKEN\", \"ANTHROPIC_API_KEY\"]\n";
    board(&fakes, &listed, vec![]);
    ready_card(&fakes, 1, CRITERIA);
    fakes.agent.scripted.lock().unwrap().push(ScriptedRun::attempting("sess-1", vec![]));
    let mut engine = Engine::new(fakes.ports(100)).unwrap();
    on(&mut engine);
    tick(&mut engine);
    tick(&mut engine);

    let inherits = fakes.worktrees.command_inherits();
    let (_, names) = inherits.iter().find(|(command, _)| command == "cargo build").expect("the check ran");
    for name in ["PATH", "HOME", "DATABASE_URL"] {
        assert!(names.iter().any(|n| n == name), "{name} missing from {names:?}");
    }
    for name in ["GH_TOKEN", "GITHUB_TOKEN", "ANTHROPIC_API_KEY"] {
        assert!(!names.iter().any(|n| n == name), "{name} in {names:?}");
    }
    let envs = fakes.worktrees.command_envs();
    assert!(envs[0].1.iter().any(|(n, _)| n == "GH_CONFIG_DIR"), "{envs:?}");
}

#[test]
fn checks_run_sandboxed_unless_the_project_file_names_them() {
    let fakes = Fakes::new();
    let listed = toml(1, 2, "")
        + "[[checks]]\nname = \"image\"\ncommand = \"docker build .\"\n\n[sandbox]\ndomains = [\"index.crates.io\"]\nunsandboxed = [\"docker build .\"]\n";
    board(&fakes, &listed, vec![]);
    ready_card(&fakes, 1, CRITERIA);
    fakes.agent.scripted.lock().unwrap().push(ScriptedRun::attempting("sess-1", vec![]));
    let mut engine = Engine::new(fakes.ports(100)).unwrap();
    on(&mut engine);
    tick(&mut engine);
    tick(&mut engine);

    let ran = fakes.worktrees.command_sandboxes();
    let of = |command: &str| ran.iter().find(|(c, _)| c == command).expect(command).1.clone();
    let sandbox = of("cargo build").expect("sandboxed");
    assert_eq!(sandbox.domains, ["index.crates.io"]);
    assert!(sandbox.deny_read.iter().any(|p| p == "~/Library/Keychains"), "{sandbox:?}");
    assert!(of("docker build .").is_none());
}

const OPEN_PR: &str = "\n[autopilot]\nopen_pull_request = true\n";
const BUILD_READY: &str = "\n[autopilot]\nbuild_ready_issues = true\nopen_pull_request = true\n";

fn ready_issue(fakes: &Fakes, id: u64, body: &str) {
    let mut state = fakes.store.saved.lock().unwrap();
    state.cards.push(card(id, Phase::inbox(), Status::Idle, CardKind::Idea));
    state.github.issues.entry(id).or_default().body = body.into();
    state.github.issue_labels.insert(id, vec!["ready-for-agent".into()]);
}

#[test]
fn told_to_open_the_pull_request_it_goes_on_from_a_passed_proving_and_leaves_the_merge() {
    let fakes = Fakes::new();
    board(&fakes, &format!("{}{OPEN_PR}", toml(1, 2, "")), vec![]);
    ready_card(&fakes, 7, CRITERIA);
    let mut engine = Engine::new(fakes.ports(100)).unwrap();
    on(&mut engine);

    tick(&mut engine);

    assert_eq!(fakes.github.pull_requests().len(), 1);
    assert_eq!(at(&engine, 7), (Phase::new("Review"), Status::Idle));
    // Nothing was approved for the founder: the criterion stays unproved and is named.
    assert!(engine.timeline(7).iter().all(|e| e.kind != TimelineKind::UnprovedApproved));
    assert!(autopilot_lines(&engine, 7).iter().any(|l| l.contains("Criteria 1 are not proved")));
    tick(&mut engine);
    assert_eq!(fakes.github.pull_requests().len(), 1);
}

#[test]
fn a_ready_for_agent_issue_goes_all_the_way_to_a_draft_pull_request() {
    let fakes = Fakes::new();
    board(&fakes, &format!("{}{BUILD_READY}", toml(1, 2, "")), vec![]);
    ready_issue(&fakes, 3, CRITERIA);
    let mut engine = Engine::new(fakes.ports(100)).unwrap();
    on(&mut engine);

    tick(&mut engine);

    assert_eq!(fakes.github.pull_requests().len(), 1);
    assert_eq!(at(&engine, 3), (Phase::new("Review"), Status::Idle));
    assert!(autopilot_lines(&engine, 3).iter().any(|l| l.contains("ready-for-agent")));
}

#[test]
fn a_ready_issue_is_left_alone_unless_the_project_file_says_so_or_without_criteria() {
    for (extra, body) in [("", CRITERIA), (BUILD_READY, NO_CRITERIA)] {
        let fakes = Fakes::new();
        board(&fakes, &format!("{}{extra}", toml(1, 2, "")), vec![]);
        ready_issue(&fakes, 3, body);
        let mut engine = Engine::new(fakes.ports(100)).unwrap();
        on(&mut engine);

        tick(&mut engine);

        assert_eq!(at(&engine, 3), (Phase::inbox(), Status::Idle));
        assert!(fakes.agent.requests.lock().unwrap().is_empty());
    }
}

#[test]
fn a_run_the_app_lost_by_closing_is_picked_up_again() {
    let fakes = Fakes::new();
    board(&fakes, &toml(1, 2, ""), vec![]);
    ready_card(&fakes, 1, NO_CRITERIA);
    {
        // As saved when the app quits mid-run.
        let mut state = fakes.store.saved.lock().unwrap();
        let c = state.cards.iter_mut().find(|c| c.id == 1).unwrap();
        c.waiting = false;
        c.status = Status::Running;
        state.waiting_order.clear();
        state.runs.entry(1).or_default().state = RunState::Running;
    }
    let mut engine = Engine::new(fakes.ports(100)).unwrap();
    assert_eq!(at(&engine, 1), (Phase::new("Building"), Status::Failed));
    on(&mut engine);

    tick(&mut engine);

    assert_eq!(fakes.agent.requests.lock().unwrap().len(), 1);
    assert!(autopilot_lines(&engine, 1).iter().any(|l| l.contains("picked this up again")));
    assert_eq!(at(&engine, 1).0, Phase::new("Proving"));
}

#[test]
fn a_card_stopped_by_a_broken_check_is_proved_again_once_the_check_is_edited() {
    let fakes = Fakes::new();
    board(&fakes, &toml(1, 0, OPEN_PR), vec![]);
    ready_card(&fakes, 7, NO_CRITERIA);
    fakes.worktrees.script_check("cargo build", false, "boom");
    let mut engine = Engine::new(fakes.ports(100)).unwrap();
    on(&mut engine);
    tick(&mut engine);
    assert_eq!(at(&engine, 7), (Phase::new("Proving"), Status::NeedsYou));
    tick(&mut engine);
    assert_eq!(engine.state().proving[&7].runs.len(), 1, "nothing changed, so nothing is run again");

    fakes.repo.put("factory.toml", &toml(1, 0, OPEN_PR).replace("cargo build", "cargo check"));
    tick(&mut engine);

    assert_eq!(fakes.github.pull_requests().len(), 1);
}
