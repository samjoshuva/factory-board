//! The pull request through the engine interface: fake GitHub, scripted agent, fake worktrees
//! and proof folder. The board pushes and opens the draft PR; the body is generated.

use factory_board_engine::fakes::{Fakes, ScriptedRun};
use factory_board_engine::gates::{self, Verdict};
use factory_board_engine::pr::AGENT_GH_CONFIG_DIR;
use factory_board_engine::{
    Card, CardKind, Command, Engine, EngineError, Event, Mover, Phase, Plan, PlanState, ProofContext,
    ProofItem, ProofKind, ProofOutcome, ProofRunner, ResultStatus, Status, TimelineKind,
};
use std::sync::Arc;

const FACTORY_TOML: &str = r#"
[repo]
base_branch = "main"

[agent]
agent = "claude"
allowed_env = ["PATH", "HOME", "GH_TOKEN", "GITHUB_TOKEN", "GH_CONFIG_DIR"]

[worktree]
setup = ["createdb {db}"]

[[checks]]
name = "build"
command = "cargo build"

[[checks]]
name = "engine tests"
command = "cargo test"

[limits]
retries = 2
"#;

const BODY_EXPORT: &str = "Export the board.\n\n## Acceptance criteria\n\n1. Export writes a file\n2. Export is listed on the page\n";
const BODY_IMPORT: &str = "Import a board.\n\n## Acceptance criteria\n\n1. Import reads a file\n";

/// A UI proof runner for the tests: stores a before and an after screenshot and proves criterion 1.
struct UiShots;
impl ProofRunner for UiShots {
    fn kind(&self) -> ProofKind {
        ProofKind::Ui
    }
    fn prove(&self, ctx: &ProofContext) -> Result<ProofOutcome, EngineError> {
        let before = ctx.folder.write("ui/before.png", b"PNG-BEFORE")?;
        let after = ctx.folder.write("ui/after.png", b"PNG-AFTER")?;
        Ok(ProofOutcome {
            items: vec![ProofItem {
                kind: ProofKind::Ui,
                name: "morning-review".into(),
                status: ResultStatus::Passed,
                summary: "Before and after of the review screen".into(),
                files: vec![before, after.clone()],
                failure: None,
            }],
            evidence: ctx.criteria.iter().filter(|c| c.recipe.as_deref() == Some("morning-review")).map(|c| (c.number, after.clone())).collect(),
        })
    }
}

fn ticket(id: u64, title: &str, body: &str, group: &[u64]) -> (Card, String, Plan) {
    (
        Card { id, title: title.into(), phase: Phase::new("Build"), waiting: true, status: Status::Idle, kind: CardKind::Ticket, created_at: 0 , origin: Default::default()},
        body.to_string(),
        Plan {
            summary: format!("Plan for {title}"),
            proof_kinds: vec![ProofKind::Ui],
            criteria: vec![factory_board_engine::CriterionPlan { number: 1, proof: ProofKind::Ui, recipe: Some("morning-review".into()), page: None, ..Default::default() }],
            split: Default::default(),
            decisions: vec![], pr_group: group.to_vec(),
            state: PlanState::Approved,
            notes: vec![],
            approved_at: Some(1),
        },
    )
}

/// Tickets built and proved, each sent to Review (the second criterion of #7 is approved unproved).
fn reviewed(fakes: &Fakes, tickets: Vec<(Card, String, Plan)>) -> Engine {
    fakes.repo.put("factory.toml", FACTORY_TOML);
    {
        let mut state = fakes.store.saved.lock().unwrap();
        for (card, body, plan) in &tickets {
            state.cards.push(card.clone());
            state.github.issues.entry(card.id).or_default().body = body.clone();
            state.plans.insert(card.id, plan.clone());
        }
    }
    fakes.agent.reviewer_finds_nothing();
    let mut engine = Engine::new(fakes.ports(100)).unwrap();
    engine.register_proof_runner(Arc::new(UiShots));
    for (card, _, _) in &tickets {
        let id = card.id;
        fakes.agent.scripted.lock().unwrap().push(ScriptedRun::clean("s", &["Built it"], 0.1, 3));
        fakes.agent.scripted.lock().unwrap().push(ScriptedRun::judging(&[(1, factory_board_engine::Verdict::Shown, "ok")], 0.0));
        engine.dispatch(Command::StartRun { card: id, repo: "/repo".into(), prompt: None }).unwrap();
        engine.dispatch(Command::MoveCard { card: id, to: Phase::new("Checks"), by: Mover::Agent }).unwrap();
        engine.dispatch(Command::RunProving { card: id, repo: "/repo".into() }).unwrap();
        engine.dispatch(Command::SendToReview { card: id, approve_unproved: true }).unwrap();
    }
    engine
}

fn two_tickets(fakes: &Fakes) -> Engine {
    reviewed(
        fakes,
        vec![
            ticket(7, "Export", BODY_EXPORT, &[7, 8]),
            ticket(8, "Import", BODY_IMPORT, &[7, 8]),
        ],
    )
}

fn open(engine: &mut Engine) -> Vec<Event> {
    engine.dispatch(Command::OpenPullRequest { card: 7, repo: "/repo".into() }).unwrap()
}

fn review_of(engine: &Engine) -> u64 {
    *engine.state().pull_requests.keys().next().expect("a pull request was opened")
}

#[test]
fn the_board_pushes_the_branch_and_opens_one_draft_pr_that_several_tickets_share() {
    let fakes = Fakes::new();
    let mut engine = two_tickets(&fakes);
    let events = open(&mut engine);

    // The board pushed the lead's branch and opened a single draft PR into the base branch.
    assert_eq!(fakes.github.pushes(), vec![("/fake/worktrees/card-7".to_string(), "factory/card-7".to_string())]);
    let prs = fakes.github.pull_requests();
    assert_eq!(prs.len(), 1);
    assert!(prs[0].draft);
    assert_eq!((prs[0].head.as_str(), prs[0].base.as_str()), ("factory/card-7", "main"));
    assert_eq!(prs[0].title, "Export (+1 more tickets)");

    // One Review card, whose id is the PR number, carries both Tickets.
    let review = review_of(&engine);
    assert_eq!(review, prs[0].number);
    let page = engine.card_page(review).unwrap();
    assert_eq!(page.card.kind, CardKind::Review);
    assert_eq!(page.card.phase, Phase::new("Review"));
    assert_eq!(page.carries.iter().map(|c| c.id).collect::<Vec<_>>(), vec![7, 8]);
    assert_eq!(page.pull_request.unwrap().url, prs[0].url);
    // The board is told what the Review card carries, so it can draw them as one group.
    assert_eq!(engine.kanban().carries.get(&review), Some(&vec![7, 8]));
    // Each carried Ticket points at the same PR and has it on its timeline.
    for t in [7, 8] {
        let page = engine.card_page(t).unwrap();
        assert_eq!(page.pull_request.unwrap().number, review);
        assert!(page.timeline.iter().any(|e| e.kind == TimelineKind::PullRequestOpened));
    }
    assert!(events.iter().any(|e| matches!(e, Event::PullRequestOpened { review: r, tickets, .. } if *r == review && tickets == &vec![7, 8])));

    // A second open for a carried Ticket is refused: the PR is shared, not duplicated.
    let again = engine.dispatch(Command::OpenPullRequest { card: 8, repo: "/repo".into() });
    assert!(again.unwrap_err().to_string().contains("already has pull request"));
    assert_eq!(fakes.github.pull_requests().len(), 1);
}

#[test]
fn a_ticket_that_is_not_in_review_blocks_the_pull_request_with_a_plain_fix() {
    let fakes = Fakes::new();
    let mut engine = two_tickets(&fakes);
    // Rework on #8 is under way: it is back in Checks.
    engine.dispatch(Command::MoveCard { card: 8, to: Phase::new("Checks"), by: Mover::Founder }).unwrap();
    let err = engine.dispatch(Command::OpenPullRequest { card: 7, repo: "/repo".into() }).unwrap_err();
    assert!(err.to_string().contains("card #8 is in Checks, not in review"), "{err}");
    assert!(fakes.github.pushes().is_empty() && fakes.github.pull_requests().is_empty());
}

#[test]
fn a_failed_push_fails_the_command_and_changes_nothing() {
    let fakes = Fakes::new();
    let mut engine = two_tickets(&fakes);
    fakes.github.fail_push(true);
    let before = engine.state().clone();
    assert!(engine.dispatch(Command::OpenPullRequest { card: 7, repo: "/repo".into() }).is_err());
    assert_eq!(engine.state(), &before);
    assert!(fakes.github.pull_requests().is_empty());
}

#[test]
fn the_body_has_six_fixed_sections_in_order() {
    let fakes = Fakes::new();
    let mut engine = two_tickets(&fakes);
    open(&mut engine);
    let body = fakes.github.pull_request(review_of(&engine)).body;

    let headings: Vec<&str> = body.lines().filter(|l| l.starts_with("## ")).collect();
    assert_eq!(headings, vec!["## Summary", "## Tickets", "## Proof", "## Checks", "## Gates", "## Earlier runs"]);

    // Summary: the agent's words, labelled unverified.
    assert!(body.contains("Written by the agent. Unverified"));
    assert!(body.contains("**#7 Export**: Plan for Export"));
    // Checks come from the stored run, in the order they ran.
    let build = body.find("- passed: build (`cargo build`)").expect("build check");
    let tests = body.find("- passed: engine tests (`cargo test`)").expect("test check");
    assert!(build < tests);
    // Proof lists the item and the screenshots hosted by GitHub.
    assert!(body.contains("**morning-review** (screenshot): passed. Before and after of the review screen"));
    assert!(body.contains("![morning-review (before.png)](https://github.com/user-attachments/assets/ticket-7-ui-before.png)"), "{body}");
    assert!(body.contains("https://github.com/user-attachments/assets/ticket-8-ui-after.png"));
    // Gates: nothing gated here, but the founder's approval to merge unproved is recorded.
    assert!(body.contains("PR ready for review: the founder approved unproved criteria 2"));
    // Earlier runs: the section is always there and collapsed.
    assert!(body.contains("<details>\n<summary>Earlier runs (0)</summary>"));
    assert!(body.trim_end().ends_with("</details>"));
}

#[test]
fn an_unproved_criterion_is_bold_with_the_founders_approval_recorded() {
    let fakes = Fakes::new();
    let mut engine = two_tickets(&fakes);
    open(&mut engine);
    let body = fakes.github.pull_request(review_of(&engine)).body;
    let tickets_section = body.split("## Tickets").nth(1).unwrap().split("## Proof").next().unwrap();

    assert!(tickets_section.contains("### #7 Export"));
    assert!(tickets_section.contains(
        "- [x] 1. Export writes a file (proved; evidence: `proof/card-7/run-1/ui/after.png`)"
    ), "{tickets_section}");
    assert!(tickets_section.contains(
        "- [ ] **2. Export is listed on the page (not proved; approved by the founder to merge unproved)**"
    ), "{tickets_section}");
    // The proved criterion of the other Ticket is not bold.
    assert!(tickets_section.contains("- [x] 1. Import reads a file (proved;"));
}

#[test]
fn the_body_shows_the_reviewers_verdict_and_reason_under_each_criterion() {
    let fakes = Fakes::new();
    let mut engine = two_tickets(&fakes);
    open(&mut engine);
    let body = fakes.github.pull_request(review_of(&engine)).body;
    let tickets_section = body.split("## Tickets").nth(1).unwrap().split("## Proof").next().unwrap();

    assert!(tickets_section.contains("  - Reviewer: shown. ok"), "{tickets_section}");
    // Criterion 2 of #7 had no evidence, so it is not shown.
    let export = tickets_section.split("### #8").next().unwrap();
    assert_eq!(export.matches("Reviewer: shown").count(), 1, "{export}");
}

#[test]
fn an_overridden_rejection_shows_the_verdict_and_the_founders_note() {
    let fakes = Fakes::new();
    let engine = two_tickets(&fakes);
    {
        let mut state = fakes.store.saved.lock().unwrap();
        let run = state.proving.get_mut(&7).unwrap().runs.last_mut().unwrap();
        run.verdicts = vec![factory_board_engine::CriterionJudgement {
            criterion: String::new(),
            number: 1,
            verdict: factory_board_engine::Verdict::Wrong,
            reason: "The screenshot shows a blank page".into(),
            evidence: None,
            overridden: Some(factory_board_engine::ChecklistOverride { note: "Loads slowly in CI".into(), at: 5 }),
        }];
    }
    drop(engine);
    let mut engine = Engine::new(fakes.ports(100)).unwrap();
    open(&mut engine);
    let body = fakes.github.pull_request(review_of(&engine)).body;

    assert!(
        body.contains("  - Reviewer: does not hold. The screenshot shows a blank page. Overridden by the founder: Loads slowly in CI"),
        "{body}"
    );
}

#[test]
fn a_rework_edits_the_same_pr_to_show_the_latest_run_and_collapse_the_earlier_one() {
    let fakes = Fakes::new();
    let mut engine = two_tickets(&fakes);
    open(&mut engine);
    let review = review_of(&engine);
    let url = fakes.github.pull_request(review).url;

    // Rework on #7: back to Checks, proved again (run 2), sent to review again.
    engine.dispatch(Command::MoveCard { card: 7, to: Phase::new("Checks"), by: Mover::Founder }).unwrap();
    fakes.agent.scripted.lock().unwrap().push(ScriptedRun::judging(&[(1, factory_board_engine::Verdict::Shown, "ok")], 0.0));
    engine.dispatch(Command::RunProving { card: 7, repo: "/repo".into() }).unwrap();
    engine.dispatch(Command::SendToReview { card: 7, approve_unproved: true }).unwrap();
    let events = engine.dispatch(Command::UpdatePullRequest { card: review, repo: "/repo".into() }).unwrap();

    assert!(events.iter().any(|e| matches!(e, Event::PullRequestUpdated { review: r, .. } if *r == review)));
    // Still one PR, same number and link, edited once and pushed again.
    let prs = fakes.github.pull_requests();
    assert_eq!(prs.len(), 1);
    assert_eq!((prs[0].number, prs[0].url.as_str(), prs[0].edits), (review, url.as_str(), 1));
    assert_eq!(fakes.github.pushes().len(), 2);
    assert_eq!(engine.state().pull_requests[&review].updates, 1);

    let body = &prs[0].body;
    // The latest run is shown; the earlier run is inside <details>.
    let tickets_part = body.split("## Earlier runs").next().unwrap();
    assert!(tickets_part.contains("Run 2 of 2."));
    assert!(tickets_part.contains("Run 1 of 1."), "ticket #8 was not reworked");
    assert!(!tickets_part.contains("#7 run 1"));
    let earlier = body.split("## Earlier runs").nth(1).unwrap();
    assert!(earlier.contains("<summary>Earlier runs (1)</summary>"));
    assert!(earlier.contains("- #7 run 1: passed."), "{earlier}");
    assert!(earlier.contains("</details>"));
    // The new run's screenshots are the ones attached.
    assert!(prs[0].uploaded.iter().any(|n| n == "ticket-7-ui-after.png"));
    assert!(engine.card_page(review).unwrap().timeline.iter().any(|e| e.kind == TimelineKind::PullRequestUpdated));
}

#[test]
fn updating_a_card_with_no_pull_request_is_refused() {
    let fakes = Fakes::new();
    let mut engine = two_tickets(&fakes);
    let err = engine.dispatch(Command::UpdatePullRequest { card: 7, repo: "/repo".into() }).unwrap_err();
    assert!(err.to_string().contains("has no pull request"));
}

#[test]
fn a_rejected_screenshot_upload_warns_on_the_timeline_and_does_not_fail() {
    let fakes = Fakes::new();
    let mut engine = two_tickets(&fakes);
    fakes.github.reject_uploads(true);
    let events = open(&mut engine);

    // The PR exists and the command succeeded.
    let review = review_of(&engine);
    assert_eq!(fakes.github.pull_requests().len(), 1);
    assert!(fakes.github.pull_request(review).uploaded.is_empty());
    assert!(!fakes.github.pull_request(review).body.contains("user-attachments"));
    // The board says so, on the Review card and on each Ticket, and in an event.
    for card in [review, 7, 8] {
        let warning = engine
            .card_page(card)
            .unwrap()
            .timeline
            .into_iter()
            .find(|e| e.kind == TimelineKind::PullRequestWarning)
            .unwrap_or_else(|| panic!("no warning on #{card}"));
        assert!(warning.text.contains("GitHub rejected the upload of 4 image(s)"), "{}", warning.text);
    }
    assert!(events.iter().any(|e| matches!(e, Event::PullRequestWarning { .. })));
}

#[test]
fn a_single_ticket_pr_has_no_per_ticket_sub_headings() {
    let fakes = Fakes::new();
    let mut engine = reviewed(&fakes, vec![ticket(7, "Export", BODY_EXPORT, &[])]);
    open(&mut engine);
    let pr = fakes.github.pull_requests().remove(0);
    assert_eq!(pr.title, "Export");
    assert!(!pr.body.contains("#### #7"));
    assert_eq!(engine.state().carries[&pr.number], vec![7]);
}

#[test]
fn the_agents_credential_cannot_merge_or_open_pull_requests() {
    let fakes = Fakes::new();
    let _engine = two_tickets(&fakes);

    let requests = fakes.agent.requests.lock().unwrap().clone();
    assert!(!requests.is_empty());
    for request in &requests {
        // The project file listed the board's login variables; none reach the agent.
        for name in ["GH_TOKEN", "GITHUB_TOKEN", "GH_ENTERPRISE_TOKEN", "GH_HOST"] {
            assert!(!request.allowed_env.iter().any(|n| n == name), "{name} leaked into allowed_env");
            assert!(!request.env.iter().any(|(n, _)| n == name), "{name} leaked into env");
        }
        // `GH_CONFIG_DIR` is pinned to an empty place, so `gh` is signed out for the agent.
        assert!(!request.allowed_env.iter().any(|n| n == "GH_CONFIG_DIR"));
        assert!(request.env.contains(&("GH_CONFIG_DIR".to_string(), AGENT_GH_CONFIG_DIR.to_string())));

        // Merge is never allowed, and not even approvable; opening a PR needs the founder.
        let tool = |c: &str| serde_json::json!({ "tool_name": "Bash", "tool_input": { "command": c } }).to_string();
        assert!(matches!(
            gates::guard(&request.gate, &tool("gh pr merge 12 --squash")),
            Verdict::Deny { .. }
        ));
        assert!(matches!(gates::guard(&request.gate, &tool("gh pr merge 12 --admin")), Verdict::Deny { .. }));
        // A read-only run (the reviewer) is not even asked: it is refused.
        let create = gates::guard(&request.gate, &tool("gh pr create --draft"));
        assert!(if request.gate.read_only { matches!(create, Verdict::Deny { .. }) } else { matches!(create, Verdict::Ask { .. }) });
        assert!(matches!(gates::guard(&request.gate, &tool("git push origin main")), Verdict::Deny { .. }));
    }
}
