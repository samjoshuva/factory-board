//! A plan's proof is tried on the base branch before the plan can be approved: what cannot run is
//! found, with its fix, before a build is paid for.

use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Arc;

use factory_board_engine::fakes::{Fakes, ScriptedRun};
use factory_board_engine::ports::Clock;
use factory_board_engine::{Card, CardId, ChildDraft, Command, CriterionPlan, Engine, Job, Phase, PlanDraft, PlanTry, ProofKind, Status};

const DIR: &str = "/repo";
/// The first is the planning agent's.
const CHECKOUT: &str = "/fake/checkouts/main-2";
const BODY: &str = "Export the board.\n\n## Acceptance criteria\n\n1. Export writes a file\n2. The page shows a button\n";
const FILE: &str = r#"[repo]
base_branch = "main"

[worktree]
setup = ["prepare it"]
teardown = ["clean up"]

[[services]]
name = "db"
ready = "pg_isready"
start = "docker start pg"

[[checks]]
name = "lint"
command = "run lint"

[proof.behaviour]
test = "run one {files}"
test_paths = ["tests/*"]
"#;
const SHOTS: &str = "\n[[proof.screenshot]]\nname = \"home\"\nurl = \"http://localhost:{port}/\"\ncapture = \"shoot\"\n";

struct Now(Arc<AtomicU64>);
impl Clock for Now {
    fn now_unix(&self) -> u64 {
        self.0.load(Ordering::SeqCst)
    }
}

struct Board {
    fakes: Fakes,
    engine: Engine,
    now: Arc<AtomicU64>,
}

fn board(file: &str, cards: &[CardId]) -> Board {
    let fakes = Fakes::new();
    fakes.repo.put("factory.toml", file);
    {
        let mut state = fakes.store.saved.lock().unwrap();
        for &id in cards {
            state.cards.push(Card { id, title: format!("Card {id}"), phase: Phase::new("Plan"), waiting: false, status: Status::Idle, kind: Default::default(), created_at: 0, origin: Default::default() });
            state.github.issues.entry(id).or_default().body = BODY.into();
        }
    }
    let now = Arc::new(AtomicU64::new(1_000));
    let mut ports = fakes.ports(0);
    ports.clock = Arc::new(Now(now.clone()));
    ports.try_plans = true;
    Board { engine: Engine::new(ports).unwrap(), fakes, now }
}

impl Board {
    /// Draft a plan: criterion 1 by a test, criterion 2 as `second`.
    fn plan(&mut self, card: CardId, second: ProofKind) {
        let of = |number, proof| CriterionPlan { number, proof, ..Default::default() };
        let draft = PlanDraft { summary: "Write the export".into(), criteria: vec![of(1, ProofKind::BehaviourOrData), of(2, second)], ..Default::default() };
        self.fakes.agent.scripted.lock().unwrap().push(ScriptedRun::planning("plan", draft));
        self.engine.dispatch(Command::PlanCard { card, repo: DIR.into() }).unwrap();
    }

    /// The jobs the board starts by itself, run and recorded. Returns how many.
    fn settle(&mut self) -> usize {
        let jobs: Vec<Job> = self.engine.take_ready_jobs().jobs;
        for job in &jobs {
            let report = job.execute(&mut |_| {}, &mut |_| vec![]);
            self.engine.finish_job_alone(job, report).unwrap();
        }
        jobs.len()
    }

    fn page(&self, card: CardId) -> PlanTry {
        self.engine.card_page(card).unwrap().plan_try.expect("the proof is one the board tries")
    }

    fn approve(&mut self, card: CardId) -> Result<(), String> {
        self.engine.dispatch(Command::ApprovePlan { card }).map(|_| ()).map_err(|e| e.to_string())
    }
}

fn keys(t: &PlanTry) -> (Vec<&str>, Vec<&str>) {
    (t.stops.iter().map(|f| f.fault.key.as_str()).collect(), t.shown.iter().map(|f| f.fault.key.as_str()).collect())
}

#[test]
fn a_plan_is_tried_by_itself_with_no_agent_and_can_be_approved_when_its_proof_runs() {
    let mut b = board(FILE, &[1]);
    b.plan(1, ProofKind::None);
    assert!(b.page(1).trying);
    assert!(b.approve(1).unwrap_err().contains("being tried on main"));
    let agents = b.fakes.agent.requests.lock().unwrap().len();

    assert_eq!(b.settle(), 1);

    assert_eq!(b.fakes.agent.requests.lock().unwrap().len(), agents, "a try starts no agent");
    let t = b.page(1);
    assert!(!t.trying && t.stops.is_empty() && t.shown.is_empty(), "{t:?}");
    b.approve(1).unwrap();
    assert!(b.engine.card_page(1).unwrap().plan_try.is_none(), "an approved plan has nothing left to try");
}

#[test]
fn a_plan_whose_proof_has_no_recipe_is_stopped_with_the_fix_until_a_person_takes_that_criterion() {
    let mut b = board(FILE, &[1]);
    b.plan(1, ProofKind::Ui);
    b.settle();

    assert_eq!(keys(&b.page(1)).0, ["proof:screenshot-recipe:setup"]);
    let refused = b.approve(1).unwrap_err();
    assert!(refused.contains("no [[proof.screenshot]] recipe") && refused.contains("Fix:"), "{refused}");

    b.engine.dispatch(Command::JudgeMyself { card: 1, criterion: 2 }).unwrap();

    assert!(b.page(1).stops.is_empty());
    let plan = &b.engine.state().plans[&1];
    assert_eq!(plan.criteria[1].proof, ProofKind::None);
    assert_eq!(plan.proof_kinds, [ProofKind::BehaviourOrData]);
    b.approve(1).unwrap();
}

#[test]
fn a_recipe_added_to_the_codebase_file_is_tried_by_itself() {
    let mut b = board(FILE, &[1]);
    b.plan(1, ProofKind::Ui);
    b.settle();
    assert_eq!(b.settle(), 0, "nothing changed, so it is not tried again");

    b.fakes.repo.put("factory.toml", &format!("{FILE}{SHOTS}"));

    assert!(b.page(1).trying);
    assert_eq!(b.settle(), 1);
    b.approve(1).unwrap();
}

#[test]
fn a_service_that_is_down_stops_the_plan_and_trying_again_finds_it_up() {
    let mut b = board(FILE, &[1]);
    b.fakes.worktrees.service_down("db");
    b.plan(1, ProofKind::None);
    b.settle();
    assert_eq!(keys(&b.page(1)).0, ["service:db"]);
    assert!(!b.fakes.worktrees.commands().iter().any(|c| c.contains("run lint")), "nothing else is worth running");

    b.fakes.worktrees.service_down("none");
    b.engine.dispatch(Command::TryProofAgain { card: 1 }).unwrap();
    assert!(b.page(1).trying);
    b.settle();
    b.approve(1).unwrap();
}

#[test]
fn a_check_that_fails_on_the_base_branch_is_shown_and_does_not_stop_the_plan() {
    let mut b = board(FILE, &[1]);
    b.fakes.worktrees.script_check("run lint", false, "3 problems found");
    b.plan(1, ProofKind::None);
    b.settle();

    let t = b.page(1);
    assert_eq!(keys(&t), (vec![], vec!["check:lint:base"]));
    assert_eq!(t.shown[0].output, "3 problems found");
    b.approve(1).unwrap();
}

#[test]
fn a_check_that_cannot_start_and_a_setup_command_that_fails_stop_the_plan() {
    let mut b = board(FILE, &[1]);
    b.fakes.worktrees.script_unstartable("run lint");
    b.plan(1, ProofKind::None);
    b.settle();
    assert_eq!(keys(&b.page(1)).0, ["check:lint:start"]);

    let mut b = board(FILE, &[1]);
    b.fakes.worktrees.fail_commands_containing("prepare it");
    b.plan(1, ProofKind::None);
    b.settle();
    assert_eq!(keys(&b.page(1)).0, ["setup:worktree"]);
}

#[test]
fn a_test_that_exists_shows_whether_one_test_can_be_run() {
    let mut b = board(FILE, &[1]);
    for file in ["tests/a.rs", "tests/b.rs", "src/lib.rs"] {
        b.fakes.folders.put_file(CHECKOUT, file, "test");
    }
    b.fakes.worktrees.script_check("run one 'tests/a.rs'", false, "a helper, not a test");
    b.plan(1, ProofKind::None);
    b.settle();
    assert_eq!(keys(&b.page(1)), (vec![], vec![]), "one test that runs is enough: {:?}", b.fakes.worktrees.commands());
    let ran = b.fakes.worktrees.commands();
    assert!(ran.iter().any(|c| c.contains("run one 'tests/b.rs'")), "{ran:?}");

    let mut b = board(FILE, &[1]);
    b.fakes.folders.put_file(CHECKOUT, "tests/a.rs", "test");
    b.fakes.worktrees.script_check("run one", false, "connect: connection refused");
    b.plan(1, ProofKind::None);
    b.settle();
    assert_eq!(keys(&b.page(1)).0, ["proof:failing-first-test:setup"]);
}

#[test]
fn a_broken_recipe_stops_only_a_plan_that_needs_a_screenshot() {
    let mut b = board(&format!("{FILE}{SHOTS}"), &[1, 2]);
    b.fakes.worktrees.fail_capture("playwright crashed");
    b.plan(1, ProofKind::Ui);
    b.plan(2, ProofKind::None);
    assert_eq!(b.settle(), 1, "one try serves both plans");

    assert_eq!(keys(&b.page(1)).0, ["proof:home:setup"]);
    assert!(b.page(1).stops[0].fault.reason.contains("playwright crashed"));
    assert!(b.approve(1).is_err());
    b.approve(2).unwrap();
}

#[test]
fn it_runs_in_a_checkout_that_is_removed_with_a_database_and_port_no_card_has() {
    for broken in [false, true] {
        let mut b = board(FILE, &[1]);
        if broken {
            b.fakes.worktrees.fail_commands_containing("prepare it");
        }
        b.plan(1, ProofKind::None);
        b.settle();
        assert!(b.fakes.worktrees.open_checkouts().is_empty());
        assert!(b.fakes.worktrees.commands().last().unwrap().contains("clean up"));
        if !broken {
            let envs = b.fakes.worktrees.envs();
            let (_, env) = envs.iter().find(|(c, _)| c.contains("run lint")).expect("the Check ran");
            let var = |name: &str| env.vars.iter().find(|(n, _)| n == name).map(|(_, v)| v.clone());
            assert_eq!(var("FACTORY_DB_NAME").as_deref(), Some("factory_readiness"));
            assert_eq!(var("FACTORY_PORT").as_deref(), Some("49100"));
        }
    }
}

#[test]
fn a_result_a_day_old_is_used_only_while_the_base_branch_has_not_moved() {
    let mut b = board(FILE, &[1]);
    b.fakes.worktrees.set_commits("aaa", "head");
    b.plan(1, ProofKind::None);
    b.settle();

    b.fakes.worktrees.set_commits("bbb", "head");
    assert_eq!(b.settle(), 0, "a merge alone does not ask for another try");
    b.now.fetch_add(25 * 60 * 60, Ordering::SeqCst);
    assert!(b.page(1).trying);
    assert_eq!(b.settle(), 1);
    assert!(!b.page(1).trying);
}

#[test]
fn a_ticket_built_as_written_cannot_ask_for_proof_the_codebase_has_no_recipe_for() {
    let mut b = board(FILE, &[1]);
    b.engine.dispatch(Command::ConnectFolder { folder: DIR.into() }).unwrap();
    let as_written = |kind| Command::ApproveAsWritten { card: 1, proof_kinds: vec![kind] };

    let refused = b.engine.dispatch(as_written(ProofKind::Ui)).unwrap_err().to_string();
    assert!(refused.contains("[[proof.screenshot]]"), "{refused}");
    b.engine.dispatch(as_written(ProofKind::BehaviourOrData)).unwrap();
}

#[test]
fn a_plan_is_told_what_proof_the_project_cannot_give() {
    let mut b = board(FILE, &[1]);
    b.plan(1, ProofKind::None);
    let prompt = b.fakes.agent.requests.lock().unwrap()[0].prompt.clone();
    assert!(prompt.contains("cannot give this proof today: screenshot"), "{prompt}");
    assert!(!prompt.contains("test (it has no"));
}

#[test]
fn a_board_that_held_a_card_for_its_project_still_opens() {
    let mut saved = serde_json::to_value(board(FILE, &[1]).engine.state()).unwrap();
    saved["readiness"] = serde_json::json!({ "repo": DIR, "items": [], "base_commit": null, "made_at": 1, "fingerprint": "x" });
    saved["start_anyway"] = serde_json::json!({ "1": "checked it" });
    saved["repairs"] = serde_json::json!({ "1": "Check lint" });
    saved["usage"]["held"] = serde_json::json!({ "1": { "at": 1, "repo": DIR, "phase": "Plan", "kind": { "type": "plan" }, "waits": ["Check lint"] } });
    let state: factory_board_engine::BoardState = serde_json::from_value(saved).unwrap();
    assert!(state.usage.held.contains_key(&1), "it goes on by itself");
    let old = format!("{FILE}\n[readiness]\nbefore_build = \"hold\"\n");
    assert!(board(&old, &[]).engine.project_config(DIR).is_ok());
}

#[test]
fn a_command_that_names_a_shared_database_stops_the_plan_and_no_command_runs_before_approval() {
    let mut b = board(FILE, &[1]);
    let of = |number, command: &str| CriterionPlan { number, proof: ProofKind::Command, command: Some(command.into()), ..Default::default() };
    let draft = PlanDraft { summary: "Count".into(), criteria: vec![of(1, "./count"), of(2, "./count --env production")], ..Default::default() };
    b.fakes.agent.scripted.lock().unwrap().push(ScriptedRun::planning("plan", draft));
    b.engine.dispatch(Command::PlanCard { card: 1, repo: DIR.into() }).unwrap();
    b.settle();

    assert_eq!(b.page(1).stops.iter().map(|f| f.fault.source.as_str()).collect::<Vec<_>>(), ["Criterion 2"]);
    assert!(!b.fakes.worktrees.commands().iter().any(|c| c.contains("./count")), "a person reads it first");
    b.engine.dispatch(Command::JudgeMyself { card: 1, criterion: 2 }).unwrap();
    b.approve(1).unwrap();
}

#[test]
fn a_split_that_plans_its_parts_is_tried_for_all_of_them_before_it_can_be_approved() {
    let mut b = board(FILE, &[1]);
    let part = |title: &str, proof: CriterionPlan| ChildDraft {
        title: title.into(),
        criteria: vec![format!("{title} works")],
        text: format!("Build {title}"),
        proof: vec![CriterionPlan { number: 1, ..proof }],
        ..Default::default()
    };
    let split = |second: CriterionPlan| PlanDraft {
        summary: "Two parts".into(),
        split: vec![part("One", CriterionPlan { proof: ProofKind::BehaviourOrData, ..Default::default() }), part("Two", second)],
        ..Default::default()
    };
    let send = |b: &mut Board, draft: PlanDraft| {
        b.fakes.agent.scripted.lock().unwrap().push(ScriptedRun::planning("plan", draft));
        b.engine.dispatch(Command::PlanCard { card: 1, repo: DIR.into() }).unwrap();
    };
    send(&mut b, split(CriterionPlan { proof: ProofKind::Ui, ..Default::default() }));
    assert!(b.approve(1).unwrap_err().contains("being tried on main"));
    b.settle();
    assert_eq!(keys(&b.page(1)).0, ["proof:screenshot-recipe:setup"]);
    assert!(b.approve(1).unwrap_err().contains("send the plan back"));

    b.engine.dispatch(Command::DenyPlan { card: 1, note: "No pages".into() }).unwrap();
    send(&mut b, split(CriterionPlan { proof: ProofKind::Command, command: Some("psql production".into()), expect: Some("ok".into()), ..Default::default() }));
    b.settle();
    let refused = b.approve(1).unwrap_err();
    assert!(refused.contains("Ticket 2, criterion 1: its command points at a shared"), "{refused}");
    assert!(b.page(1).stops[0].fault.source.contains("Ticket 2, criterion 1"), "{:?}", b.page(1).stops);

    b.engine.dispatch(Command::DenyPlan { card: 1, note: "No push".into() }).unwrap();
    send(&mut b, split(CriterionPlan::default()));
    b.settle();
    b.approve(1).unwrap();
}
