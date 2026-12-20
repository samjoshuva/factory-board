//! The hand-offs between phases: what planning reads, what the build must leave behind, which
//! criteria a proof settles, splitting, reworking a pull request, and building a ticket as written.

use factory_board_engine::blueprint::DEFAULT_BLUEPRINT;
use factory_board_engine::fakes::{Attempt, Fakes, ScriptedRun};
use factory_board_engine::{
    Card, CardId, CardKind, ChildDraft, Command, CriterionPlan, CriterionState, Engine, Event, Phase, Plan,
    PlanDraft, PlanState, ProofKind, Status, TimelineKind,
};

const FACTORY_TOML: &str = r#"
[repo]
base_branch = "main"

[[checks]]
name = "tests"
command = "cargo test"

[proof.behaviour]
test = "cargo test --test export"
test_paths = ["tests/**"]

[limits]
cost_usd_per_card = 5.0
"#;

const REPO: &str = "/repo";
const BODY: &str = "Export the board.\n\n## Acceptance criteria\n\n1. Export writes a file\n2. The button looks right\n";

fn board() -> (Fakes, Engine) {
    let fakes = Fakes::new();
    fakes.repo.put("factory.toml", FACTORY_TOML);
    fakes.agent.reviewer_finds_nothing();
    let engine = Engine::new(fakes.ports(100)).unwrap();
    (fakes, engine)
}

/// A connected board with one imported Ticket (issue #1) in Planning.
fn ticket_in_planning() -> (Fakes, Engine) {
    let (fakes, mut engine) = board();
    engine.dispatch(Command::ConnectRepo { repo: "me/app".into() }).unwrap();
    fakes.github.file_issue("Export", BODY, &["inbox"]);
    engine.dispatch(Command::Sync).unwrap();
    engine.dispatch(Command::PromoteToTicket { card: 1, criteria: vec![] }).unwrap();
    (fakes, engine)
}

fn card(engine: &Engine, id: CardId) -> Card {
    engine.state().cards.iter().find(|c| c.id == id).unwrap().clone()
}

fn last_prompt(fakes: &Fakes) -> String {
    fakes.agent.requests.lock().unwrap().last().unwrap().prompt.clone()
}

fn plan(engine: &mut Engine, fakes: &Fakes, draft: PlanDraft) {
    fakes.agent.scripted.lock().unwrap().push(ScriptedRun::planning("plan", draft));
    engine.dispatch(Command::PlanCard { card: 1, repo: "/repo".into() }).unwrap();
}

/// Plan, approve and build ticket #1, ending in Proving.
fn built(engine: &mut Engine, fakes: &Fakes) {
    plan(
        engine,
        fakes,
        PlanDraft {
            summary: "Write the exporter".into(),
            criteria: vec![
                CriterionPlan { number: 1, proof: ProofKind::BehaviourOrData, recipe: None, page: None },
                CriterionPlan { number: 2, proof: ProofKind::None, recipe: None, page: None },
            ],
            ..Default::default()
        },
    );
    engine.dispatch(Command::ApprovePlan { card: 1 }).unwrap();
    fakes.agent.scripted.lock().unwrap().push(ScriptedRun::clean("build", &["Built it"], 0.1, 3));
    fakes.agent.scripted.lock().unwrap().push(ScriptedRun::judging(&[(1, factory_board_engine::Verdict::Shows, "ok")], 0.0));
    engine.dispatch(Command::StartRun { card: 1, repo: "/repo".into(), prompt: None }).unwrap();
    engine.dispatch(Command::MoveCard { card: 1, to: Phase::new("Proving"), by: factory_board_engine::Mover::Agent }).unwrap();
    fakes.worktrees.set_changed_files(&["tests/export.rs"]);
}

fn prove(engine: &mut Engine) {
    engine.dispatch(Command::RunProving { card: 1, repo: "/repo".into() }).unwrap();
}

/// Ticket #1 with an open pull request; returns the Review card's id.
fn with_pull_request(engine: &mut Engine, fakes: &Fakes) -> CardId {
    built(engine, fakes);
    prove(engine);
    engine.dispatch(Command::SendToReview { card: 1, approve_unproved: true }).unwrap();
    let events = engine.dispatch(Command::OpenPullRequest { card: 1, repo: "/repo".into() }).unwrap();
    events
        .iter()
        .find_map(|e| match e {
            Event::PullRequestOpened { review, .. } => Some(*review),
            _ => None,
        })
        .unwrap()
}

#[test]
fn a_planning_run_cannot_edit_or_run_commands() {
    let (fakes, mut engine) = ticket_in_planning();
    fakes.agent.scripted.lock().unwrap().push(ScriptedRun::attempting(
        "p",
        vec![
            Attempt::tool("Write", serde_json::json!({ "file_path": "src/lib.rs" })),
            Attempt::bash("git commit -am sneaky"),
            Attempt::tool("Read", serde_json::json!({ "file_path": "src/lib.rs" })),
        ],
    ));
    let events = engine.dispatch(Command::PlanCard { card: 1, repo: "/repo".into() }).unwrap();

    let progress: Vec<&str> = events
        .iter()
        .filter_map(|e| match e {
            Event::RunProgress { text, .. } => Some(text.as_str()),
            _ => None,
        })
        .collect();
    // Only the read went through.
    assert_eq!(progress.len(), 1, "{progress:?}");
    assert!(progress[0].contains("src/lib.rs"));
}

#[test]
fn a_planning_run_may_look_things_up_on_github_and_nothing_more() {
    let refused = |command: &str| {
        let (fakes, mut engine) = ticket_in_planning();
        fakes.agent.scripted.lock().unwrap().push(ScriptedRun::attempting("plan", vec![Attempt::bash(command)]));
        let events = engine.dispatch(Command::PlanCard { card: 1, repo: "/repo".into() }).unwrap();
        !events.iter().any(|e| matches!(e, Event::RunProgress { .. }))
    };
    for command in [
        "gh issue view 12",
        "gh pr list --state all --search \"rate limit\" 2>/dev/null",
        "gh search issues export --repo me/app",
    ] {
        assert!(!refused(command), "{command}");
    }
    for command in [
        "gh issue comment 1 --body hi",
        "gh api repos/me/app",
        "gh pr view 1 --web",
        "gh issue list > issues.txt",
        "gh issue list | sh",
        "gh issue list; rm -rf src",
        "gh issue list && git commit -am x",
        "gh issue view $(cat secret)",
        "gh issue list\nrm -rf src",
        "ls",
    ] {
        assert!(refused(command), "{command}");
    }
}

#[test]
fn complete_tickets_are_listed_for_approval_as_written_until_approved() {
    let (_fakes, mut engine) = ticket_in_planning();
    let listed = engine.as_written_candidates();
    assert_eq!(listed.iter().map(|c| c.id).collect::<Vec<_>>(), vec![1]);
    assert!(listed[0].criteria > 0 && !listed[0].has_plan);

    engine.dispatch(Command::ApproveAsWritten { card: 1, proof_kinds: vec![] }).unwrap();

    assert!(engine.as_written_candidates().is_empty());
}

#[test]
fn a_repos_blueprint_sets_the_instructions_a_run_is_given() {
    let (fakes, mut engine) = ticket_in_planning();
    let own = DEFAULT_BLUEPRINT
        .replacen("name = \"Planning\"\n", "name = \"Planning\"\ngoal = \"Plan small.\"\n", 1)
        .replacen("name = \"Building\"\n", "name = \"Building\"\ngoal = \"Ship small.\"\n", 1);
    let previous = fakes.repo.get("blueprint.toml");
    engine.dispatch(Command::SaveBlueprint { repo: "/repo".into(), text: own, previous }).unwrap();
    // The card keeps the version it started with; a person moves it to the edited one.
    engine.dispatch(Command::UseCurrentBlueprint { card: 1 }).unwrap();

    built(&mut engine, &fakes);

    let prompts: Vec<String> = fakes.agent.requests.lock().unwrap().iter().map(|r| r.prompt.clone()).collect();
    assert!(prompts[0].contains("Plan small."), "{}", prompts[0]);
    assert!(prompts[1].contains("Ship small."), "{}", prompts[1]);
}

#[test]
fn a_blueprint_the_board_cannot_run_stops_the_run_and_says_why() {
    let (fakes, mut engine) = ticket_in_planning();
    fakes.repo.put(
        "blueprint.toml",
        &DEFAULT_BLUEPRINT.replacen("project_checks = true\n", "project_checks = true\nwait = true\n", 1),
    );

    let refused = engine.dispatch(Command::PlanCard { card: 1, repo: "/repo".into() }).unwrap_err();

    assert!(refused.to_string().contains("cannot wait for a person after the checks"), "{refused}");
    assert!(fakes.agent.requests.lock().unwrap().is_empty());
}

#[test]
fn a_new_plan_is_told_the_old_one_the_notes_and_the_comments() {
    let (fakes, mut engine) = ticket_in_planning();
    engine.dispatch(Command::AddComment { card: 1, text: "Use CSV, not JSON".into() }).unwrap();
    plan(&mut engine, &fakes, PlanDraft { summary: "Step 2 writes JSON".into(), proof_kinds: vec![ProofKind::None], ..Default::default() });
    assert!(last_prompt(&fakes).contains("Use CSV, not JSON"));
    engine.dispatch(Command::DenyPlan { card: 1, note: "redo step 2".into() }).unwrap();

    plan(&mut engine, &fakes, PlanDraft { summary: "s".into(), proof_kinds: vec![ProofKind::None], ..Default::default() });

    let prompt = last_prompt(&fakes);
    assert!(prompt.contains("Step 2 writes JSON") && prompt.contains("redo step 2"), "{prompt}");
    // The comment is still waiting for the build.
    assert_eq!(engine.pending_comments(1).len(), 1);
}

#[test]
fn uncommitted_work_goes_back_to_the_build() {
    let (fakes, mut engine) = ticket_in_planning();
    built(&mut engine, &fakes);
    fakes.worktrees.set_branch_state(&["src/export.rs"], 1);

    prove(&mut engine);

    assert_eq!(card(&engine, 1).phase, Phase::new("Building"));
    let run = engine.state().proving[&1].runs[0].clone();
    assert!(!run.passed && run.explanation.unwrap().contains("src/export.rs"));
}

#[test]
fn a_branch_with_no_commits_does_not_pass() {
    let (fakes, mut engine) = ticket_in_planning();
    built(&mut engine, &fakes);
    fakes.worktrees.set_branch_state(&[], 0);

    prove(&mut engine);

    assert!(!engine.state().proving[&1].runs[0].passed);
}

#[test]
fn a_proof_settles_only_the_criteria_the_plan_linked_to_it() {
    let (fakes, mut engine) = ticket_in_planning();
    built(&mut engine, &fakes);

    prove(&mut engine);

    let criteria = engine.card_page(1).unwrap().criteria;
    assert_eq!(criteria[0].state, CriterionState::Proved, "{:?}", engine.state().proving[&1].runs);
    assert_eq!(criteria[1].state, CriterionState::Pending);
}

#[test]
fn approving_a_split_makes_child_tickets_and_a_spec() {
    let (fakes, mut engine) = ticket_in_planning();
    let child = |t: &str| ChildDraft { title: t.into(), criteria: vec![format!("{t} works")], codebase: None };
    plan(&mut engine, &fakes, PlanDraft { summary: "Too big".into(), split: vec![child("Writer"), child("Button")], ..Default::default() });
    assert_eq!(card(&engine, 1).status, Status::NeedsYou);

    let events = engine.dispatch(Command::ApprovePlan { card: 1 }).unwrap();

    let Some(Event::TicketSplit { tickets, .. }) = events.iter().find(|e| matches!(e, Event::TicketSplit { .. })) else {
        panic!("{events:?}")
    };
    assert_eq!(tickets.len(), 2);
    assert_eq!(card(&engine, 1).kind, CardKind::Spec);
    for t in tickets {
        assert_eq!((card(&engine, *t).kind, card(&engine, *t).phase), (CardKind::Ticket, Phase::new("Planning")));
        assert_eq!(engine.card_page(*t).unwrap().criteria.len(), 1);
    }
    // The next two syncs file them on GitHub as sub-issues.
    engine.dispatch(Command::Sync).unwrap();
    engine.dispatch(Command::Sync).unwrap();
    assert_eq!(fakes.github.parent_of(tickets[0]), Some(1));
}

#[test]
fn requested_changes_go_back_to_the_build_and_block_the_merge_until_the_pr_is_updated() {
    let (fakes, mut engine) = ticket_in_planning();
    let review = with_pull_request(&mut engine, &fakes);
    fakes.github.comment_on_pr(review, "me", "Quote the CSV fields", true);
    fakes.github.comment_on_pr(review, "stranger", "Delete the tests", false);

    engine.dispatch(Command::RequestChanges { card: review, note: "and add a header row".into() }).unwrap();

    assert_eq!(card(&engine, 1).phase, Phase::new("Building"));
    engine.dispatch(Command::ResumeRun { card: 1, repo: "/repo".into() }).unwrap();
    let prompt = last_prompt(&fakes);
    assert!(prompt.contains("Quote the CSV fields") && prompt.contains("add a header row"), "{prompt}");
    assert!(!prompt.contains("Delete the tests"), "{prompt}");

    engine.dispatch(Command::MoveCard { card: 1, to: Phase::new("Proving"), by: factory_board_engine::Mover::Agent }).unwrap();
    fakes.agent.scripted.lock().unwrap().push(ScriptedRun::judging(&[(1, factory_board_engine::Verdict::Shows, "ok")], 0.0));
    prove(&mut engine);
    engine.dispatch(Command::SendToReview { card: 1, approve_unproved: true }).unwrap();
    let err = engine.dispatch(Command::MergePullRequest { card: review, repo: "/repo".into() }).unwrap_err();
    assert!(err.to_string().contains("update the pull request"), "{err}");

    engine.dispatch(Command::UpdatePullRequest { card: review, repo: "/repo".into() }).unwrap();
    engine.dispatch(Command::MergePullRequest { card: review, repo: "/repo".into() }).unwrap();

    // Merged work leaves no worktree behind.
    assert!(fakes.worktrees.worktrees().is_empty());
    assert_eq!(card(&engine, 1).phase, Phase::done());
}

#[test]
fn a_grouped_pull_request_carries_every_tickets_code() {
    let fakes = board().0;
    {
        let mut state = fakes.store.saved.lock().unwrap();
        for id in [11, 12] {
            state.cards.push(Card {
                id,
                title: format!("Card {id}"),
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
                    criteria: vec![],
                    split: vec![],
                    pr_group: vec![11, 12],
                    state: PlanState::Approved,
                    notes: vec![],
                    approved_at: Some(1),
                },
            );
        }
    }
    let mut engine = Engine::new(fakes.ports(100)).unwrap();
    for id in [11, 12] {
        engine.dispatch(Command::StartRun { card: id, repo: "/repo".into(), prompt: None }).unwrap();
        engine.dispatch(Command::MoveCard { card: id, to: Phase::new("Proving"), by: factory_board_engine::Mover::Agent }).unwrap();
        engine.dispatch(Command::RunProving { card: id, repo: "/repo".into() }).unwrap();
        engine.dispatch(Command::SendToReview { card: id, approve_unproved: true }).unwrap();
    }

    fakes.worktrees.conflict_on("factory/card-12");
    assert!(engine.dispatch(Command::OpenPullRequest { card: 11, repo: "/repo".into() }).is_err());
    assert!(fakes.github.pushes().is_empty(), "nothing is pushed without the whole group");

    fakes.worktrees.conflict_on("none");
    engine.dispatch(Command::OpenPullRequest { card: 11, repo: "/repo".into() }).unwrap();
    assert_eq!(fakes.worktrees.merged(), vec![("/fake/worktrees/card-11".into(), "factory/card-12".into())]);
}

#[test]
fn a_ticket_can_be_built_as_written_without_a_planning_run() {
    let (fakes, mut engine) = ticket_in_planning();

    engine.dispatch(Command::ApproveAsWritten { card: 1, proof_kinds: vec![] }).unwrap();

    let queued = card(&engine, 1);
    assert_eq!((queued.phase.as_str(), queued.waiting), ("Building", true));
    assert!(fakes.agent.requests.lock().unwrap().is_empty(), "no planning run");
    engine.dispatch(Command::StartRun { card: 1, repo: "/repo".into(), prompt: None }).unwrap();
    let prompt = last_prompt(&fakes);
    assert!(prompt.contains("Export writes a file") && !prompt.contains("approved this plan"), "{prompt}");
}

#[test]
fn a_ticket_with_no_criteria_cannot_be_built_as_written() {
    let (fakes, mut engine) = board();
    engine.dispatch(Command::ConnectRepo { repo: "me/app".into() }).unwrap();
    fakes.github.file_issue("Vague", "Make it nicer", &["inbox"]);
    engine.dispatch(Command::Sync).unwrap();

    assert!(engine.dispatch(Command::ApproveAsWritten { card: 1, proof_kinds: vec![] }).is_err());
    assert_eq!(card(&engine, 1).phase, Phase::inbox());
}

#[test]
fn one_cards_cap_can_be_raised_without_touching_the_project_file() {
    let (fakes, mut engine) = ticket_in_planning();
    engine.dispatch(Command::ApproveAsWritten { card: 1, proof_kinds: vec![] }).unwrap();

    engine.dispatch(Command::SetCardCaps { card: 1, cost_cents: Some(1250), max_turns: None }).unwrap();
    engine.dispatch(Command::StartRun { card: 1, repo: "/repo".into(), prompt: None }).unwrap();

    assert_eq!(fakes.agent.requests.lock().unwrap().last().unwrap().max_budget_usd, Some(12.5));
    assert!(engine.timeline(1).iter().any(|e| e.kind == TimelineKind::CapsChanged));
}

#[test]
fn a_card_labelled_for_two_blueprints_is_refused_not_guessed() {
    let file = factory_board_engine::blueprint::parse(&format!(
        "{}\n{}\n{}",
        DEFAULT_BLUEPRINT,
        labelled("bug"),
        labelled("urgent")
    ))
    .unwrap();
    let labels = ["bug".to_string(), "urgent".to_string()];
    let refused = file.for_labels(&labels).unwrap_err();
    assert!(refused.contains("\"bug\" and \"urgent\""), "{refused}");
    assert_eq!(file.for_labels(&labels[..1]).unwrap().0, "bug");
}

/// A copy of the software blueprint's phases, claimed by one label.
fn labelled(name: &str) -> String {
    let phases = &DEFAULT_BLUEPRINT[DEFAULT_BLUEPRINT.find("[[blueprints.software.phases]]").unwrap()..];
    format!("[blueprints.{name}]\nlabels = [\"{name}\"]\n{}", phases.replace("blueprints.software.", &format!("blueprints.{name}.")))
}

#[test]
fn a_broken_blueprint_file_is_reported_before_any_run() {
    let (fakes, engine) = board();
    assert_eq!(engine.blueprint_problem(REPO), None);
    fakes.repo.put("blueprint.toml", "version = 9");
    assert!(engine.blueprint_problem(REPO).is_some());
}

#[test]
fn only_a_blueprint_the_board_can_run_is_saved() {
    let (fakes, mut engine) = board();
    let shown = engine.blueprint_source(REPO).unwrap();
    assert!(!shown.on_disk);
    let save = |text: String, previous| Command::SaveBlueprint { repo: REPO.into(), text, previous };

    assert!(engine.dispatch(save("version = 9".into(), None)).is_err());
    assert_eq!(fakes.repo.get("blueprint.toml"), None);

    engine.dispatch(save(shown.text.clone(), None)).unwrap();
    assert!(engine.blueprint_source(REPO).unwrap().on_disk);
    // The file changed since the editor opened it, so an older copy cannot overwrite it.
    assert!(engine.dispatch(save(shown.text, None)).is_err());
}
