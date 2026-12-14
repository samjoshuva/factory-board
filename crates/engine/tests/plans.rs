//! Plan, approve and build, through the engine interface with the scripted fake runner.

use factory_board_engine::fakes::{Fakes, ScriptedRun};
use factory_board_engine::{
    Card, CardId, Command, Direction, Engine, Event, IssueMirror, IssueState, Mover, Phase, PlanDraft, PlanState,
    ProofKind, RunState, Status, TimelineKind,
};

const FACTORY_TOML: &str = r#"
[repo]
base_branch = "main"

[limits]
concurrency = 2
"#;

fn card(id: CardId, phase: Phase, status: Status) -> Card {
    // `Ready` stands for a card waiting inside Building.
    let waiting = phase == "Ready";
    let phase = if waiting { Phase::new("Building") } else { phase };
    Card { id, title: format!("Card {id}"), phase, waiting, status, kind: Default::default(), created_at: 0, origin: Default::default() }
}

fn board(cards: Vec<Card>) -> (Fakes, Engine) {
    let fakes = Fakes::new();
    fakes.repo.put("factory.toml", FACTORY_TOML);
    fakes.store.saved.lock().unwrap().cards = cards;
    let engine = Engine::new(fakes.ports(100)).unwrap();
    (fakes, engine)
}

fn draft(kinds: &[ProofKind], group: &[CardId]) -> PlanDraft {
    PlanDraft { summary: "Add the toggle, wire it to the theme".into(), proof_kinds: kinds.to_vec(), pr_group: group.to_vec(), ..Default::default() }
}

fn plan_cmd(card: CardId) -> Command {
    Command::PlanCard { card, repo: "/repo".into() }
}

fn phase_of(e: &Engine, id: CardId) -> Phase {
    let card = e.state().cards.iter().find(|c| c.id == id).unwrap();
    if card.waiting { Phase::new("Ready") } else { card.phase.clone() }
}

#[test]
fn a_planning_run_stores_a_plan_with_proof_kinds_and_grouping_on_the_card() {
    let (fakes, mut engine) = board(vec![card(1, Phase::new("Planning"), Status::Idle), card(2, Phase::inbox(), Status::Idle)]);
    fakes
        .agent
        .scripted
        .lock()
        .unwrap()
        .push(ScriptedRun::planning("plan-1", draft(&[ProofKind::Ui, ProofKind::BehaviourOrData], &[1, 2])));

    let events = engine.dispatch(plan_cmd(1)).unwrap();

    assert!(events.contains(&Event::PlanDrafted { card: 1 }), "{events:?}");
    let plan = &engine.state().plans[&1];
    assert_eq!(plan.state, PlanState::Proposed);
    assert_eq!(plan.proof_kinds, vec![ProofKind::Ui, ProofKind::BehaviourOrData]);
    assert_eq!(plan.pr_group, vec![1, 2]);
    assert_eq!(plan.summary, "Add the toggle, wire it to the theme");
    // The plan is on the card page, and the card waits for the founder in Planning.
    assert_eq!(engine.card_page(1).unwrap().plan.as_ref(), Some(plan));
    let c = &engine.state().cards[0];
    assert_eq!((c.phase.clone(), c.status), (Phase::new("Planning"), Status::NeedsYou));
    // A planning run needs no worktree: it reads a throwaway checkout of the base branch.
    let request = fakes.agent.requests.lock().unwrap()[0].clone();
    assert!(request.cwd.starts_with("/fake/checkouts/"), "{}", request.cwd);
    assert!(request.gate.read_only);
    assert!(fakes.worktrees.checkouts().is_empty(), "the checkout is removed afterwards");
    assert!(fakes.worktrees.databases().is_empty());
}

#[test]
fn a_plan_with_no_proof_kinds_is_not_stored() {
    let (fakes, mut engine) = board(vec![card(1, Phase::new("Planning"), Status::Idle)]);
    fakes.agent.scripted.lock().unwrap().push(ScriptedRun::planning("p", draft(&[], &[])));

    engine.dispatch(plan_cmd(1)).unwrap();

    assert!(engine.state().plans.is_empty());
    assert_eq!(engine.state().cards[0].status, Status::Failed);
}

#[test]
fn a_group_without_the_card_still_includes_it_and_an_empty_group_means_alone() {
    let (fakes, mut engine) = board(vec![
        card(1, Phase::new("Planning"), Status::Idle),
        card(2, Phase::new("Planning"), Status::Idle),
        card(3, Phase::inbox(), Status::Idle),
    ]);
    {
        let mut s = fakes.agent.scripted.lock().unwrap();
        s.push(ScriptedRun::planning("a", draft(&[ProofKind::None], &[])));
        s.push(ScriptedRun::planning("b", draft(&[ProofKind::None], &[3])));
    }
    engine.dispatch(plan_cmd(1)).unwrap();
    engine.dispatch(plan_cmd(2)).unwrap();

    assert_eq!(engine.state().plans[&1].pr_group, vec![1]);
    assert_eq!(engine.state().plans[&2].pr_group, vec![2, 3]);
}

#[test]
fn only_a_card_in_planning_can_be_planned() {
    let (_f, mut engine) = board(vec![card(1, Phase::new("Ready"), Status::Idle)]);
    let err = engine.dispatch(plan_cmd(1)).unwrap_err().to_string();
    assert!(err.contains("plan phase"), "{err}");
}

fn planned(kinds: &[ProofKind], group: &[CardId]) -> (Fakes, Engine) {
    let (fakes, mut engine) = board(vec![card(1, Phase::new("Planning"), Status::Idle)]);
    fakes.agent.scripted.lock().unwrap().push(ScriptedRun::planning("p", draft(kinds, group)));
    engine.dispatch(plan_cmd(1)).unwrap();
    (fakes, engine)
}

#[test]
fn approving_a_plan_moves_the_card_to_ready_and_keeps_the_approved_plan() {
    let (_f, mut engine) = planned(&[ProofKind::Performance], &[1]);

    let events = engine.dispatch(Command::ApprovePlan { card: 1 }).unwrap();

    assert!(events.contains(&Event::PlanApproved { card: 1 }));
    assert_eq!(phase_of(&engine, 1), Phase::new("Ready"));
    assert_eq!(engine.state().cards[0].status, Status::Idle);
    let plan = &engine.state().plans[&1];
    assert_eq!((plan.state, plan.approved_at), (PlanState::Approved, Some(100)));
    assert_eq!(plan.proof_kinds, vec![ProofKind::Performance]);
    let kinds: Vec<_> = engine.timeline(1).iter().map(|e| e.kind.clone()).collect();
    assert!(kinds.contains(&TimelineKind::PlanApproved));
}

#[test]
fn a_plan_cannot_reach_ready_without_approval_not_even_by_a_manual_move() {
    let (_f, mut engine) = planned(&[ProofKind::None], &[1]);

    for by in [Mover::Founder, Mover::Agent] {
        let events = engine.dispatch(Command::MoveCard { card: 1, to: Phase::new("Building"), by }).unwrap();
        assert!(matches!(events[0], Event::MoveRefused { .. }), "{by:?}: {events:?}");
        assert_eq!(phase_of(&engine, 1), Phase::new("Planning"));
    }
    let TimelineKind::MoveRefused { reason, .. } = &engine.timeline(1).last().unwrap().kind else {
        panic!("refusal not recorded")
    };
    assert!(reason.contains("approve"), "{reason}");
}

#[test]
fn denying_a_plan_keeps_the_card_in_planning_and_the_next_plan_gets_the_note() {
    let (fakes, mut engine) = planned(&[ProofKind::Ui], &[1]);

    let events = engine.dispatch(Command::DenyPlan { card: 1, note: "split the migration out".into() }).unwrap();

    assert!(events.contains(&Event::PlanDenied { card: 1, note: "split the migration out".into() }));
    assert_eq!(phase_of(&engine, 1), Phase::new("Planning"));
    assert_eq!(engine.state().cards[0].status, Status::Idle);
    assert_eq!(engine.state().plans[&1].state, PlanState::Denied);
    assert!(engine.timeline(1).iter().any(|e| e.kind == TimelineKind::PlanDenied && e.text.contains("split the migration")));
    // A denied plan cannot be approved.
    assert!(engine.dispatch(Command::ApprovePlan { card: 1 }).is_err());

    fakes.agent.scripted.lock().unwrap().push(ScriptedRun::planning("p2", draft(&[ProofKind::None], &[1])));
    engine.dispatch(plan_cmd(1)).unwrap();

    let prompt = fakes.agent.requests.lock().unwrap()[1].prompt.clone();
    assert!(prompt.contains("split the migration out"), "{prompt}");
    let plan = &engine.state().plans[&1];
    assert_eq!(plan.state, PlanState::Proposed);
    assert_eq!(plan.proof_kinds, vec![ProofKind::None]);
    engine.dispatch(Command::ApprovePlan { card: 1 }).unwrap();
    assert_eq!(phase_of(&engine, 1), Phase::new("Ready"));
}

#[test]
fn the_build_prompt_carries_the_approved_plan() {
    let (fakes, mut engine) = planned(&[ProofKind::Ui], &[1]);
    engine.dispatch(Command::ApprovePlan { card: 1 }).unwrap();

    engine.dispatch(Command::StartRun { card: 1, repo: "/repo".into(), prompt: None }).unwrap();

    let prompt = fakes.agent.requests.lock().unwrap().last().unwrap().prompt.clone();
    assert!(prompt.contains("Add the toggle, wire it to the theme"), "{prompt}");
}

#[test]
fn a_plan_the_founder_has_not_approved_is_not_given_to_the_builder() {
    let (fakes, mut engine) = planned(&[ProofKind::Ui], &[1]);
    engine.dispatch(Command::DenyPlan { card: 1, note: "no".into() }).unwrap();
    // The founder skips ahead by hand, with the plan sent back (the way into Building is closed
    // while the plan waits, so they go round it).
    engine.dispatch(Command::MoveCard { card: 1, to: Phase::new("Proving"), by: Mover::Founder }).unwrap();
    engine.dispatch(Command::MoveCard { card: 1, to: Phase::new("Building"), by: Mover::Founder }).unwrap();

    engine.dispatch(Command::StartRun { card: 1, repo: "/repo".into(), prompt: None }).unwrap();

    let prompt = fakes.agent.requests.lock().unwrap().last().unwrap().prompt.clone();
    assert!(!prompt.contains("Add the toggle, wire it to the theme"), "{prompt}");
}

fn ready_ids(e: &Engine) -> Vec<CardId> {
    e.kanban().columns.iter().find(|c| c.name == "Building").unwrap().waiting.clone()
}

#[test]
fn ready_is_ordered_by_hand_and_approval_adds_to_the_bottom() {
    let (_f, mut engine) = board(vec![
        card(1, Phase::new("Ready"), Status::Idle),
        card(2, Phase::new("Ready"), Status::Idle),
        card(3, Phase::new("Ready"), Status::Idle),
    ]);
    assert_eq!(ready_ids(&engine), vec![1, 2, 3]);

    engine.dispatch(Command::MoveInReady { card: 3, direction: Direction::Up }).unwrap();
    assert_eq!(ready_ids(&engine), vec![1, 3, 2]);
    engine.dispatch(Command::MoveInReady { card: 3, direction: Direction::Up }).unwrap();
    assert_eq!(ready_ids(&engine), vec![3, 1, 2]);
    // At the top, up changes nothing.
    engine.dispatch(Command::MoveInReady { card: 3, direction: Direction::Up }).unwrap();
    assert_eq!(ready_ids(&engine), vec![3, 1, 2]);
    engine.dispatch(Command::MoveInReady { card: 3, direction: Direction::Down }).unwrap();
    assert_eq!(ready_ids(&engine), vec![1, 3, 2]);
    assert_eq!(engine.morning_review().ready.iter().map(|c| c.id).collect::<Vec<_>>(), vec![1, 3, 2]);

    // A card that is not in Ready cannot be ordered.
    assert!(engine.dispatch(Command::MoveInReady { card: 9, direction: Direction::Up }).is_err());
}

#[test]
fn a_newly_approved_card_joins_the_bottom_of_ready() {
    let (fakes, mut engine) = board(vec![
        card(1, Phase::new("Planning"), Status::Idle),
        card(2, Phase::new("Ready"), Status::Idle),
    ]);
    engine.dispatch(Command::MoveInReady { card: 2, direction: Direction::Up }).unwrap();
    fakes.agent.scripted.lock().unwrap().push(ScriptedRun::planning("p", draft(&[ProofKind::None], &[1])));
    engine.dispatch(plan_cmd(1)).unwrap();
    engine.dispatch(Command::ApprovePlan { card: 1 }).unwrap();
    assert_eq!(ready_ids(&engine), vec![2, 1]);
}

fn blocked_by(fakes: &Fakes, engine: &mut Engine, card: CardId, blocker: CardId, blocker_state: IssueState) {
    let mut s = fakes.store.saved.lock().unwrap().clone();
    s.github.issues.insert(card, IssueMirror { blocked_by: vec![blocker], ..Default::default() });
    s.github.issue_states.insert(blocker, blocker_state);
    *fakes.store.saved.lock().unwrap() = s;
    *engine = Engine::new(fakes.ports(100)).unwrap();
}

fn build() -> Command {
    Command::RunBuilder { repo: "/repo".into() }
}

fn started(events: &[Event]) -> Vec<CardId> {
    events.iter().filter_map(|e| if let Event::RunStarted { card, .. } = e { Some(*card) } else { None }).collect()
}

#[test]
fn the_builder_takes_the_top_ready_cards_up_to_the_concurrency_limit() {
    let (_f, mut engine) = board(vec![
        card(1, Phase::new("Ready"), Status::Idle),
        card(2, Phase::new("Ready"), Status::Idle),
        card(3, Phase::new("Ready"), Status::Idle),
    ]);
    engine.dispatch(Command::MoveInReady { card: 3, direction: Direction::Up }).unwrap();
    engine.dispatch(Command::MoveInReady { card: 3, direction: Direction::Up }).unwrap();

    let events = engine.dispatch(build()).unwrap();

    // concurrency = 2: the top two of [3, 1, 2].
    assert_eq!(started(&events), vec![3, 1]);
    assert!(events.contains(&Event::BuilderPicked { cards: vec![3, 1] }));
    assert_eq!(phase_of(&engine, 3), Phase::new("Building"));
    assert_eq!(phase_of(&engine, 1), Phase::new("Building"));
    assert_eq!(phase_of(&engine, 2), Phase::new("Ready"));
    assert_eq!(engine.state().runs[&3].state, RunState::Completed);
}

#[test]
fn the_builder_counts_runs_already_going_against_the_limit() {
    let (_f, mut engine) = board(vec![
        card(1, Phase::new("Building"), Status::Idle),
        card(2, Phase::new("Ready"), Status::Idle),
        card(3, Phase::new("Ready"), Status::Idle),
    ]);
    // Card 1's run is going (a card found Running at start-up would be recovered as lost).
    let _going = engine.prepare_run(1, "/repo", None, false).unwrap();

    let events = engine.dispatch(build()).unwrap();

    assert_eq!(started(&events), vec![2]);
    assert_eq!(phase_of(&engine, 3), Phase::new("Ready"));

    // At the limit, it starts nothing.
    let (_f, mut full) = board(vec![
        card(1, Phase::new("Building"), Status::Idle),
        card(2, Phase::new("Building"), Status::Idle),
        card(3, Phase::new("Ready"), Status::Idle),
    ]);
    let _going = (full.prepare_run(1, "/repo", None, false).unwrap(), full.prepare_run(2, "/repo", None, false).unwrap());
    assert!(started(&full.dispatch(build()).unwrap()).is_empty());
    assert_eq!(phase_of(&full, 3), Phase::new("Ready"));
}

#[test]
fn the_builder_skips_cards_with_open_blockers_and_takes_them_once_closed() {
    let (fakes, mut engine) = board(vec![
        card(1, Phase::new("Ready"), Status::Idle),
        card(2, Phase::new("Ready"), Status::Idle),
        card(3, Phase::new("Ready"), Status::Idle),
    ]);
    blocked_by(&fakes, &mut engine, 1, 90, IssueState::Open);

    let events = engine.dispatch(build()).unwrap();
    assert_eq!(started(&events), vec![2, 3], "card 1 is blocked and skipped, the next two go");
    assert_eq!(phase_of(&engine, 1), Phase::new("Ready"));

    let (fakes, mut engine) = board(vec![card(1, Phase::new("Ready"), Status::Idle)]);
    blocked_by(&fakes, &mut engine, 1, 90, IssueState::Closed);
    assert_eq!(started(&engine.dispatch(build()).unwrap()), vec![1]);
}

#[test]
fn the_builder_leaves_cards_outside_ready_alone() {
    let (_f, mut engine) = board(vec![
        card(1, Phase::new("Planning"), Status::Idle),
        card(2, Phase::inbox(), Status::Idle),
        card(3, Phase::new("Ready"), Status::Failed),
    ]);
    let events = engine.dispatch(build()).unwrap();
    assert!(started(&events).is_empty());
    assert!(!events.iter().any(|e| matches!(e, Event::BuilderPicked { .. })));
}

fn moves(e: &Engine, id: CardId) -> Vec<(String, Vec<String>)> {
    e.card_page(id).unwrap().moves.into_iter().map(|m| (m.phase.to_string(), m.skips)).collect()
}

#[test]
fn the_card_page_lists_only_the_moves_you_may_make_and_what_each_passes_over() {
    let (_f, engine) = planned(&[ProofKind::Performance], &[1]);
    let offered = moves(&engine, 1);
    // The plan approval gate is not offered as a move.
    assert!(!offered.iter().any(|(to, _)| to == "Building"), "{offered:?}");
    assert!(offered.iter().any(|(to, skips)| to == "Proving" && skips == &["Building"]), "{offered:?}");
    assert!(offered.iter().any(|(to, skips)| to == "Inbox" && skips.is_empty()), "{offered:?}");

    for (to, _) in offered {
        assert_ne!(to, "Planning", "the card is already there");
    }
}
