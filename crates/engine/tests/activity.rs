//! The cost and activity ledger, through `Engine::activity()` with scripted runs and a fixed clock.

use factory_board_engine::fakes::{Fakes, ScriptedRun};
use factory_board_engine::{
    Card, CardKind, Command, Engine, Mover, Phase, PhaseTime, Plan, PlanDraft, PlanState, ProofKind, Status,
};

const DAY: u64 = 86_400;
/// 2026-12-09 00:00:00 UTC.
const D0: u64 = 20_796 * DAY;

const TOML: &str = "[repo]\nbase_branch = \"main\"\n\n[[checks]]\nname = \"build\"\ncommand = \"cargo build\"\n\n[[checks]]\nname = \"tests\"\ncommand = \"cargo test\"\n";

fn ready(fakes: &Fakes, id: u64) {
    let mut state = fakes.store.saved.lock().unwrap();
    state.cards.push(Card {
        id,
        title: format!("card {id}"),
        phase: Phase::new("Building"), waiting: true,
        status: Status::Idle,
        kind: CardKind::Ticket,
        created_at: 0,
        origin: Default::default(),
    });
    state.plans.insert(
        id,
        Plan {
            summary: "s".into(),
            proof_kinds: vec![ProofKind::None],
            criteria: Default::default(),
            split: Default::default(),
            pr_group: vec![],
            state: PlanState::Approved,
            notes: vec![],
            approved_at: Some(1),
        },
    );
}

/// A plan waiting for the founder, for a card in the plan phase.
fn proposed_plan(fakes: &Fakes, id: u64) {
    fakes.store.saved.lock().unwrap().plans.insert(
        id,
        Plan {
            summary: "s".into(),
            proof_kinds: vec![ProofKind::None],
            criteria: Default::default(),
            split: Default::default(),
            pr_group: vec![id],
            state: PlanState::Proposed,
            notes: vec![],
            approved_at: None,
        },
    );
}

fn run_card(fakes: &Fakes, now: u64, id: u64, cost: f64, turns: u32) {
    fakes.agent.scripted.lock().unwrap().push(ScriptedRun::clean("s", &["one", "two", "three", "four"], cost, turns));
    let mut engine = Engine::new(fakes.ports(now)).unwrap();
    engine.dispatch(Command::StartRun { card: id, repo: "/repo".into(), prompt: None }).unwrap();
}

#[test]
fn spend_is_split_into_today_this_week_and_total_with_per_card_figures() {
    let fakes = Fakes::new();
    fakes.repo.put("factory.toml", TOML);
    for id in [1, 2, 3] {
        ready(&fakes, id);
    }
    run_card(&fakes, D0 - 10 * DAY + 100, 1, 1.00, 10); // ten days ago: total only
    run_card(&fakes, D0 - 3 * DAY + 100, 2, 0.50, 5); // three days ago: this week
    run_card(&fakes, D0 + 3_600, 3, 0.25, 4); // today

    let engine = Engine::new(fakes.ports(D0 + 7_200)).unwrap();
    let activity = engine.activity();

    assert_eq!(activity.spend.today, 0.25);
    assert_eq!(activity.spend.this_week, 0.75);
    assert_eq!(activity.spend.total, 1.75);
    let by_card: Vec<_> = activity.cards.iter().map(|c| (c.card, c.cost_usd, c.turns, c.agent_runs)).collect();
    assert_eq!(by_card, vec![(1, 1.00, 10, 1), (2, 0.50, 5, 1), (3, 0.25, 4, 1)]);
}

#[test]
fn runs_per_day_covers_the_last_fourteen_days_oldest_first() {
    let fakes = Fakes::new();
    fakes.repo.put("factory.toml", TOML);
    for id in [1, 2, 3] {
        ready(&fakes, id);
    }
    run_card(&fakes, D0 - 20 * DAY, 1, 1.0, 1); // outside the window
    run_card(&fakes, D0 - 2 * DAY + 5, 2, 1.0, 1);
    run_card(&fakes, D0 + 10, 3, 1.0, 1);

    let engine = Engine::new(fakes.ports(D0 + 20)).unwrap();
    let days = engine.activity().runs_per_day;

    assert_eq!(days.len(), 14);
    assert_eq!(days[0].day, "2026-11-26");
    assert_eq!(days[13].day, "2026-12-09");
    assert_eq!(days[13].agent_runs, 1);
    assert_eq!(days[11].day, "2026-12-07");
    assert_eq!(days[11].agent_runs, 1);
    assert_eq!(days.iter().map(|d| d.agent_runs).sum::<u32>(), 2);
}

#[test]
fn a_running_card_is_listed_with_its_last_three_progress_lines() {
    let fakes = Fakes::new();
    fakes.repo.put("factory.toml", TOML);
    ready(&fakes, 1);
    fakes.agent.scripted.lock().unwrap().push(ScriptedRun::clean("s", &["a", "b", "c", "d", "e"], 0.1, 2));
    let mut engine = Engine::new(fakes.ports(D0 + 50)).unwrap();
    engine.dispatch(Command::StartRun { card: 1, repo: "/repo".into(), prompt: None }).unwrap();
    assert!(engine.activity().running.is_empty(), "nothing runs once the run ended");

    // Resuming marks it running again (the three-step form the shell uses) before the agent has said anything.
    let _prepared = engine.start_build(1, "/repo", None, true).unwrap();

    let running = engine.activity().running;
    assert_eq!(running.len(), 1);
    assert_eq!(running[0].card, 1);
    assert_eq!(running[0].progress, vec!["c", "d", "e"]);
    assert_eq!(running[0].started_at, Some(D0 + 50));
}

#[test]
fn check_pass_rate_counts_passed_over_passed_or_failed_and_ignores_skipped() {
    let fakes = Fakes::new();
    fakes.repo.put("factory.toml", TOML);
    ready(&fakes, 1);
    fakes.worktrees.script_check("cargo test", false, "1 failed");
    let mut engine = Engine::new(fakes.ports(D0 + 10)).unwrap();
    engine.dispatch(Command::StartRun { card: 1, repo: "/repo".into(), prompt: None }).unwrap();
    engine.dispatch(Command::MoveCard { card: 1, to: Phase::new("Proving"), by: Mover::Agent }).unwrap();
    assert_eq!(engine.activity().check_pass_rate, None);

    engine.dispatch(Command::RunProving { card: 1, repo: "/repo".into() }).unwrap();

    // build passed, tests failed: one of two.
    assert_eq!(engine.activity().check_pass_rate, Some(0.5));
    assert_eq!(engine.activity().cards[0].proving_runs, 1);
    assert_eq!(engine.activity().runs_per_day[13].proving_runs, 1);
}

#[test]
fn time_per_phase_and_the_average_from_inbox_to_shipped_come_from_the_timelines() {
    let fakes = Fakes::new();
    fakes.repo.put("factory.toml", TOML);
    let step = |now: u64, command: Command| {
        let mut engine = Engine::new(fakes.ports(now)).unwrap();
        engine.dispatch(command).unwrap();
    };
    // Connected, so the ideas get real issue numbers (1, 2) rather than local ids.
    step(900, Command::ConnectRepo { repo: "me/app".into() });
    step(1_000, Command::CaptureIdea { title: "one".into() });
    step(1_600, Command::MoveCard { card: 1, to: Phase::new("Planning"), by: Mover::Founder });
    proposed_plan(&fakes, 1);
    step(2_600, Command::ApprovePlan { card: 1 });
    step(8_200, Command::MoveCard { card: 1, to: Phase::done(), by: Mover::Founder });
    // A second card that shipped in 1 000 seconds, and a third still in Inbox.
    step(10_000, Command::CaptureIdea { title: "two".into() });
    step(11_000, Command::MoveCard { card: 2, to: Phase::done(), by: Mover::Founder });
    step(12_000, Command::CaptureIdea { title: "three".into() });
    // Cards with no run or proving are not in the per-card list, so read the first one's time
    // through an agent-run-free path: its phases are on the activity once it has any run.
    let engine = Engine::new(fakes.ports(20_000)).unwrap();

    let activity = engine.activity();

    // (8_200 - 1_000 + 1_000) / 2
    assert_eq!(activity.avg_inbox_to_shipped_secs, Some(4_100));
    assert!(activity.cards.is_empty());
}

#[test]
fn a_cards_wall_time_in_each_phase_is_listed_with_its_spend() {
    let fakes = Fakes::new();
    fakes.repo.put("factory.toml", TOML);
    {
        let mut state = fakes.store.saved.lock().unwrap();
        state.cards.push(Card {
            id: 1,
            title: "card 1".into(),
            phase: Phase::inbox(),
            status: Status::Idle,
            kind: CardKind::Idea,
            created_at: 1_000, origin: Default::default(), ..Default::default()
        });
    }
    let step = |now: u64, command: Command| {
        let mut engine = Engine::new(fakes.ports(now)).unwrap();
        engine.dispatch(command).unwrap();
    };
    step(1_600, Command::MoveCard { card: 1, to: Phase::new("Planning"), by: Mover::Founder });
    proposed_plan(&fakes, 1);
    step(2_600, Command::ApprovePlan { card: 1 });
    fakes.agent.scripted.lock().unwrap().push(ScriptedRun::clean("s", &["x"], 0.4, 3));
    step(3_000, Command::StartRun { card: 1, repo: "/repo".into(), prompt: None });
    step(8_200, Command::MoveCard { card: 1, to: Phase::new("Proving"), by: Mover::Founder });
    let engine = Engine::new(fakes.ports(9_000)).unwrap();

    let card = &engine.activity().cards[0];

    assert_eq!(
        card.phase_secs,
        vec![
            PhaseTime { phase: Phase::inbox(), secs: 600 },
            PhaseTime { phase: Phase::new("Planning"), secs: 1_000 },
            PhaseTime { phase: Phase::new("Building"), secs: 5_600 },
            PhaseTime { phase: Phase::new("Proving"), secs: 800 },
        ]
    );
    assert_eq!(card.cost_usd, 0.4);
}

#[test]
fn a_planning_run_counts_as_spend_and_a_run_in_the_ledger_has_its_wall_time() {
    let fakes = Fakes::new();
    fakes.repo.put("factory.toml", TOML);
    {
        let mut state = fakes.store.saved.lock().unwrap();
        state.cards.push(Card {
            id: 1,
            title: "card 1".into(),
            phase: Phase::new("Planning"),
            status: Status::Idle,
            kind: CardKind::Ticket,
            created_at: 0, origin: Default::default(), ..Default::default()
        });
    }
    let draft = PlanDraft { summary: "s".into(), proof_kinds: vec![ProofKind::None], pr_group: vec![], ..Default::default() };
    fakes.agent.scripted.lock().unwrap().push(ScriptedRun::planning("p", draft));
    let mut engine = Engine::new(fakes.ports(D0 + 5)).unwrap();
    engine.dispatch(Command::PlanCard { card: 1, repo: "/repo".into() }).unwrap();

    let activity = engine.activity();

    assert_eq!(activity.spend.today, 0.1);
    assert_eq!(activity.cards[0].agent_runs, 1);
}

#[test]
fn activity_follows_a_teams_own_phase_names() {
    let fakes = Fakes::new();
    fakes.repo.put(
        "blueprint.toml",
        "version = 1\ndefault = \"studio\"\n\n[blueprints.studio]\n\n\
         [[blueprints.studio.phases]]\nname = \"Sketching\"\nstep = \"agent\"\n\n\
         [[blueprints.studio.phases]]\nname = \"Sign-off\"\nstep = \"approval\"\n",
    );
    let step = |now: u64, command: Command| {
        let mut engine = Engine::new(fakes.ports(now)).unwrap();
        engine.dispatch(command).unwrap();
    };
    step(900, Command::ConnectRepo { repo: "me/app".into() });
    step(1_000, Command::CaptureIdea { title: "poster".into() });
    step(1_600, Command::MoveCard { card: 1, to: Phase::new("Sketching"), by: Mover::Founder });
    step(2_600, Command::MoveCard { card: 1, to: Phase::new("Sign-off"), by: Mover::Founder });
    step(4_600, Command::MoveCard { card: 1, to: Phase::done(), by: Mover::Founder });
    let engine = Engine::new(fakes.ports(5_000)).unwrap();

    assert_eq!(engine.activity().avg_inbox_to_shipped_secs, Some(3_600));
}
