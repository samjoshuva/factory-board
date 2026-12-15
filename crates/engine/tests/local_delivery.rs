//! Delivery with no GitHub repo: the founder's approval merges the card's branch into the local
//! base branch. Through `dispatch`, with fake worktrees.

use factory_board_engine::fakes::{Attempt, Fakes, ScriptedRun};
use serde_json::json;
use factory_board_engine::{
    CriterionPlan, Verdict,
    Card, CardKind, Command, Engine, EngineError, Event, IssueMirror, Mover, Phase, Plan, PlanState, Status,
    ProofKind, TimelineKind, LOCAL_ID_BASE,
};

const CARD: u64 = LOCAL_ID_BASE + 1;

fn toml(method: &str) -> String {
    format!(
        "[repo]\nbase_branch = \"main\"\n\n[repo.merge_method]\nmain = \"{method}\"\n\n[[checks]]\nname = \"tests\"\ncommand = \"cargo test\"\n\n[limits]\nretries = 2\n"
    )
}

/// A local ticket, captured with no repo connected, waiting to be built.
fn board(fakes: &Fakes, method: &str) -> Engine {
    fakes.repo.put("factory.toml", &toml(method));
    {
        let mut state = fakes.store.saved.lock().unwrap();
        state.github.local_cards.push(CARD);
        state.github.issues.insert(
            CARD,
            IssueMirror { body: "## Acceptance criteria\n1. It works\n".into(), ..Default::default() },
        );
        state.cards.push(Card {
            id: CARD,
            title: "Fix the greeting".into(),
            phase: Phase::new("Building"),
            waiting: true,
            status: Status::Idle,
            kind: CardKind::Ticket,
            created_at: 0, origin: Default::default(),
        });
        state.plans.insert(
            CARD,
            Plan {
                summary: "Fix it".into(),
                proof_kinds: vec![],
                criteria: Default::default(),
                split: Default::default(),
                pr_group: vec![],
                state: PlanState::Approved,
                notes: vec![],
                approved_at: Some(1),
            },
        );
    }
    fakes.agent.reviewer_finds_nothing();
    Engine::new(fakes.ports(100)).unwrap()
}

fn in_review(fakes: &Fakes, method: &str) -> Engine {
    let mut engine = board(fakes, method);
    fakes.agent.scripted.lock().unwrap().push(ScriptedRun::clean("s", &["Built it"], 0.1, 3));
    engine.dispatch(Command::StartRun { card: CARD, repo: "/repo".into(), prompt: None }).unwrap();
    engine.dispatch(Command::MoveCard { card: CARD, to: Phase::new("Proving"), by: Mover::Agent }).unwrap();
    engine.dispatch(Command::RunProving { card: CARD, repo: "/repo".into() }).unwrap();
    engine.dispatch(Command::SendToReview { card: CARD, approve_unproved: true }).unwrap();
    engine
}

fn merge(engine: &mut Engine) -> Result<Vec<Event>, EngineError> {
    engine.dispatch(Command::MergeLocally { card: CARD, repo: "/repo".into() })
}

#[test]
fn the_founders_merge_puts_the_branch_on_the_local_base_and_finishes_the_card() {
    for method in ["squash", "merge", "rebase"] {
        let fakes = Fakes::new();
        let mut engine = in_review(&fakes, method);
        assert!(engine.card_page(CARD).unwrap().local_merge);
        assert!(fakes.worktrees.base_merges().is_empty(), "nothing merges before the founder asks");

        merge(&mut engine).unwrap();

        assert_eq!(fakes.worktrees.base_merges(), vec![format!("factory/card-L-1 into main ({method})")]);
        let page = engine.card_page(CARD).unwrap();
        assert_eq!(page.card.phase, Phase::done());
        assert!(!page.local_merge);
        assert!(page.timeline.iter().any(|e| e.kind == TimelineKind::MergedLocally));
        assert!(engine.state().github.outbox.is_empty());
        assert!(fakes.worktrees.worktrees().is_empty(), "the worktree is freed");
    }
}

#[test]
fn a_merge_git_refuses_is_recorded_and_changes_nothing() {
    let fakes = Fakes::new();
    let mut engine = in_review(&fakes, "squash");
    fakes.worktrees.conflict_on("factory/card-L-1");

    let events = merge(&mut engine).unwrap();

    assert!(events.iter().any(|e| matches!(e, Event::MergeRefused { .. })));
    let page = engine.card_page(CARD).unwrap();
    assert!(page.local_merge);
    assert!(page.timeline.iter().any(|e| e.kind == TimelineKind::MergeRefused));
}

#[test]
fn nothing_is_merged_before_review_or_when_a_repo_is_connected() {
    let fakes = Fakes::new();
    let mut engine = board(&fakes, "squash");
    assert!(merge(&mut engine).is_err());

    let fakes = Fakes::new();
    let mut engine = in_review(&fakes, "squash");
    engine.dispatch(Command::ConnectRepo { repo: "me/app".into() }).unwrap();
    assert!(!engine.card_page(CARD).unwrap().local_merge);
    assert!(merge(&mut engine).is_err());
    assert!(fakes.worktrees.base_merges().is_empty());
}

#[test]
fn promoting_links_a_plan_drafted_before_the_criteria_to_them() {
    let fakes = Fakes::new();
    board(&fakes, "squash");
    {
        // An Idea that was already planned: the plan names a Proof kind and there is nothing to link.
        let mut state = fakes.store.saved.lock().unwrap();
        state.cards[0].kind = CardKind::Idea;
        state.cards[0].phase = Phase::inbox();
        state.github.issues.get_mut(&CARD).unwrap().body = String::new();
        state.plans.get_mut(&CARD).unwrap().proof_kinds = vec![ProofKind::BehaviourOrData];
    }
    let mut engine = Engine::new(fakes.ports(100)).unwrap();

    let criteria = vec!["It says hello".to_string(), "It keeps the name".to_string()];
    engine.dispatch(Command::PromoteToTicket { card: CARD, criteria }).unwrap();

    let linked: Vec<_> = engine.state().plans[&CARD].criteria.iter().map(|c| (c.number, c.proof)).collect();
    assert_eq!(linked, vec![(1, ProofKind::BehaviourOrData), (2, ProofKind::BehaviourOrData)]);
}

#[test]
fn promoting_an_idea_that_is_being_planned_leaves_it_there() {
    let fakes = Fakes::new();
    board(&fakes, "squash");
    {
        let mut state = fakes.store.saved.lock().unwrap();
        state.cards[0].kind = CardKind::Idea;
        state.cards[0].phase = Phase::new("Planning");
        state.cards[0].waiting = false;
        state.plans.get_mut(&CARD).unwrap().state = PlanState::Proposed;
    }
    let mut engine = Engine::new(fakes.ports(100)).unwrap();

    engine.dispatch(Command::PromoteToTicket { card: CARD, criteria: vec!["It says hello".into()] }).unwrap();

    let card = &engine.state().cards[0];
    assert_eq!((card.phase.clone(), card.kind), (Phase::new("Planning"), CardKind::Ticket));
    assert_eq!(engine.state().plans[&CARD].state, PlanState::Proposed);
}

/// The Orchestrator builds the local ticket and runs Proving, with `verdict` on its one criterion.
fn proved_by_the_orchestrator(verdict: Verdict) -> (Fakes, Engine) {
    let fakes = Fakes::new();
    board(&fakes, "squash");
    fakes.repo.put(
        "factory.toml",
        &format!("{}\n[proof.behaviour]\ntest = \"cargo test --test greet\"\ntest_paths = [\"tests/**\"]\n", toml("squash")),
    );
    fakes.worktrees.script_on_base("cargo test --test greet", false, "FAILED");
    fakes.worktrees.set_changed_files(&["src/greet.rs", "tests/greet.rs"]);
    {
        let mut state = fakes.store.saved.lock().unwrap();
        let plan = state.plans.get_mut(&CARD).unwrap();
        plan.proof_kinds = vec![ProofKind::BehaviourOrData];
        plan.criteria = vec![CriterionPlan { number: 1, proof: ProofKind::BehaviourOrData, recipe: None, page: None }];
    }
    let mut engine = Engine::new(fakes.ports(100)).unwrap();
    engine.dispatch(Command::SetOrchestrator { repo: "/repo".into(), enabled: true }).unwrap();
    {
        let mut scripted = fakes.agent.scripted.lock().unwrap();
        scripted.push(ScriptedRun::attempting("orch", vec![Attempt::board("start_worker", json!({"card": CARD, "brief": "Build it."}))]));
        scripted.push(ScriptedRun::clean("w", &["Built it"], 0.1, 2));
        scripted.push(ScriptedRun::attempting("orch", vec![Attempt::board("run_proving", json!({"card": CARD}))]));
        scripted.push(ScriptedRun::judging(&[(1, verdict, "seen")], 0.0));
    }
    for _ in 0..4 {
        engine.dispatch(Command::WakeOrchestrator { repo: "/repo".into() }).unwrap();
        if !engine.orchestrator_wanted() {
            break;
        }
    }
    (fakes, engine)
}

#[test]
fn without_github_a_fully_proved_card_goes_to_review_by_itself() {
    let (fakes, engine) = proved_by_the_orchestrator(Verdict::Shows);

    let card = &engine.state().cards[0];
    assert_eq!((card.phase.clone(), card.status), (Phase::new("Review"), Status::Idle));
    assert!(engine.card_page(CARD).unwrap().local_merge, "the merge is the founder's next step");
    assert!(fakes.worktrees.base_merges().is_empty());
    assert!(engine.timeline(CARD).iter().any(|e| matches!(e.kind, TimelineKind::Moved { by: Mover::Agent, ref to, .. } if *to == "Review")));
}

#[test]
fn without_github_a_card_with_an_unproved_criterion_still_waits_for_the_founder() {
    let (_, engine) = proved_by_the_orchestrator(Verdict::CannotTell);

    let card = &engine.state().cards[0];
    assert_eq!((card.phase.clone(), card.status), (Phase::new("Proving"), Status::NeedsYou));
}
