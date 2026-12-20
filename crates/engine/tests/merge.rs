//! Merging from the board through the engine interface, with fake GitHub. Only the founder's
//! command merges; the configured method is used; a gate badge needs an explicit approval
//! first; GitHub's own refusal is shown on the card and changes nothing.

use factory_board_engine::fakes::{Fakes, ScriptedRun};
use factory_board_engine::{
    Card, CardKind, Command, Engine, EngineError, Event, IssueState, Mover, Phase, Plan, PlanState, Status,
    TimelineKind,
};

fn toml(method: &str) -> String {
    format!(
        r#"
[repo]
base_branch = "main"

[repo.merge_method]
main = "{method}"

[worktree]
setup = []

[[checks]]
name = "tests"
command = "cargo test"

[gates]
migration_paths = ["db/migrations/**"]
auth_paths = []

[limits]
retries = 2
"#
    )
}

const BODY: &str = "Do it.\n\n## Acceptance criteria\n\n1. It works\n";

/// Fake GitHub holds issues #1 and #2 (Tickets) and #3 (their Spec); the board holds the two
/// Tickets built, proved and in Review with one pull request. `changed` is what each Ticket's
/// diff touches.
fn in_review(fakes: &Fakes, method: &str, changed: [&[&str]; 2]) -> Engine {
    for title in ["Export", "Import", "Spec: boards"] {
        fakes.github.file_issue(title, BODY, &[]);
    }
    fakes.github.link_sub_issue(3, 1);
    fakes.github.link_sub_issue(3, 2);
    fakes.repo.put("factory.toml", &toml(method));
    {
        let mut state = fakes.store.saved.lock().unwrap();
        state.github.repo = Some("fake/repo".into());
        for (id, title) in [(1, "Export"), (2, "Import")] {
            state.cards.push(Card {
                id,
                title: title.into(),
                phase: Phase::new("Building"), waiting: true,
                status: Status::Idle,
                kind: CardKind::Ticket,
                created_at: 0, origin: Default::default(),
            });
            state.plans.insert(
                id,
                Plan {
                    summary: format!("Plan for {title}"),
                    proof_kinds: vec![],
                    criteria: Default::default(),
                    split: Default::default(),
                    pr_group: vec![1, 2],
                    state: PlanState::Approved,
                    notes: vec![],
                    approved_at: Some(1),
                },
            );
        }
    }
    fakes.agent.reviewer_finds_nothing();
    let mut engine = Engine::new(fakes.ports(100)).unwrap();
    engine.dispatch(Command::Sync).unwrap();
    for (id, files) in [(1, changed[0]), (2, changed[1])] {
        fakes.worktrees.set_changed_files(files);
        fakes.agent.scripted.lock().unwrap().push(ScriptedRun::clean("s", &["Built it"], 0.1, 3));
        engine.dispatch(Command::StartRun { card: id, repo: "/repo".into(), prompt: None }).unwrap();
        engine.dispatch(Command::MoveCard { card: id, to: Phase::new("Proving"), by: Mover::Agent }).unwrap();
        engine.dispatch(Command::RunProving { card: id, repo: "/repo".into() }).unwrap();
        engine.dispatch(Command::SendToReview { card: id, approve_unproved: true }).unwrap();
    }
    engine.dispatch(Command::OpenPullRequest { card: 1, repo: "/repo".into() }).unwrap();
    engine
}

fn clean(fakes: &Fakes) -> Engine {
    in_review(fakes, "squash", [&["src/app.ts"], &["src/lib.ts"]])
}

fn review_of(engine: &Engine) -> u64 {
    *engine.state().pull_requests.keys().next().expect("a pull request was opened")
}

fn merge(engine: &mut Engine, review: u64) -> Result<Vec<Event>, EngineError> {
    engine.dispatch(Command::MergePullRequest { card: review, repo: "/repo".into() })
}

fn phase(engine: &Engine, card: u64) -> Phase {
    engine.state().cards.iter().find(|c| c.id == card).unwrap().phase.clone()
}

fn spec_progress(engine: &Engine) -> (usize, usize) {
    let s = engine.specs().into_iter().find(|s| s.id == 3).unwrap();
    (s.shipped, s.total)
}

#[test]
fn the_founders_merge_uses_the_configured_method_and_ships_what_the_pr_carries() {
    for method in ["squash", "merge", "rebase"] {
        let fakes = Fakes::new();
        let mut engine = in_review(&fakes, method, [&["src/app.ts"], &["src/lib.ts"]]);
        let review = review_of(&engine);
        assert!(!fakes.github.pull_request(review).merged, "nothing merges before the founder asks");

        let events = merge(&mut engine, review).unwrap();

        let pr = fakes.github.pull_request(review);
        assert!(pr.merged && !pr.draft);
        assert_eq!(pr.merge_method.as_deref(), Some(method));
        assert!(events.iter().any(|e| matches!(e, Event::PullRequestMerged { review: r, tickets, .. } if *r == review && tickets == &vec![1, 2])));
        for card in [review, 1, 2] {
            assert_eq!(phase(&engine, card), Phase::done(), "#{card}");
            let page = engine.card_page(card).unwrap();
            assert!(page.timeline.iter().any(|e| e.kind == TimelineKind::PullRequestMerged), "#{card} timeline");
        }
        assert!(!engine.state().pull_requests[&review].draft);
    }
}

#[test]
fn after_a_merge_the_issues_are_closed_the_spec_rolls_up_and_board_and_github_agree() {
    let fakes = Fakes::new();
    let mut engine = clean(&fakes);
    let review = review_of(&engine);
    assert_eq!(spec_progress(&engine), (0, 2));

    merge(&mut engine, review).unwrap();

    assert_eq!(fakes.github.issue(1).state, IssueState::Closed);
    assert_eq!(fakes.github.issue(2).state, IssueState::Closed);
    assert_eq!(fakes.github.issue(3).state, IssueState::Open, "the Spec is not closed by a merge");
    assert_eq!(spec_progress(&engine), (2, 2));

    // A sync changes nothing: the board and GitHub already agree.
    engine.dispatch(Command::Sync).unwrap();
    for id in [1, 2] {
        assert_eq!(phase(&engine, id), Phase::done());
        assert_eq!(engine.state().github.issues[&id].state, IssueState::Closed);
    }
    assert_eq!(spec_progress(&engine), (2, 2));
    assert!(engine.state().github.outbox.is_empty());
}

#[test]
fn a_close_that_fails_stays_queued_and_the_next_sync_sends_it() {
    let fakes = Fakes::new();
    let mut engine = clean(&fakes);
    let review = review_of(&engine);
    // The merge itself goes through; only the issue close cannot be sent right now.
    fakes.github.fail_close(true);
    merge(&mut engine, review).unwrap();
    assert_eq!(fakes.github.issue(1).state, IssueState::Open);
    assert_eq!(phase(&engine, 1), Phase::done());
    assert!(fakes.github.pull_request(review).merged);

    fakes.github.fail_close(false);
    engine.dispatch(Command::Sync).unwrap();
    assert_eq!(fakes.github.issue(1).state, IssueState::Closed);
    assert_eq!(fakes.github.issue(2).state, IssueState::Closed);
    assert_eq!(phase(&engine, 1), Phase::done());
    assert!(engine.state().github.outbox.is_empty());
}

#[test]
fn a_gated_diff_cannot_merge_until_the_founder_approves_the_gate_and_the_approval_is_on_the_timeline() {
    let fakes = Fakes::new();
    let mut engine = in_review(&fakes, "squash", [&["src/app.ts", "db/migrations/001_users.sql"], &["src/lib.ts"]]);
    let review = review_of(&engine);

    // The Review card shows the badge of what its Tickets touch.
    let page = engine.card_page(review).unwrap();
    let badge: Vec<String> = page.gated_paths.iter().map(|g| g.path.clone()).collect();
    assert_eq!(badge, vec!["db/migrations/001_users.sql".to_string()]);
    assert!(!page.merge_gate_approved);

    let err = merge(&mut engine, review).unwrap_err();
    assert!(err.to_string().contains("db/migrations/001_users.sql") && err.to_string().contains("approve"), "{err}");
    assert!(!fakes.github.pull_request(review).merged);
    assert_eq!(phase(&engine, review), Phase::new("Review"));

    let events = engine.dispatch(Command::ApproveMergeGate { card: review }).unwrap();
    assert!(events.iter().any(|e| matches!(e, Event::MergeGateApproved { review: r } if *r == review)));
    assert!(engine.card_page(review).unwrap().merge_gate_approved);
    for card in [review, 1] {
        let entry = engine
            .card_page(card)
            .unwrap()
            .timeline
            .into_iter()
            .find(|e| e.kind == TimelineKind::MergeGateApproved)
            .unwrap_or_else(|| panic!("approval not on #{card}"));
        assert!(entry.text.contains("db/migrations/001_users.sql"), "{}", entry.text);
    }

    merge(&mut engine, review).unwrap();
    assert!(fakes.github.pull_request(review).merged);
}

#[test]
fn a_changed_skill_or_orchestrator_instruction_file_cannot_merge_until_the_founder_approves() {
    for path in [".claude/skills/write/SKILL.md", ".claude/skills/write/notes/tone.md", ".claude/orchestrator/software.md"] {
        let fakes = Fakes::new();
        let mut engine = in_review(&fakes, "squash", [&["src/app.ts", path], &["src/lib.ts"]]);
        let review = review_of(&engine);
        let badge: Vec<String> = engine.card_page(review).unwrap().gated_paths.iter().map(|g| g.path.clone()).collect();
        assert_eq!(badge, vec![path.to_string()]);

        let err = merge(&mut engine, review).unwrap_err();
        assert!(err.to_string().contains(path) && err.to_string().contains("approve"), "{err}");
        assert!(!fakes.github.pull_request(review).merged);

        engine.dispatch(Command::ApproveMergeGate { card: review }).unwrap();
        merge(&mut engine, review).unwrap();
        assert!(fakes.github.pull_request(review).merged, "{path}");
    }
}

#[test]
fn approving_a_gate_that_is_not_there_is_refused() {
    let fakes = Fakes::new();
    let mut engine = clean(&fakes);
    let review = review_of(&engine);
    let err = engine.dispatch(Command::ApproveMergeGate { card: review }).unwrap_err();
    assert!(err.to_string().contains("no gated paths"), "{err}");
}

#[test]
fn an_approval_does_not_cover_gated_files_that_a_later_rework_adds() {
    let fakes = Fakes::new();
    let mut engine = in_review(&fakes, "squash", [&["db/migrations/001_users.sql"], &["src/lib.ts"]]);
    let review = review_of(&engine);
    engine.dispatch(Command::ApproveMergeGate { card: review }).unwrap();

    // Rework of #2 now touches a migration too.
    engine.dispatch(Command::MoveCard { card: 2, to: Phase::new("Building"), by: Mover::Founder }).unwrap();
    fakes.worktrees.set_changed_files(&["db/migrations/002_more.sql"]);
    fakes.agent.scripted.lock().unwrap().push(ScriptedRun::clean("s2", &["Reworked"], 0.1, 3));
    engine.dispatch(Command::ResumeRun { card: 2, repo: "/repo".into() }).unwrap();
    engine.dispatch(Command::MoveCard { card: 2, to: Phase::new("Proving"), by: Mover::Agent }).unwrap();
    engine.dispatch(Command::RunProving { card: 2, repo: "/repo".into() }).unwrap();
    engine.dispatch(Command::SendToReview { card: 2, approve_unproved: true }).unwrap();

    let err = merge(&mut engine, review).unwrap_err();
    assert!(err.to_string().contains("db/migrations/002_more.sql"), "{err}");
    assert!(!fakes.github.pull_request(review).merged);
}

#[test]
fn when_github_refuses_the_merge_the_card_says_so_plainly_and_nothing_changes() {
    let fakes = Fakes::new();
    let mut engine = clean(&fakes);
    let review = review_of(&engine);
    fakes.github.refuse_merge("Required status check \"build\" is expected. Branch protection blocks this merge.");
    let before_cards = engine.state().cards.clone();

    let events = merge(&mut engine, review).unwrap();

    let reason = events
        .iter()
        .find_map(|e| match e {
            Event::MergeRefused { review: r, reason } if *r == review => Some(reason.clone()),
            _ => None,
        })
        .expect("a refusal event");
    assert!(reason.contains("Branch protection blocks this merge"), "{reason}");
    // Nothing moved, nothing closed, nothing merged.
    assert_eq!(engine.state().cards, before_cards);
    assert!(!fakes.github.pull_request(review).merged);
    assert_eq!(fakes.github.issue(1).state, IssueState::Open);
    assert!(engine.state().github.outbox.is_empty());
    // The card says why, on the Review card and on each Ticket.
    for card in [review, 1, 2] {
        let entry = engine
            .card_page(card)
            .unwrap()
            .timeline
            .into_iter()
            .find(|e| e.kind == TimelineKind::MergeRefused)
            .unwrap_or_else(|| panic!("no refusal on #{card}"));
        assert!(entry.text.contains("GitHub refused the merge") && entry.text.contains("Branch protection"), "{}", entry.text);
    }

    // Once the protection is satisfied the same click works.
    fakes.github.allow_merge();
    merge(&mut engine, review).unwrap();
    assert!(fakes.github.pull_request(review).merged);
}

#[test]
fn an_agent_cannot_ship_a_review_card_and_neither_can_a_bare_move() {
    let fakes = Fakes::new();
    let mut engine = clean(&fakes);
    let review = review_of(&engine);

    // The agent mover is refused at the gate, and the refusal is recorded.
    for card in [review, 1] {
        let events = engine.dispatch(Command::MoveCard { card, to: Phase::done(), by: Mover::Agent }).unwrap();
        assert!(matches!(events[0], Event::MoveRefused { .. }), "{events:?}");
        assert_eq!(phase(&engine, card), Phase::new("Review"));
    }
    // Even the founder cannot skip the merge by moving a card that has a pull request.
    for card in [review, 1] {
        let events = engine.dispatch(Command::MoveCard { card, to: Phase::done(), by: Mover::Founder }).unwrap();
        assert!(matches!(&events[0], Event::MoveRefused { reason, .. } if reason.contains("Merge")), "{events:?}");
        assert_eq!(phase(&engine, card), Phase::new("Review"));
    }
    assert!(!fakes.github.pull_request(review).merged);
    assert_eq!(fakes.github.issue(1).state, IssueState::Open);
}

#[test]
fn only_a_review_card_with_an_open_pull_request_can_be_merged() {
    let fakes = Fakes::new();
    let mut engine = clean(&fakes);
    let err = merge(&mut engine, 1).unwrap_err();
    assert!(err.to_string().contains("not a pull request's Review card"), "{err}");

    let review = review_of(&engine);
    merge(&mut engine, review).unwrap();
    let again = merge(&mut engine, review).unwrap_err();
    assert!(again.to_string().contains("already merged"), "{again}");
}

fn status(engine: &Engine, card: u64) -> Status {
    engine.state().cards.iter().find(|c| c.id == card).unwrap().status
}

#[test]
fn a_pull_request_merged_on_github_ships_its_cards_on_the_next_sync() {
    let fakes = Fakes::new();
    let mut engine = clean(&fakes);
    let review = review_of(&engine);
    let tickets = engine.state().pull_requests[&review].tickets.clone();
    engine.dispatch(Command::Sync).unwrap();
    assert_ne!(phase(&engine, review), Phase::done());

    fakes.github.edit_pull(review, |p| {
        p.merged = true;
        p.draft = false;
    });
    engine.dispatch(Command::Sync).unwrap();

    for card in tickets.iter().copied().chain([review]) {
        assert_eq!(phase(&engine, card), Phase::done(), "#{card}");
        assert!(engine.timeline(card).iter().any(|e| e.text.starts_with("Merged on GitHub")), "#{card}");
    }
    assert!(!engine.state().pull_requests[&review].draft);
    assert!(engine.sync_status().updated >= 2);
    let before = engine.timeline(review).len();
    engine.dispatch(Command::Sync).unwrap();
    assert_eq!(engine.timeline(review).len(), before, "said once");
}

#[test]
fn a_pull_request_closed_without_merging_asks_the_founder_and_a_reopened_one_is_in_review_again() {
    let fakes = Fakes::new();
    let mut engine = clean(&fakes);
    let review = review_of(&engine);
    let lead = engine.state().pull_requests[&review].lead;
    let in_review = phase(&engine, review);

    fakes.github.edit_pull(review, |p| p.closed = true);
    engine.dispatch(Command::Sync).unwrap();
    assert_eq!(phase(&engine, review), Phase::done());
    assert_eq!((phase(&engine, lead), status(&engine, lead)), (in_review.clone(), Status::NeedsYou));

    fakes.github.edit_pull(review, |p| p.closed = false);
    engine.dispatch(Command::Sync).unwrap();
    assert_eq!(phase(&engine, review), in_review);
    assert_eq!(status(&engine, lead), Status::Idle);
}

#[test]
fn a_merge_made_on_the_board_is_not_followed_twice() {
    let fakes = Fakes::new();
    let mut engine = clean(&fakes);
    let review = review_of(&engine);
    merge(&mut engine, review).unwrap();
    fakes.github.edit_pull(review, |_| {});
    engine.dispatch(Command::Sync).unwrap();
    assert!(!engine.timeline(review).iter().any(|e| e.text.starts_with("Merged on GitHub")));
}

#[test]
fn a_merge_in_the_background_shows_as_merging_and_is_asked_once() {
    let fakes = Fakes::new();
    let mut engine = clean(&fakes);
    let review = review_of(&engine);

    let job = engine.start_merge(review, "/repo").unwrap();

    assert!(!fakes.github.pull_request(review).merged, "GitHub is asked by the job, not before");
    assert!(engine.card_page(review).unwrap().merging && engine.card_page(1).unwrap().merging);
    assert!(engine.start_merge(review, "/repo").unwrap_err().to_string().contains("being merged"));
    assert!(merge(&mut engine, review).is_err());

    let report = job.execute(&mut |_| {}, &mut |_| vec![]);
    let done = engine.finish_job(&job, report).unwrap();

    assert!(done.events.iter().any(|e| matches!(e, Event::PullRequestMerged { review: r, .. } if *r == review)));
    assert!(done.next.is_empty());
    assert!(fakes.github.pull_request(review).merged);
    assert!(engine.card_page(1).unwrap().card.phase.is_done());
    assert!(!engine.card_page(review).unwrap().merging);
}

#[test]
fn a_background_merge_github_refuses_leaves_everything_and_can_be_asked_again() {
    let fakes = Fakes::new();
    let mut engine = clean(&fakes);
    let review = review_of(&engine);
    fakes.github.refuse_merge("Branch protection blocks this merge.");
    let before = engine.state().cards.clone();

    let job = engine.start_merge(review, "/repo").unwrap();
    let report = job.execute(&mut |_| {}, &mut |_| vec![]);
    let done = engine.finish_job(&job, report).unwrap();

    assert!(done.events.iter().any(|e| matches!(e, Event::MergeRefused { .. })));
    assert_eq!(engine.state().cards, before);
    assert!(engine.start_merge(review, "/repo").is_ok());
}

#[test]
fn a_merge_refused_over_conflicts_can_be_sent_back_to_fix_them() {
    let fakes = Fakes::new();
    let mut engine = clean(&fakes);
    let review = review_of(&engine);
    assert!(!engine.card_page(review).unwrap().conflicted);
    fakes.github.refuse_merge("Pull Request has merge conflicts");
    merge(&mut engine, review).unwrap();
    assert!(engine.card_page(review).unwrap().conflicted);

    engine.dispatch(Command::FixConflicts { card: review, repo: "/repo".into() }).unwrap();

    assert!(!engine.card_page(review).unwrap().conflicted);
    assert_eq!(engine.card_page(1).unwrap().card.phase, Phase::new("Building"));
    fakes.agent.scripted.lock().unwrap().push(ScriptedRun::clean("s2", &["Merged it"], 0.1, 3));
    engine.dispatch(Command::ResumeRun { card: 1, repo: "/repo".into() }).unwrap();
    let prompt = fakes.agent.requests.lock().unwrap().last().unwrap().prompt.clone();
    assert!(prompt.contains("git merge origin/"), "{prompt}");
}

/// With the Orchestrator on, the founder's merge was the go-ahead: nobody has to press again.
#[test]
fn with_the_orchestrator_on_a_conflict_goes_back_by_itself() {
    for background in [false, true] {
        let fakes = Fakes::new();
        let mut engine = clean(&fakes);
        let review = review_of(&engine);
        engine.dispatch(Command::SetOrchestrator { repo: "/repo".into(), enabled: true }).unwrap();
        fakes.github.refuse_merge("Pull Request has merge conflicts");

        let events = if background {
            let job = engine.start_merge(review, "/repo").unwrap();
            let report = job.execute(&mut |_| {}, &mut |_| vec![]);
            engine.finish_job(&job, report).unwrap().events
        } else {
            merge(&mut engine, review).unwrap()
        };

        assert!(events.iter().any(|e| matches!(e, Event::MergeRefused { .. })));
        assert!(events.iter().any(|e| matches!(e, Event::ChangesRequested { review: r, card: 1 } if *r == review)), "{events:?}");
        assert_eq!(phase(&engine, 1), Phase::new("Building"));
        assert!(!engine.card_page(review).unwrap().conflicted, "nothing left to press");
        let feedback = engine.state().proving[&1].feedback.clone().unwrap();
        assert!(feedback.contains("git merge origin/main"), "{feedback}");
        assert!(!fakes.github.pull_request(review).merged);
    }
}

#[test]
fn with_the_orchestrator_on_another_refusal_moves_nothing() {
    let fakes = Fakes::new();
    let mut engine = clean(&fakes);
    let review = review_of(&engine);
    engine.dispatch(Command::SetOrchestrator { repo: "/repo".into(), enabled: true }).unwrap();
    let before = engine.state().cards.clone();
    fakes.github.refuse_merge("Required status check is expected.");

    merge(&mut engine, review).unwrap();

    assert_eq!(engine.state().cards, before);
}

#[test]
fn another_refusal_is_not_called_a_conflict() {
    let fakes = Fakes::new();
    let mut engine = clean(&fakes);
    let review = review_of(&engine);
    fakes.github.refuse_merge("Required status check is expected.");
    merge(&mut engine, review).unwrap();

    assert!(!engine.card_page(review).unwrap().conflicted);
}

fn worktree(engine: &Engine, card: u64) -> Option<String> {
    engine.state().runs[&card].worktree.clone()
}

#[test]
fn a_merge_made_on_github_tears_down_its_cards_worktrees() {
    let fakes = Fakes::new();
    let mut engine = clean(&fakes);
    let review = review_of(&engine);
    assert!(worktree(&engine, 1).is_some() && worktree(&engine, 2).is_some());

    fakes.github.edit_pull(review, |p| p.merged = true);
    // GitHub closes the issue a merged pull request names, and the same pull may see both.
    fakes.github.set_issue_state(1, IssueState::Closed);
    let events = engine.dispatch(Command::Sync).unwrap();

    for card in [1, 2] {
        assert_eq!(worktree(&engine, card), None, "#{card}");
        assert!(events.contains(&Event::RunTornDown { card }), "#{card}");
    }
}

#[test]
fn a_pull_request_closed_without_merging_keeps_the_worktrees() {
    let fakes = Fakes::new();
    let mut engine = clean(&fakes);
    let review = review_of(&engine);

    fakes.github.edit_pull(review, |p| p.closed = true);
    engine.dispatch(Command::Sync).unwrap();

    assert!(worktree(&engine, 1).is_some() && worktree(&engine, 2).is_some());
}

#[test]
fn a_merged_worktree_with_uncommitted_changes_is_kept_and_the_card_says_why() {
    for on_github in [true, false] {
        let fakes = Fakes::new();
        let mut engine = clean(&fakes);
        let review = review_of(&engine);
        fakes.worktrees.set_branch_state(&["notes.txt"], 1);

        if on_github {
            fakes.github.edit_pull(review, |p| p.merged = true);
            engine.dispatch(Command::Sync).unwrap();
        } else {
            merge(&mut engine, review).unwrap();
        }

        assert_eq!(phase(&engine, 1), Phase::done());
        assert!(worktree(&engine, 1).is_some(), "on_github={on_github}");
        assert!(
            engine.timeline(1).iter().any(|e| e.kind == TimelineKind::TeardownFailed && e.text.contains("notes.txt")),
            "on_github={on_github}"
        );
    }
}
