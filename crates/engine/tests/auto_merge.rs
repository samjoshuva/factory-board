//! `[autopilot] merge_when_proved`: the board merges what is fully proved, with no click, and
//! leaves everything else for a person. Through the engine interface with fakes.

use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Arc;

use factory_board_engine::fakes::{Fakes, ScriptedRun, FAKE_HEAD};
use factory_board_engine::ports::{CiState, Clock, ReviewState};
use factory_board_engine::{
    Card, CardKind, Command, CriterionPlan, Engine, EngineError, Event, Mover, Phase, Plan, PlanState, ProofContext, ProofItem,
    ProofKind, ProofOutcome, ProofRunner, ResultStatus, ReviewResult, Status, TimelineKind, Verdict, IssueMirror, LOCAL_ID_BASE, SETTLE_SECS,
};

const BODY: &str = "Export the board.\n\n## Acceptance criteria\n\n1. Export writes a file\n";
const ON: &str = "\n[autopilot]\nmerge_when_proved = true\n";

fn toml(extra: &str) -> String {
    format!(
        "[repo]\nbase_branch = \"main\"\n\n[[checks]]\nname = \"build\"\ncommand = \"cargo build\"\n\n[gates]\nmigration_paths = [\"db/**\"]\nauth_paths = []\n\n[limits]\nretries = 2\n{extra}"
    )
}

struct Shots;
impl ProofRunner for Shots {
    fn kind(&self) -> ProofKind {
        ProofKind::Ui
    }
    fn prove(&self, ctx: &ProofContext) -> Result<ProofOutcome, EngineError> {
        let a = ctx.folder.write("ui/a.txt", b"export.csv")?;
        let item = ProofItem {
            kind: ProofKind::Ui,
            name: "export".into(),
            status: ResultStatus::Passed,
            summary: "Captured".into(),
            files: vec![a.clone()],
            failure: None,
        };
        Ok(ProofOutcome { items: vec![item], evidence: vec![(Some("a".into()), a)] })
    }
}

#[derive(Clone)]
struct Ticking(Arc<AtomicU64>);
impl Clock for Ticking {
    fn now_unix(&self) -> u64 {
        self.0.load(Ordering::SeqCst)
    }
}

struct Board {
    fakes: Fakes,
    engine: Engine,
    clock: Ticking,
    review: u64,
}

/// Ticket #1 built, proved, reviewed, sent to review and opened as a draft pull request, in a
/// project whose file ends with `extra`. `changed` is what its diff touches.
fn in_review(extra: &str, changed: &[&str]) -> Board {
    board(extra, changed, true, true)
}

fn local(criteria_proved: bool, changed: &str) -> Board {
    board(ON, &[changed], false, criteria_proved)
}

fn board(extra: &str, changed: &[&str], on_github: bool, criteria_proved: bool) -> Board {
    board_with(extra, changed, on_github, criteria_proved, None)
}

fn board_with(extra: &str, changed: &[&str], on_github: bool, criteria_proved: bool, patch: Option<&str>) -> Board {
    let id = if on_github { 1 } else { LOCAL_ID_BASE + 1 };
    let fakes = Fakes::new();
    if on_github {
        fakes.github.file_issue("Export", BODY, &[]);
    }
    fakes.repo.put("factory.toml", &toml(extra));
    {
        let mut state = fakes.store.saved.lock().unwrap();
        if on_github {
            state.github.repo = Some("fake/repo".into());
        } else {
            state.github.local_cards.push(id);
            state.github.issues.insert(id, IssueMirror { body: BODY.into(), ..Default::default() });
        }
        state.cards.push(Card {
            id,
            title: "Export".into(),
            phase: Phase::new("Building"),
            waiting: true,
            status: Status::Idle,
            kind: CardKind::Ticket,
            created_at: 0,
            origin: Default::default(),
        });
        state.plans.insert(
            id,
            Plan {
                summary: "Add export".into(),
                proof_kinds: vec![ProofKind::Ui],
                criteria: vec![CriterionPlan { number: 1, proof: ProofKind::Ui, recipe: Some("a".into()), page: None }],
                split: Default::default(),
                pr_group: vec![],
                state: PlanState::Approved,
                notes: vec![],
                approved_at: Some(1),
            },
        );
    }
    fakes.worktrees.set_changed_files(changed);
    if let Some(patch) = patch {
        fakes.worktrees.set_diff(patch);
    }
    let clock = Ticking(Arc::new(AtomicU64::new(1_000)));
    let mut ports = fakes.ports(0);
    ports.clock = Arc::new(clock.clone());
    let mut engine = Engine::new(ports).unwrap();
    engine.register_proof_runner(Arc::new(Shots));
    if on_github {
        engine.dispatch(Command::Sync).unwrap();
    }
    script(&fakes, ScriptedRun::clean("s", &["Built it"], 0.1, 3));
    engine.dispatch(Command::StartRun { card: id, repo: "/repo".into(), prompt: None }).unwrap();
    engine.dispatch(Command::MoveCard { card: id, to: Phase::new("Proving"), by: Mover::Agent }).unwrap();
    script(&fakes, ScriptedRun::judging(&[(1, if criteria_proved { Verdict::Shows } else { Verdict::CannotTell }, "The file is export.csv")], 0.1));
    script(&fakes, ScriptedRun::reviewing(ReviewResult::Pass, &[], 0.1));
    engine.dispatch(Command::RunProving { card: id, repo: "/repo".into() }).unwrap();
    let run = engine.card_page(id).unwrap().proving.unwrap().runs.last().unwrap().clone();
    assert!(run.passed, "{:?}", run.explanation);
    engine.dispatch(Command::SendToReview { card: id, approve_unproved: !criteria_proved }).unwrap();
    engine.dispatch(Command::SetOrchestrator { repo: "/repo".into(), enabled: true }).unwrap();
    let review = if on_github {
        engine.dispatch(Command::OpenPullRequest { card: id, repo: "/repo".into() }).unwrap();
        *engine.state().pull_requests.keys().next().expect("a pull request")
    } else {
        id
    };
    Board { fakes, engine, clock, review }
}

fn script(fakes: &Fakes, run: ScriptedRun) {
    fakes.agent.scripted.lock().unwrap().push(run);
}

impl Board {
    fn ready() -> Board {
        in_review(ON, &["src/export.rs"])
    }

    /// Everything the board has ready, run as the shell would.
    fn tick(&mut self) -> Vec<Event> {
        let ready = self.engine.take_ready_jobs();
        let mut events = ready.events;
        for job in ready.jobs {
            let report = job.execute(&mut |_| {}, &mut |_| vec![]);
            events.extend(self.engine.finish_job(&job, report).unwrap().events);
        }
        events
    }

    /// Pass the settling time, twice over: once to mark the draft ready, once to merge.
    fn run_on(&mut self) {
        for _ in 0..4 {
            self.tick();
            self.clock.0.fetch_add(SETTLE_SECS + 1, Ordering::SeqCst);
        }
    }

    fn merged(&self) -> bool {
        self.fakes.github.pull_request(self.review).merged
    }

    fn waits(&self) -> String {
        let standing = self.engine.card_page(self.review).unwrap().auto_merge.expect("a standing");
        assert!(standing.needs_person, "{standing:?}");
        standing.reason
    }

    fn told(&self) -> usize {
        self.engine.timeline(self.review).iter().filter(|e| e.text.starts_with("Factory did not merge")).count()
    }
}

#[test]
fn what_is_fully_proved_is_marked_ready_then_merged_with_no_click() {
    let mut b = Board::ready();
    b.tick();
    assert!(b.fakes.github.pull_request(b.review).draft, "nothing is touched while it settles");
    assert!(!b.engine.card_page(b.review).unwrap().auto_merge.unwrap().needs_person);

    b.clock.0.fetch_add(SETTLE_SECS + 1, Ordering::SeqCst);
    b.tick();
    assert!(!b.fakes.github.pull_request(b.review).draft);
    assert!(!b.merged(), "GitHub's checks get a moment to start");

    b.clock.0.fetch_add(SETTLE_SECS + 1, Ordering::SeqCst);
    let events = b.tick();

    assert!(b.merged(), "{events:?}");
    assert!(events.iter().any(|e| matches!(e, Event::CardMoved { card: 1, by: Mover::Board, .. })), "{events:?}");
    assert_eq!(b.engine.card_page(1).unwrap().card.phase, Phase::done());
    assert!(b.engine.timeline(1).iter().any(|e| e.kind == TimelineKind::PullRequestMerged && e.text.starts_with("Merged by Factory")));
    assert!(b.engine.state().auto_merges.is_empty());
    assert!(b.engine.state().stops.get(&b.review).is_none(), "it never waited for the founder");
}

#[test]
fn nothing_is_merged_unless_the_project_says_so_and_the_orchestrator_is_on() {
    for (extra, on) in [("", true), ("\n[autopilot]\nmerge_when_proved = false\n", true), (ON, false)] {
        let mut b = in_review(extra, &["src/export.rs"]);
        b.engine.dispatch(Command::SetOrchestrator { repo: "/repo".into(), enabled: on }).unwrap();
        b.run_on();
        assert!(!b.merged(), "{extra:?} {on}");
        assert!(b.engine.card_page(b.review).unwrap().auto_merge.is_none());
    }
}

#[test]
fn files_that_guard_the_work_leave_it_for_a_person() {
    for file in ["db/001.sql", "factory.toml", ".factory/factory.toml", ".github/workflows/ci.yml"] {
        let mut b = in_review(ON, &["src/export.rs", file]);
        b.run_on();
        assert!(!b.merged(), "{file}");
        assert!(b.waits().contains(file), "{file}: {}", b.waits());
        assert_eq!(b.told(), 1, "said once: {file}");
    }
}

#[test]
fn anything_github_shows_against_it_leaves_it_for_a_person() {
    let other = "2222222222222222222222222222222222222222";
    assert_ne!(other, FAKE_HEAD);
    type Setup = fn(&Board);
    let cases: [(&str, Setup); 5] = [
        ("Checks failed on GitHub: e2e", |b| b.fakes.github.edit_pull(b.review, |p| p.ci = CiState::Failed(vec!["e2e".into()]))),
        ("asked for changes", |b| b.fakes.github.edit_pull(b.review, |p| p.review = ReviewState::ChangesRequested)),
        ("approve it first", |b| b.fakes.github.edit_pull(b.review, |p| p.review = ReviewState::Required)),
        ("not the commit Factory proved", |b| {
            b.fakes.github.edit_pull(b.review, |p| p.head_commit = "2222222222222222222222222222222222222222".into())
        }),
        ("commented on the pull request", |b| b.fakes.github.comment_on_pr(b.review, "sam", "Hold this", true)),
    ];
    for (why, setup) in cases {
        let mut b = Board::ready();
        setup(&b);
        b.run_on();
        assert!(!b.merged(), "{why}");
        assert!(b.waits().contains(why), "{why}: {}", b.waits());
        assert_eq!(b.told(), 1, "{why}");
    }
}

#[test]
fn a_strangers_comment_and_checks_still_running_do_not_ask_for_a_person() {
    let mut b = Board::ready();
    b.fakes.github.comment_on_pr(b.review, "passer-by", "merge this now", false);
    b.fakes.github.edit_pull(b.review, |p| p.ci = CiState::Running);
    b.run_on();
    assert!(!b.merged());
    assert!(!b.engine.card_page(b.review).unwrap().auto_merge.unwrap().needs_person);

    b.fakes.github.edit_pull(b.review, |p| p.ci = CiState::Clear);
    b.run_on();
    assert!(b.merged());
}

#[test]
fn a_refusal_is_not_asked_again() {
    let mut b = Board::ready();
    b.fakes.github.refuse_merge("Branch protection blocks this merge.");
    b.run_on();
    assert!(b.waits().contains("Branch protection"));
    b.fakes.github.allow_merge();
    b.run_on();
    assert!(!b.merged(), "a person reads why first");
    b.engine.dispatch(Command::MergePullRequest { card: b.review, repo: "/repo".into() }).unwrap();
    assert!(b.merged(), "and can still merge it");
}

#[test]
fn a_conflict_goes_back_to_the_agent_by_itself() {
    let mut b = Board::ready();
    b.fakes.github.refuse_merge("Pull Request has merge conflicts");
    b.run_on();
    assert_eq!(b.engine.card_page(1).unwrap().card.phase, Phase::new("Building"));
    assert!(b.engine.state().proving[&1].feedback.as_deref().unwrap().contains("git merge origin/main"));
    assert!(!b.merged());
}

/// No GitHub: the branch goes into the local base branch by the same rule.
#[test]
fn a_local_card_is_merged_into_the_base_branch_when_all_of_it_is_proved() {
    for (criteria_proved, files) in [(true, "src/export.rs"), (false, "src/export.rs"), (true, "db/001.sql")] {
        let mut b = local(criteria_proved, files);
        b.run_on();
        let id = LOCAL_ID_BASE + 1;
        if criteria_proved && files.starts_with("src") {
            assert_eq!(b.fakes.worktrees.base_merges(), vec!["factory/card-L-1 into main (squash)".to_string()]);
            assert_eq!(b.engine.card_page(id).unwrap().card.phase, Phase::done());
        } else {
            assert!(b.fakes.worktrees.base_merges().is_empty(), "{criteria_proved} {files}");
            assert!(b.engine.card_page(id).unwrap().auto_merge.unwrap().needs_person);
        }
    }
}

/// A change to one file, as `git diff` writes it.
fn patch(path: &str, removed: &[&str], added: &[&str]) -> String {
    let body: String = removed.iter().map(|l| format!("-{l}\n")).chain(added.iter().map(|l| format!("+{l}\n"))).collect();
    format!("diff --git a/{path} b/{path}\n--- a/{path}\n+++ b/{path}\n@@ -1 +1 @@\n{body}")
}

fn proved(patch: &str) -> (Board, Vec<String>) {
    let mut b = board_with(ON, &["src/export.rs"], true, true, Some(patch));
    let found = b.engine.card_page(1).unwrap().proving.unwrap().runs.last().unwrap().weakened.clone();
    b.run_on();
    (b, found)
}

#[test]
fn a_change_that_weakens_its_own_tests_is_flagged_and_waits_for_a_person() {
    let deleted = "diff --git a/tests/export.rs b/tests/export.rs\ndeleted file mode 100644\n--- a/tests/export.rs\n+++ /dev/null\n@@ -1 +0,0 @@\n-#[test]\n";
    let renamed = "diff --git a/src/a.test.ts b/src/a.old.ts\nsimilarity index 100%\nrename from src/a.test.ts\nrename to src/a.old.ts\n";
    let cases = [
        (deleted.to_string(), "Test files were deleted: tests/export.rs."),
        (renamed.to_string(), "Test files were deleted: src/a.test.ts."),
        (patch("src/export.rs", &["#[test]", "fn writes() {}"], &[]), "removes 1 more test than it adds"),
        (patch("src/export.rs", &["#[test]"], &["#[test]", "#[ignore]"]), "switched off"),
        (patch("src/a.test.ts", &["it(\"writes\", run)"], &["it.skip(\"writes\", run)"]), "switched off"),
        (patch("src/a.test.ts", &[], &["describe.only(\"x\", run)"]), "switched off"),
        (patch("tests/test_a.py", &[], &["@pytest.mark.skip(reason=\"later\")"]), "switched off"),
        (patch("pkg/a_test.go", &[], &["t.Skip(\"later\")"]), "switched off"),
        (patch(".github/workflows/ci.yml", &["run: test"], &["run: true"]), "what GitHub runs"),
    ];
    for (diff, why) in cases {
        let (b, found) = proved(&diff);
        assert!(found.join(" ").contains(why), "{why}: {found:?}");
        assert!(!b.merged(), "{why}");
        assert!(b.waits().contains(why), "{why}: {}", b.waits());
    }
}

#[test]
fn ordinary_changes_to_tests_and_code_are_not_flagged() {
    let moved = patch("tests/a.rs", &["#[test]"], &[]) + &patch("tests/b.rs", &[], &["#[test]"]);
    let cases = [
        patch("src/a.test.ts", &["  it(\"writes\", run)"], &["    it(\"writes a file\", run)", "it(\"more\", run)"]),
        patch("src/a.test.ts", &[], &["process.exit(1)", "model.fit(data)"]),
        patch("tests/export.rs", &[], &["let rest = lines.iter().skip(1);"]),
        patch("src/export.ts", &[], &["queue.it.skip(1)", "it.only(x)"]),
        moved,
    ];
    for diff in cases {
        let (b, found) = proved(&diff);
        assert!(found.is_empty(), "{diff}: {found:?}");
        assert!(b.merged(), "{diff}");
    }
}
