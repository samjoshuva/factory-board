//! Plan, approve and build, through the engine interface with the scripted fake runner.

use factory_board_engine::fakes::{Fakes, ScriptedRun};
use factory_board_engine::{
    Card, CardId, Command, Direction, Engine, Event, IssueMirror, IssueState, Mover, Phase, PlanDraft, PlanState,
    ProofKind, Status, TimelineKind,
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
    let phase = if waiting { Phase::new("Build") } else { phase };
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
    let (fakes, mut engine) = board(vec![card(1, Phase::new("Plan"), Status::Idle), card(2, Phase::inbox(), Status::Idle)]);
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
    // The plan is on the card page, and the card waits for the founder in Plan.
    assert_eq!(engine.card_page(1).unwrap().plan.as_ref(), Some(plan));
    let c = &engine.state().cards[0];
    assert_eq!((c.phase.clone(), c.status), (Phase::new("Plan"), Status::NeedsYou));
    // A planning run needs no worktree: it reads a throwaway checkout of the base branch.
    let request = fakes.agent.requests.lock().unwrap()[0].clone();
    assert!(request.cwd.starts_with("/fake/checkouts/"), "{}", request.cwd);
    assert!(request.gate.read_only);
    assert!(fakes.worktrees.checkouts().is_empty(), "the checkout is removed afterwards");
    assert!(fakes.worktrees.databases().is_empty());
}

#[test]
fn a_plan_with_no_proof_kinds_is_not_stored() {
    let (fakes, mut engine) = board(vec![card(1, Phase::new("Plan"), Status::Idle)]);
    fakes.agent.scripted.lock().unwrap().push(ScriptedRun::planning("p", draft(&[], &[])));

    engine.dispatch(plan_cmd(1)).unwrap();

    assert!(engine.state().plans.is_empty());
    assert_eq!(engine.state().cards[0].status, Status::Failed);
}

#[test]
fn a_ticket_that_cannot_be_planned_yet_says_why_and_has_no_plan_to_approve() {
    let (fakes, mut engine) = board(vec![card(7, Phase::new("Plan"), Status::Idle)]);
    let not_ready = |why: &str| PlanDraft { not_ready: Some(why.into()), ..draft(&[ProofKind::None], &[]) };
    fakes.agent.scripted.lock().unwrap().push(ScriptedRun::planning("p", not_ready("The code from #5 is not on main. Merge it first.")));

    engine.dispatch(plan_cmd(7)).unwrap();

    let page = engine.card_page(7).unwrap();
    assert_eq!(page.card.status, Status::Failed);
    assert!(page.plan.is_none(), "nothing is offered for approval");
    assert!(engine.timeline(7).iter().any(|e| e.text.contains("cannot be planned yet") && e.text.contains("The code from #5 is not on main")));
    assert!(engine.dispatch(Command::ApprovePlan { card: 7 }).is_err());

    // An empty reason is no reason: a model that fills in every field has still made a plan.
    fakes.agent.scripted.lock().unwrap().push(ScriptedRun::planning("p", not_ready("  ")));
    engine.dispatch(plan_cmd(7)).unwrap();
    engine.dispatch(Command::ApprovePlan { card: 7 }).unwrap();

    // Moved back and planned again: the plan approved before does not stand.
    engine.dispatch(Command::MoveCard { card: 7, to: Phase::new("Plan"), by: Mover::Founder }).unwrap();
    fakes.agent.scripted.lock().unwrap().push(ScriptedRun::planning("p", not_ready("It needs #6 now.")));
    engine.dispatch(plan_cmd(7)).unwrap();
    assert!(engine.card_page(7).unwrap().plan.is_none());
}

#[test]
fn what_a_plan_settles_is_kept_on_it_and_told_to_the_next_planner() {
    let (fakes, mut engine) = board(vec![card(7, Phase::new("Plan"), Status::Idle)]);
    let settled = PlanDraft { decisions: vec![" Done cards\n are exported too. ".into(), "  ".into()], ..draft(&[ProofKind::None], &[]) };
    fakes.agent.scripted.lock().unwrap().push(ScriptedRun::planning("p", settled));
    engine.dispatch(plan_cmd(7)).unwrap();
    assert!(fakes.agent.requests.lock().unwrap().last().unwrap().prompt.contains("Put in \"decisions\""));
    assert_eq!(engine.card_page(7).unwrap().plan.unwrap().decisions, vec!["Done cards are exported too."]);

    engine.dispatch(Command::DenyPlan { card: 7, note: "Leave done cards out".into() }).unwrap();
    fakes.agent.scripted.lock().unwrap().push(ScriptedRun::planning("q", draft(&[ProofKind::None], &[])));
    engine.dispatch(plan_cmd(7)).unwrap();
    assert!(fakes.agent.requests.lock().unwrap().last().unwrap().prompt.contains("- Done cards are exported too."));
}

#[test]
fn a_group_without_the_card_still_includes_it_and_an_empty_group_means_alone() {
    let (fakes, mut engine) = board(vec![
        card(1, Phase::new("Plan"), Status::Idle),
        card(2, Phase::new("Plan"), Status::Idle),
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
    assert!(err.contains("plan step"), "{err}");
}

fn planned(kinds: &[ProofKind], group: &[CardId]) -> (Fakes, Engine) {
    let (fakes, mut engine) = board(vec![card(1, Phase::new("Plan"), Status::Idle)]);
    fakes.agent.scripted.lock().unwrap().push(ScriptedRun::planning("p", draft(kinds, group)));
    engine.dispatch(plan_cmd(1)).unwrap();
    (fakes, engine)
}

#[test]
fn approving_a_plan_moves_the_card_to_ready_and_keeps_the_approved_plan() {
    let (_f, mut engine) = planned(&[ProofKind::BehaviourOrData], &[1]);

    let events = engine.dispatch(Command::ApprovePlan { card: 1 }).unwrap();

    assert!(events.contains(&Event::PlanApproved { card: 1 }));
    assert_eq!(phase_of(&engine, 1), Phase::new("Ready"));
    assert_eq!(engine.state().cards[0].status, Status::Idle);
    let plan = &engine.state().plans[&1];
    assert_eq!((plan.state, plan.approved_at), (PlanState::Approved, Some(100)));
    assert_eq!(plan.proof_kinds, vec![ProofKind::BehaviourOrData]);
    let kinds: Vec<_> = engine.timeline(1).iter().map(|e| e.kind.clone()).collect();
    assert!(kinds.contains(&TimelineKind::PlanApproved));
}

#[test]
fn a_plan_cannot_reach_ready_without_approval_not_even_by_a_manual_move() {
    let (_f, mut engine) = planned(&[ProofKind::None], &[1]);

    for by in [Mover::Founder, Mover::Agent] {
        let events = engine.dispatch(Command::MoveCard { card: 1, to: Phase::new("Build"), by }).unwrap();
        assert!(matches!(events[0], Event::MoveRefused { .. }), "{by:?}: {events:?}");
        assert_eq!(phase_of(&engine, 1), Phase::new("Plan"));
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
    assert_eq!(phase_of(&engine, 1), Phase::new("Plan"));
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
    // The founder skips ahead by hand, with the plan sent back (the way into Build is closed
    // while the plan waits, so they go round it).
    engine.dispatch(Command::MoveCard { card: 1, to: Phase::new("Checks"), by: Mover::Founder }).unwrap();
    engine.dispatch(Command::MoveCard { card: 1, to: Phase::new("Build"), by: Mover::Founder }).unwrap();

    engine.dispatch(Command::StartRun { card: 1, repo: "/repo".into(), prompt: None }).unwrap();

    let prompt = fakes.agent.requests.lock().unwrap().last().unwrap().prompt.clone();
    assert!(!prompt.contains("Add the toggle, wire it to the theme"), "{prompt}");
}

fn ready_ids(e: &Engine) -> Vec<CardId> {
    e.kanban().columns.iter().find(|c| c.name == "Build").unwrap().waiting.clone()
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
        card(1, Phase::new("Plan"), Status::Idle),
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

/// A board of cards with approved plans, in an open Project.
fn approved(cards: Vec<Card>) -> (Fakes, Engine) {
    let (fakes, _) = board(cards);
    {
        let mut state = fakes.store.saved.lock().unwrap();
        for id in state.cards.iter().map(|c| c.id).collect::<Vec<_>>() {
            let plan = factory_board_engine::Plan { summary: "Do it".into(), proof_kinds: vec![ProofKind::None], criteria: vec![], split: vec![], decisions: vec![], pr_group: vec![], state: PlanState::Approved, notes: vec![], approved_at: Some(1) };
            state.plans.insert(id, plan);
        }
    }
    let mut engine = Engine::new(fakes.ports(100)).unwrap();
    engine.dispatch(Command::ConnectFolder { folder: "/repo".into() }).unwrap();
    (fakes, engine)
}

/// The cards the board starts by itself now.
fn started(engine: &mut Engine) -> Vec<CardId> {
    engine.take_ready_jobs().jobs.iter().filter_map(|j| j.card()).collect()
}

#[test]
fn the_top_ready_cards_start_by_themselves_up_to_the_concurrency_limit() {
    let (_f, mut engine) = approved(vec![
        card(1, Phase::new("Ready"), Status::Idle),
        card(2, Phase::new("Ready"), Status::Idle),
        card(3, Phase::new("Ready"), Status::Idle),
    ]);
    engine.dispatch(Command::MoveInReady { card: 3, direction: Direction::Up }).unwrap();
    engine.dispatch(Command::MoveInReady { card: 3, direction: Direction::Up }).unwrap();

    // concurrency = 2: the top two of [3, 1, 2].
    assert_eq!(started(&mut engine), vec![3, 1]);
    assert_eq!(phase_of(&engine, 2), Phase::new("Ready"));
    assert!(started(&mut engine).is_empty(), "the limit is full");
}

#[test]
fn cards_with_open_blockers_wait_and_start_once_they_close() {
    let (fakes, mut engine) = approved(vec![
        card(1, Phase::new("Ready"), Status::Idle),
        card(2, Phase::new("Ready"), Status::Idle),
        card(3, Phase::new("Ready"), Status::Idle),
    ]);
    blocked_by(&fakes, &mut engine, 1, 90, IssueState::Open);
    assert_eq!(started(&mut engine), vec![2, 3], "card 1 is blocked and skipped, the next two go");

    let (fakes, mut engine) = approved(vec![card(1, Phase::new("Ready"), Status::Idle)]);
    blocked_by(&fakes, &mut engine, 1, 90, IssueState::Closed);
    assert_eq!(started(&mut engine), vec![1]);
}

#[test]
fn a_card_that_failed_is_not_started_again_by_itself() {
    let (_f, mut engine) = approved(vec![card(3, Phase::new("Ready"), Status::Failed)]);
    assert!(started(&mut engine).is_empty());
}

fn moves(e: &Engine, id: CardId) -> Vec<(String, Vec<String>)> {
    e.card_page(id).unwrap().moves.into_iter().map(|m| (m.phase.to_string(), m.skips)).collect()
}

#[test]
fn the_card_page_lists_only_the_moves_you_may_make_and_what_each_passes_over() {
    let (_f, engine) = planned(&[ProofKind::BehaviourOrData], &[1]);
    let offered = moves(&engine, 1);
    // The plan approval gate is not offered as a move.
    assert!(!offered.iter().any(|(to, _)| to == "Build"), "{offered:?}");
    assert!(offered.iter().any(|(to, skips)| to == "Checks" && skips == &["Build"]), "{offered:?}");
    assert!(offered.iter().any(|(to, skips)| to == "Inbox" && skips.is_empty()), "{offered:?}");

    for (to, _) in offered {
        assert_ne!(to, "Plan", "the card is already there");
    }
}
