//! The cost and activity ledger, through `Engine::activity()` with scripted runs and a fixed clock.

use factory_board_engine::fakes::{Fakes, ScriptedRun};
use factory_board_engine::{
    Card, CardKind, Command, Engine, Mover, Phase, Plan, PlanDraft, PlanState, ProofKind, Status,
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
        phase: Phase::new("Build"), waiting: true,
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
            decisions: vec![], pr_group: vec![],
            state: PlanState::Approved,
            notes: vec![],
            approved_at: Some(1),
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
fn a_running_card_is_listed_with_when_it_started() {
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
    assert_eq!(running[0].started_at, Some(D0 + 50));
}

#[test]
fn a_cards_proving_runs_are_counted() {
    let fakes = Fakes::new();
    fakes.repo.put("factory.toml", TOML);
    ready(&fakes, 1);
    fakes.worktrees.script_check("cargo test", false, "1 failed");
    let mut engine = Engine::new(fakes.ports(D0 + 10)).unwrap();
    engine.dispatch(Command::StartRun { card: 1, repo: "/repo".into(), prompt: None }).unwrap();
    engine.dispatch(Command::MoveCard { card: 1, to: Phase::new("Checks"), by: Mover::Agent }).unwrap();

    engine.dispatch(Command::RunProving { card: 1, repo: "/repo".into() }).unwrap();

    assert_eq!(engine.activity().cards[0].proving_runs, 1);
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
            phase: Phase::new("Plan"),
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
