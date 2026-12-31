//! One approval for a piece of work too big for one run: the plan that splits it says how each part
//! is built and proved, so approving it approves every part.

use factory_board_engine::fakes::{Fakes, ScriptedRun};
use factory_board_engine::{
    Card, CardKind, ChildDraft, Command, CriterionPlan, Engine, Event, Phase, PlanDraft, PlanState, ProofKind, Status,
};

const DIR: &str = "/repo";
const BODY: &str = "Send me a weekly email.\n\n## Acceptance criteria\n\n1. It goes out on Monday\n";
const FILE: &str = "[repo]\nbase_branch = \"main\"\n[[checks]]\nname = \"tests\"\ncommand = \"cargo test\"\n";

fn part(title: &str, after: Option<Vec<u32>>) -> ChildDraft {
    ChildDraft {
        title: title.into(),
        criteria: vec![format!("{title} works"), format!("{title} says\n why it failed")],
        text: format!("Build {title} in src/{title}.rs.\n\n## Not in this\n1. The switch"),
        proof: vec![
            CriterionPlan { number: 2, proof: ProofKind::None, expect: Some("the message is plain".into()), ..Default::default() },
            CriterionPlan { number: 1, proof: ProofKind::BehaviourOrData, test_file: Some("tests/a.rs".into()), test_name: Some("works".into()), ..Default::default() },
        ],
        decisions: vec![format!("{title} is off at first")],
        after,
        ..Default::default()
    }
}

/// Nothing but a person's look shows it, so its Checks need no test recipe.
fn looked_at(title: &str) -> ChildDraft {
    ChildDraft { proof: vec![CriterionPlan { number: 1, ..Default::default() }], ..part(title, None) }
}

fn whole(split: Vec<ChildDraft>) -> PlanDraft {
    PlanDraft { summary: "The summary, then the sending.".into(), decisions: vec!["Quiet weeks send nothing".into()], split, ..Default::default() }
}

/// Card 7 in Plan, on a board with no Source.
fn local() -> (Fakes, Engine) {
    let fakes = Fakes::new();
    fakes.repo.put("factory.toml", FILE);
    {
        let mut state = fakes.store.saved.lock().unwrap();
        state.cards.push(Card { id: 7, title: "Weekly email".into(), phase: Phase::new("Plan"), waiting: false, status: Status::Idle, kind: CardKind::Ticket, created_at: 0, origin: Default::default() });
        state.github.issues.entry(7).or_default().body = BODY.into();
    }
    let engine = Engine::new(fakes.ports(100)).unwrap();
    (fakes, engine)
}

/// The same work, filed as an issue on GitHub.
fn on_github() -> (Fakes, Engine, u64) {
    let fakes = Fakes::new();
    fakes.repo.put("factory.toml", FILE);
    fakes.agent.reviewer_finds_nothing();
    let mut engine = Engine::new(fakes.ports(100)).unwrap();
    engine.dispatch(Command::ConnectRepo { repo: "me/app".into() }).unwrap();
    let id = fakes.github.file_issue("Weekly email", BODY, &["inbox"]);
    engine.dispatch(Command::Sync).unwrap();
    engine.dispatch(Command::PromoteToTicket { card: id, criteria: vec![] }).unwrap();
    if !card(&engine, id).phase.as_str().eq("Plan") {
        engine.dispatch(Command::MoveCard { card: id, to: Phase::new("Plan"), by: factory_board_engine::Mover::Founder }).unwrap();
    }
    (fakes, engine, id)
}

fn plan(fakes: &Fakes, engine: &mut Engine, card: u64, draft: PlanDraft) {
    fakes.agent.scripted.lock().unwrap().push(ScriptedRun::planning("p", draft));
    engine.dispatch(Command::PlanCard { card, repo: DIR.into() }).unwrap();
}

fn approve(engine: &mut Engine, card: u64) -> Vec<u64> {
    let events = engine.dispatch(Command::ApprovePlan { card }).unwrap();
    events.into_iter().find_map(|e| if let Event::TicketSplit { tickets, .. } = e { Some(tickets) } else { None }).expect("a split")
}

fn card(e: &Engine, id: u64) -> &Card {
    e.state().cards.iter().find(|c| c.id == id).expect("card")
}

fn waits_to_build(e: &Engine, id: u64) -> bool {
    card(e, id).phase == "Build" && card(e, id).waiting
}

fn statuses(e: &Engine, ids: &[u64]) -> Vec<Status> {
    ids.iter().map(|id| card(e, *id).status).collect()
}

fn last_prompt(fakes: &Fakes) -> String {
    fakes.agent.requests.lock().unwrap().last().unwrap().prompt.clone()
}

#[test]
fn approving_the_whole_approves_every_part_and_each_keeps_its_text_criteria_proof_and_decisions() {
    let (fakes, mut engine) = local();
    plan(&fakes, &mut engine, 7, whole(vec![part("count", Some(vec![])), part("send", Some(vec![1]))]));

    let made = approve(&mut engine, 7);

    assert_eq!(card(&engine, 7).kind, CardKind::Spec);
    for (id, title) in made.iter().zip(["count", "send"]) {
        assert!(waits_to_build(&engine, *id), "{:?}", card(&engine, *id));
        let page = engine.card_page(*id).unwrap();
        let plan = page.plan.unwrap();
        assert_eq!(plan.state, PlanState::Approved);
        assert!(plan.approved_at.is_some());
        assert_eq!(plan.decisions, [format!("{title} is off at first")]);
        assert_eq!(plan.criteria.iter().map(|c| (c.number, c.proof)).collect::<Vec<_>>(), [(1, ProofKind::BehaviourOrData), (2, ProofKind::None)]);
        assert_eq!(plan.criteria[0].test_file.as_deref(), Some("tests/a.rs"));
        assert_eq!(plan.proof_kinds, [ProofKind::BehaviourOrData]);
        // A heading or a numbered line in its text is no criterion.
        assert_eq!(page.criteria.iter().map(|c| c.text.clone()).collect::<Vec<_>>(), [format!("{title} works"), format!("{title} says why it failed")]);
        assert!(engine.state().github.issues[id].body.contains(&format!("Build {title} in src/{title}.rs.")));
        assert!(engine.timeline(*id).iter().any(|e| e.text.starts_with("You approved this with the plan of")));
    }
    assert_eq!(statuses(&engine, &made), [Status::Idle, Status::Blocked]);
    assert!(engine.dispatch(Command::PlanCard { card: made[0], repo: DIR.into() }).is_err(), "there is nothing left to plan");
    let again = engine.dispatch(Command::PlanCard { card: 7, repo: DIR.into() }).unwrap_err().to_string();
    assert!(again.contains("plan one of its parts"), "a second plan would make the parts twice: {again}");
}

#[test]
fn parts_wait_for_the_ones_they_name_and_for_the_one_before_when_the_plan_does_not_say() {
    let (fakes, mut engine) = local();
    plan(&fakes, &mut engine, 7, whole(vec![part("a", None), part("b", Some(vec![])), part("c", Some(vec![1, 2])), part("d", None)]));

    let t = approve(&mut engine, 7);

    let waits = |id: u64| engine.state().github.issues[&id].blocked_by.clone();
    assert_eq!(t.iter().map(|id| waits(*id)).collect::<Vec<_>>(), [vec![], vec![], vec![t[0], t[1]], vec![t[2]]]);
    assert_eq!(statuses(&engine, &t), [Status::Idle, Status::Idle, Status::Blocked, Status::Blocked]);
}

#[test]
fn a_part_that_waits_for_one_not_before_it_is_refused() {
    for after in [vec![0], vec![2], vec![3], vec![9]] {
        let (fakes, mut engine) = local();
        plan(&fakes, &mut engine, 7, whole(vec![part("a", None), part("b", Some(after.clone())), part("c", None)]));

        assert!(engine.state().plans.is_empty(), "{after:?}");
        assert_eq!(card(&engine, 7).status, Status::Failed);
        assert!(engine.timeline(7).iter().any(|e| e.text.contains("ticket 2 waits for one that does not come before it")));
    }
}

#[test]
fn a_part_with_no_text_or_no_proof_still_waits_for_a_plan_of_its_own() {
    let (fakes, mut engine) = local();
    let bare = ChildDraft { text: String::new(), ..part("bare", None) };
    let unproved = ChildDraft { proof: vec![], ..part("unproved", None) };
    plan(&fakes, &mut engine, 7, whole(vec![part("full", None), bare, unproved]));

    let t = approve(&mut engine, 7);

    assert!(waits_to_build(&engine, t[0]));
    for id in &t[1..] {
        assert_eq!(card(&engine, *id).phase, "Plan");
        assert!(!engine.state().plans.contains_key(id));
    }
}

#[test]
fn the_builder_gets_the_whole_and_its_part_and_the_reviewer_only_the_decisions_of_the_part() {
    let (fakes, mut engine, id) = on_github();
    plan(&fakes, &mut engine, id, whole(vec![looked_at("count"), looked_at("send")]));
    let asked = last_prompt(&fakes);
    assert!(asked.contains("\"after\"") && asked.contains("the product must work after every one"), "{asked}");
    let t = approve(&mut engine, id);
    fakes.agent.requests.lock().unwrap().clear();

    engine.dispatch(Command::RunChain { card: t[0], repo: DIR.into(), prompt: None, resume: false }).unwrap();

    let prompts: Vec<String> = fakes.agent.requests.lock().unwrap().iter().map(|r| r.prompt.clone()).collect();
    let build = &prompts[0];
    for said in ["Send me a weekly email.", "Quiet weeks send nothing", "The summary, then the sending.", "Build count in src/count.rs.", "count is off at first"] {
        assert!(build.contains(said), "{said}: {build}");
    }
    let review = prompts.iter().find(|p| p.contains("Decisions the founder approved")).expect("the reviewer ran");
    assert!(review.contains("count is off at first") && !review.contains("Quiet weeks send nothing"), "{review}");
}

#[test]
fn on_github_the_order_survives_a_sync_and_the_next_part_is_freed_when_the_one_before_is_merged() {
    let (fakes, mut engine, id) = on_github();
    plan(&fakes, &mut engine, id, whole(vec![looked_at("count"), looked_at("send")]));
    approve(&mut engine, id);
    for _ in 0..3 {
        engine.dispatch(Command::Sync).unwrap();
    }
    let find = |e: &Engine, title: &str| e.state().cards.iter().find(|c| c.title == title).unwrap().id;
    let (first, second) = (find(&engine, "count"), find(&engine, "send"));
    assert_eq!(engine.state().cards.len(), 3, "each part is one card");
    assert_eq!(statuses(&engine, &[first, second]), [Status::Idle, Status::Blocked]);
    assert!(waits_to_build(&engine, first) && waits_to_build(&engine, second));
    assert!(fakes.github.issue(second).body.contains("Build send in src/send.rs."));

    engine.dispatch(Command::RunChain { card: first, repo: DIR.into(), prompt: None, resume: false }).unwrap();
    let _ = engine.dispatch(Command::SendToReview { card: first, approve_unproved: true });
    if !engine.state().pull_requests.values().any(|p| p.tickets.contains(&first)) {
        engine.dispatch(Command::OpenPullRequest { card: first, repo: DIR.into() }).unwrap();
    }
    let pr = *engine.state().pull_requests.iter().find(|(_, p)| p.tickets.contains(&first)).unwrap().0;
    engine.dispatch(Command::MergePullRequest { card: pr, repo: DIR.into() }).unwrap();
    engine.dispatch(Command::Sync).unwrap();

    assert_eq!(card(&engine, second).status, Status::Idle);
    assert!(waits_to_build(&engine, second), "with no second approval");
}

#[test]
fn a_split_sent_back_is_told_to_the_next_planner_with_every_part() {
    let (fakes, mut engine) = local();
    plan(&fakes, &mut engine, 7, whole(vec![part("count", None), part("send", None)]));
    engine.dispatch(Command::DenyPlan { card: 7, note: "One more".into() }).unwrap();
    plan(&fakes, &mut engine, 7, whole(vec![part("count", None), part("send", None)]));

    let prompt = last_prompt(&fakes);
    for said in ["2. send (after 1)", "Build send in src/send.rs.", "- send works", "Decision: send is off at first"] {
        assert!(prompt.contains(said), "{said}: {prompt}");
    }
}
