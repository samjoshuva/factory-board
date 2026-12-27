//! How often a Card waited on the founder, and what a delivered Card costs and takes. Through
//! `dispatch`, with the fakes.

use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Arc;

use factory_board_engine::fakes::{Fakes, ScriptedRun};
use factory_board_engine::ports::Clock;
use factory_board_engine::{
    Card, CardKind, Command, CriterionPlan, Engine, IssueMirror, Mover, Phase, PlanDraft, ProofKind, Status, StopKind,
    LOCAL_ID_BASE,
};

/// A clock the test moves.
#[derive(Default)]
struct Time(AtomicU64);

impl Clock for Time {
    fn now_unix(&self) -> u64 {
        self.0.load(Ordering::SeqCst)
    }
}

impl Time {
    fn advance(&self, secs: u64) {
        self.0.fetch_add(secs, Ordering::SeqCst);
    }
}

const CARD: u64 = LOCAL_ID_BASE + 1;
const OTHER: u64 = LOCAL_ID_BASE + 2;
const TOML: &str = "[repo]\nbase_branch = \"main\"\n\n[[checks]]\nname = \"tests\"\ncommand = \"cargo test\"\n";

fn card(id: u64) -> Card {
    Card {
        id,
        title: format!("Card {id}"),
        phase: Phase::new("Plan"),
        waiting: false,
        status: Status::Idle,
        kind: CardKind::Ticket,
        created_at: 0,
        origin: Default::default(),
    }
}

fn board() -> (Fakes, Arc<Time>, Engine) {
    let fakes = Fakes::new();
    fakes.repo.put("factory.toml", TOML);
    {
        let mut state = fakes.store.saved.lock().unwrap();
        for id in [CARD, OTHER] {
            state.github.local_cards.push(id);
            state.github.issues.insert(id, IssueMirror { body: "## Acceptance criteria\n1. It works\n".into(), ..Default::default() });
            state.cards.push(card(id));
        }
    }
    fakes.agent.reviewer_finds_nothing();
    let time = Arc::new(Time(AtomicU64::new(1_000)));
    let mut ports = fakes.ports(0);
    ports.clock = time.clone();
    (fakes, time, Engine::new(ports).unwrap())
}

/// A planning run, which costs $0.10.
fn plan(fakes: &Fakes, engine: &mut Engine, card: u64) {
    let draft = PlanDraft {
        summary: "Do it".into(),
        proof_kinds: vec![ProofKind::None],
        criteria: vec![CriterionPlan { number: 1, proof: ProofKind::None, recipe: None, page: None }],
        ..Default::default()
    };
    fakes.agent.scripted.lock().unwrap().push(ScriptedRun::planning("p", draft));
    engine.dispatch(Command::PlanCard { card, repo: "/repo".into() }).unwrap();
}

fn kinds(engine: &Engine) -> Vec<StopKind> {
    engine.card_page(CARD).unwrap().stops.iter().map(|s| s.kind).collect()
}

/// Two plan approvals, one environment problem, then delivery.
fn delivered(fakes: &Fakes, time: &Time, engine: &mut Engine) {
    plan(fakes, engine, CARD);
    time.advance(60);
    engine.dispatch(Command::DenyPlan { card: CARD, note: "again".into() }).unwrap();
    plan(fakes, engine, CARD);
    time.advance(30);
    engine.dispatch(Command::ApprovePlan { card: CARD }).unwrap();
    fakes.agent.scripted.lock().unwrap().push(ScriptedRun::clean("s", &["Built it"], 0.5, 3));
    engine.dispatch(Command::StartRun { card: CARD, repo: "/repo".into(), prompt: None }).unwrap();
    engine.dispatch(Command::MoveCard { card: CARD, to: Phase::new("Checks"), by: Mover::Agent }).unwrap();
    fakes.worktrees.script_unstartable("cargo test");
    engine.dispatch(Command::RunProving { card: CARD, repo: "/repo".into() }).unwrap();
    time.advance(120);
    fakes.worktrees.script_check("cargo test", true, "ok");
    engine.dispatch(Command::RunProving { card: CARD, repo: "/repo".into() }).unwrap();
    engine.dispatch(Command::SendToReview { card: CARD, approve_unproved: true }).unwrap();
    time.advance(10);
    engine.dispatch(Command::MergeLocally { card: CARD, repo: "/repo".into() }).unwrap();
}

#[test]
fn every_wait_on_the_founder_is_counted_once_with_how_long_it_lasted() {
    let (fakes, time, mut engine) = board();

    delivered(&fakes, &time, &mut engine);

    let stops = engine.card_page(CARD).unwrap().stops;
    let of = |k: StopKind| stops.iter().filter(|s| s.kind == k).map(|s| s.waited_secs).collect::<Vec<_>>();
    assert_eq!(of(StopKind::PlanApproval), vec![60, 30], "{stops:?}");
    assert_eq!(of(StopKind::Environment), vec![120], "{stops:?}");
    assert_eq!(of(StopKind::Merge), vec![10], "{stops:?}");
    assert!(stops.iter().all(|s| !s.open), "{stops:?}");
}

#[test]
fn a_stop_stays_open_and_keeps_counting_until_the_card_moves_on() {
    let (fakes, time, mut engine) = board();
    plan(&fakes, &mut engine, CARD);
    time.advance(500);

    let stops = engine.card_page(CARD).unwrap().stops;

    assert_eq!(kinds(&engine), vec![StopKind::PlanApproval]);
    assert!(stops[0].open);
    assert_eq!(stops[0].waited_secs, 500);
}

#[test]
fn an_undelivered_card_adds_its_cost_but_not_a_delivery() {
    let (fakes, time, mut engine) = board();
    delivered(&fakes, &time, &mut engine);
    plan(&fakes, &mut engine, OTHER);

    let figures = engine.delivery_figures(Some(7));

    assert_eq!(figures.delivered, 1);
    assert!((figures.cost_usd - 0.8).abs() < 1e-9, "{figures:?}");
    assert_eq!(figures.cost_per_delivered_usd, Some(figures.cost_usd));
    assert_eq!(figures.avg_secs_to_delivered, Some(1_220));
    assert_eq!(figures.stops, 6, "five on the delivered card (one of them sending it to review), one on the other: {figures:?}");
    assert_eq!(figures.stops_per_delivered, Some(6.0));
    assert_eq!(figures.kinds[0].kind, StopKind::PlanApproval);
    assert_eq!(figures.kinds[0].count, 3);
}

#[test]
fn a_range_that_delivered_nothing_has_no_per_card_figures() {
    let (fakes, time, mut engine) = board();
    delivered(&fakes, &time, &mut engine);
    time.advance(40 * 86_400);

    let figures = engine.delivery_figures(Some(30));

    assert_eq!((figures.delivered, figures.stops), (0, 0));
    assert_eq!(figures.cost_per_delivered_usd, None);
    assert_eq!(figures.stops_per_delivered, None);
    assert_eq!(engine.delivery_figures(None).delivered, 1);
}
