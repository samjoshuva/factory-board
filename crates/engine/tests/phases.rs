//! A team's own list of steps: each runs a Card from Inbox to Done, and the safety floor holds
//! whatever the list.

use factory_board_engine::fakes::{Fakes, ScriptedRun};
use factory_board_engine::blueprint::{parse, StepType};
use factory_board_engine::{
    Command, CriterionPlan, Engine, Event, Mover, PlanDraft, PlanState, ProofKind,
};

const FACTORY_TOML: &str = r#"
[repo]
base_branch = "main"

[[checks]]
name = "tests"
command = "cargo test"

[limits]
cost_usd_per_card = 5.0
concurrency = 2
"#;

const REPO: &str = "/repo";

/// A `software` Blueprint that ends in a pull request, with steps written as `name|extras`.
fn blueprint(steps: &[&str]) -> String {
    let mut out = String::from("version = 2\n\n[blueprints.software]\ndeliver = \"pull request\"\n");
    for s in steps {
        let (name, extras) = s.split_once('|').unwrap_or((s, ""));
        out.push_str(&format!("\n[[blueprints.software.steps]]\nname = \"{name}\"\n{}\n", extras.replace(';', "\n")));
    }
    out
}

const PLAN: &str = "Plan|approve = true";
fn board(text: &str) -> (Fakes, Engine) {
    let fakes = Fakes::new();
    fakes.repo.put("factory.toml", FACTORY_TOML);
    fakes.repo.put("blueprint.toml", text);
    let mut engine = Engine::new(fakes.ports(100)).unwrap();
    engine.dispatch(Command::ConnectRepo { repo: "me/app".into() }).unwrap();
    fakes
        .github
        .file_issue("Export", "Export the board.\n\n## Acceptance criteria\n\n1. Writes a file\n", &["inbox"]);
    engine.dispatch(Command::Sync).unwrap();
    (fakes, engine)
}

fn here(engine: &Engine) -> (String, Option<StepType>, bool) {
    let p = engine.placement(1).unwrap();
    (p.phase, p.step, p.waiting)
}

fn scripted_plan(fakes: &Fakes) {
    fakes.agent.scripted.lock().unwrap().push(ScriptedRun::planning(
        "plan",
        PlanDraft {
            summary: "Write it".into(),
            criteria: vec![CriterionPlan { number: 1, proof: ProofKind::None, recipe: None, page: None }],
            ..Default::default()
        },
    ));
}

/// Take card #1 from Inbox to Done the way a person and the agent would, one step at a time, and
/// return the phases it passed through, in order.
fn run_to_done(fakes: &Fakes, engine: &mut Engine) -> Vec<String> {
    let file = parse(&fakes.repo.get("blueprint.toml").unwrap()).unwrap();
    let flow = file.blueprints["software"].clone();
    let phases = flow.places();
    let mut seen = vec![here(engine).0];
    for _ in 0..40 {
        let (name, step, waiting) = here(engine);
        if name == "Done" {
            return seen;
        }
        let at = phases.iter().position(|p| p.name == name);
        match (name.as_str(), step) {
            ("Inbox", _) => {
                engine.dispatch(Command::PromoteToTicket { card: 1, criteria: vec![] }).unwrap();
            }
            (_, Some(StepType::Agent)) if at == Some(0) && phases[0].waits() => {
                let proposed = engine.state().plans.get(&1).is_some_and(|p| p.state == PlanState::Proposed);
                if !proposed {
                    scripted_plan(fakes);
                    engine.dispatch(Command::PlanCard { card: 1, repo: REPO.into() }).unwrap();
                }
                engine.dispatch(Command::ApprovePlan { card: 1 }).unwrap();
            }
            (_, Some(StepType::Agent)) => {
                if waiting {
                    fakes.agent.scripted.lock().unwrap().push(ScriptedRun::clean("work", &["Did it"], 0.1, 3));
                    engine.dispatch(Command::StartRun { card: 1, repo: REPO.into(), prompt: None }).unwrap();
                    fakes.worktrees.set_changed_files(&["src/lib.rs"]);
                } else if phases[at.unwrap() + 1].kind == StepType::Approval {
                    engine.dispatch(Command::SendToReview { card: 1, approve_unproved: true }).unwrap();
                } else {
                    let to = phases[at.unwrap() + 1].name;
                    let by = if phases[at.unwrap()].waits() { Mover::Founder } else { Mover::Agent };
                    engine.dispatch(Command::MoveCard { card: 1, to: factory_board_engine::Phase::new(to), by }).unwrap();
                }
            }
            (_, Some(StepType::Checks)) => {
                fakes.worktrees.script_check("cargo test", true, "ok");
                engine.dispatch(Command::RunProving { card: 1, repo: REPO.into() }).unwrap();
                let next = &phases[at.unwrap() + 1];
                if next.kind == StepType::Approval {
                    engine.dispatch(Command::SendToReview { card: 1, approve_unproved: true }).unwrap();
                } else {
                    engine
                        .dispatch(Command::MoveCard {
                            card: 1,
                            to: factory_board_engine::Phase::new(next.name),
                            by: Mover::Agent,
                        })
                        .unwrap();
                }
            }
            (_, Some(StepType::Approval)) => {
                let events = engine.dispatch(Command::OpenPullRequest { card: 1, repo: REPO.into() }).unwrap();
                let review = events
                    .iter()
                    .find_map(|e| match e {
                        Event::PullRequestOpened { review, .. } => Some(*review),
                        _ => None,
                    })
                    .unwrap();
                engine.dispatch(Command::MergePullRequest { card: review, repo: REPO.into() }).unwrap();
            }
            other => panic!("card stuck at {other:?}"),
        }
        let now = here(engine).0;
        if seen.last() != Some(&now) {
            seen.push(now);
        }
    }
    panic!("the card never reached Done: {seen:?}");
}

fn names(list: &[&str]) -> Vec<String> {
    list.iter().map(|s| s.to_string()).collect()
}

#[test]
fn the_built_in_phases_run_a_card_from_inbox_to_done() {
    let (fakes, mut engine) = board(&blueprint(&[PLAN, "Build"]));
    assert_eq!(
        run_to_done(&fakes, &mut engine),
        names(&["Inbox", "Plan", "Build", "Checks", "Review", "Done"])
    );
}

#[test]
fn an_added_phase_runs() {
    let (fakes, mut engine) = board(&blueprint(&[PLAN, "Build", "Security pass|do = \"Look for holes.\""]));
    assert_eq!(
        run_to_done(&fakes, &mut engine),
        names(&["Inbox", "Plan", "Build", "Security pass", "Checks", "Review", "Done"])
    );
    let prompts: Vec<String> = fakes.agent.requests.lock().unwrap().iter().map(|r| r.prompt.clone()).collect();
    assert!(prompts.iter().any(|p| p.contains("Look for holes.")), "the added step's instructions reach its run");
}

#[test]
fn a_blueprint_with_no_planning_phase_runs() {
    let (fakes, mut engine) = board(&blueprint(&["Build"]));
    assert_eq!(run_to_done(&fakes, &mut engine), names(&["Inbox", "Build", "Checks", "Review", "Done"]));
}

#[test]
fn a_failed_check_goes_back_to_the_last_step_that_built() {
    let (fakes, mut engine) = board(&blueprint(&[PLAN, "Drafting", "Polish"]));
    engine.dispatch(Command::PromoteToTicket { card: 1, criteria: vec![] }).unwrap();
    scripted_plan(&fakes);
    engine.dispatch(Command::PlanCard { card: 1, repo: REPO.into() }).unwrap();
    engine.dispatch(Command::ApprovePlan { card: 1 }).unwrap();
    for to in ["Drafting", "Polish"] {
        assert_eq!(here(&engine).0, to);
        fakes.agent.scripted.lock().unwrap().push(ScriptedRun::clean("work", &["Did it"], 0.1, 3));
        engine.dispatch(Command::StartRun { card: 1, repo: REPO.into(), prompt: None }).unwrap();
        fakes.worktrees.set_changed_files(&["src/lib.rs"]);
    }
    engine
        .dispatch(Command::MoveCard { card: 1, to: factory_board_engine::Phase::new("Checks"), by: Mover::Agent })
        .unwrap();
    fakes.worktrees.script_check("cargo test", false, "FAILED");
    engine.dispatch(Command::RunProving { card: 1, repo: REPO.into() }).unwrap();
    assert_eq!(here(&engine).0, "Polish");
}

#[test]
fn a_phase_can_hold_the_card_until_a_person_approves() {
    let (fakes, mut engine) = board(&blueprint(&[PLAN, "Build|approve = true"]));
    engine.dispatch(Command::PromoteToTicket { card: 1, criteria: vec![] }).unwrap();
    scripted_plan(&fakes);
    engine.dispatch(Command::PlanCard { card: 1, repo: REPO.into() }).unwrap();
    engine.dispatch(Command::ApprovePlan { card: 1 }).unwrap();
    fakes.agent.scripted.lock().unwrap().push(ScriptedRun::clean("build", &["Built"], 0.1, 3));
    engine.dispatch(Command::StartRun { card: 1, repo: REPO.into(), prompt: None }).unwrap();

    // The agent may not carry the card out of a phase that asks for a person.
    let events = engine
        .dispatch(Command::MoveCard { card: 1, to: factory_board_engine::Phase::new("Checks"), by: Mover::Agent })
        .unwrap();
    assert!(matches!(events[0], Event::MoveRefused { .. }), "{events:?}");
    assert_eq!(here(&engine).0, "Build");

    engine
        .dispatch(Command::MoveCard { card: 1, to: factory_board_engine::Phase::new("Checks"), by: Mover::Founder })
        .unwrap();
    assert_eq!(here(&engine).0, "Checks");
}

#[test]
fn an_agent_never_delivers_or_approves_whatever_the_phases() {
    let (fakes, mut engine) = board(&blueprint(&["Build"]).replace("pull request", "folder"));
    engine.dispatch(Command::PromoteToTicket { card: 1, criteria: vec![] }).unwrap();
    fakes.agent.scripted.lock().unwrap().push(ScriptedRun::clean("build", &["Built"], 0.1, 3));
    engine.dispatch(Command::StartRun { card: 1, repo: REPO.into(), prompt: None }).unwrap();
    // Nothing checks the work, so the board put it in front of the founder, and there it stays.
    assert_eq!(here(&engine).0, "Review");
    let events = engine
        .dispatch(Command::MoveCard { card: 1, to: factory_board_engine::Phase::new("Done"), by: Mover::Agent })
        .unwrap();
    assert!(matches!(events[0], Event::MoveRefused { .. }), "{events:?}");
    assert_eq!(here(&engine).0, "Review");
}

#[test]
fn a_file_the_board_cannot_run_is_refused_and_named() {
    let text = blueprint(&["Plan|approve = true;check = [\"It is short\"]", "Build"]);
    let (fakes, mut engine) = board(&text);
    let why = engine.blueprint_problem(REPO).expect("reported before any run");
    assert!(why.contains("Plan") && why.contains("a plan has no check"), "{why}");
    engine.dispatch(Command::PromoteToTicket { card: 1, criteria: vec![] }).unwrap();
    assert!(engine.dispatch(Command::PlanCard { card: 1, repo: REPO.into() }).is_err());
    assert!(fakes.agent.requests.lock().unwrap().is_empty());
    // The editor will not save it either.
    let save = Command::SaveBlueprint { repo: REPO.into(), text, previous: Some(fakes.repo.get("blueprint.toml").unwrap()) };
    assert!(engine.dispatch(save).is_err());
}

/// Take card #1 to Checks in a blueprint whose only builder is "Drafting".
fn at_checks(factory: Option<&str>) -> (Fakes, Engine) {
    let (fakes, mut engine) = board(&blueprint(&[PLAN, "Drafting"]));
    if let Some(text) = factory {
        fakes.repo.put("factory.toml", text);
    }
    engine.dispatch(Command::PromoteToTicket { card: 1, criteria: vec![] }).unwrap();
    scripted_plan(&fakes);
    engine.dispatch(Command::PlanCard { card: 1, repo: REPO.into() }).unwrap();
    engine.dispatch(Command::ApprovePlan { card: 1 }).unwrap();
    redo(&fakes, &mut engine, false);
    (fakes, engine)
}

/// Run the agent phase and move on to Verify.
fn redo(fakes: &Fakes, engine: &mut Engine, resume: bool) {
    fakes.agent.scripted.lock().unwrap().push(ScriptedRun::clean("work", &["Did it"], 0.1, 3));
    let run = if resume {
        Command::ResumeRun { card: 1, repo: REPO.into() }
    } else {
        Command::StartRun { card: 1, repo: REPO.into(), prompt: None }
    };
    engine.dispatch(run).unwrap();
    fakes.worktrees.set_changed_files(&["src/lib.rs"]);
    engine
        .dispatch(Command::MoveCard { card: 1, to: factory_board_engine::Phase::new("Checks"), by: Mover::Agent })
        .unwrap();
}

fn fail_checks(fakes: &Fakes, engine: &mut Engine) {
    fakes.worktrees.script_check("cargo test", false, "assertion failed: export is empty {run}");
    engine.dispatch(Command::RunProving { card: 1, repo: REPO.into() }).unwrap();
}

fn with_retries(n: u32) -> String {
    FACTORY_TOML.replace("concurrency = 2", &format!("concurrency = 2\nretries = {n}"))
}

#[test]
fn the_phase_it_returns_to_is_told_why_it_failed() {
    let (fakes, mut engine) = at_checks(None);
    fail_checks(&fakes, &mut engine);
    assert_eq!(here(&engine).0, "Drafting");
    fakes.agent.scripted.lock().unwrap().push(ScriptedRun::clean("work", &["Fixed"], 0.1, 3));
    engine.dispatch(Command::ResumeRun { card: 1, repo: REPO.into() }).unwrap();
    let prompt = fakes.agent.requests.lock().unwrap().last().unwrap().prompt.clone();
    assert!(prompt.contains("export is empty"), "{prompt}");
}

#[test]
fn how_often_it_goes_back_comes_from_the_project_file() {
    let (fakes, mut engine) = at_checks(Some(&with_retries(2)));
    for _ in 0..2 {
        fail_checks(&fakes, &mut engine);
        assert_eq!(here(&engine).0, "Drafting");
        redo(&fakes, &mut engine, true);
    }
    fail_checks(&fakes, &mut engine);
    assert_eq!(here(&engine).0, "Checks");
    assert_eq!(engine.morning_review().needs_you.len(), 1);
}
