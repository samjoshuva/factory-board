//! A team's own list of phases: added, removed, renamed and reordered phases each run a Card from
//! Inbox to Done, and the safety floor holds whatever the list.

use factory_board_engine::fakes::{Fakes, ScriptedRun};
use factory_board_engine::blueprint::{not_runnable, parse, StepType};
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

/// Header, then phases written as `name|step|extras`.
fn blueprint(phases: &[&str]) -> String {
    let mut out = String::from("version = 1\ndefault = \"software\"\n\n[blueprints.software]\n");
    for p in phases {
        let mut parts = p.splitn(3, '|');
        let (name, step, extras) = (parts.next().unwrap(), parts.next().unwrap(), parts.next().unwrap_or(""));
        out.push_str(&format!(
            "\n[[blueprints.software.phases]]\nname = \"{name}\"\nstep = \"{step}\"\n{}\n",
            extras.replace(';', "\n")
        ));
    }
    out
}

const PLANNING: &str = "Planning|agent|wait = true";
const BUILDING: &str = "Building|agent|";
const PROVING: &str = "Proving|checks|project_checks = true;on_fail = { back_to = \"Building\" }";
const REVIEW: &str = "Review|approval|";
const MERGE: &str = "Merge|deliver|pull_request = true";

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
    let phases = file.blueprints["software"].phases.clone();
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
                } else if phases[at.unwrap() + 1].step == StepType::Approval {
                    engine.dispatch(Command::SendToReview { card: 1, approve_unproved: true }).unwrap();
                } else {
                    let to = phases[at.unwrap() + 1].name.clone();
                    let by = if phases[at.unwrap()].waits() { Mover::Founder } else { Mover::Agent };
                    engine.dispatch(Command::MoveCard { card: 1, to: factory_board_engine::Phase::new(to), by }).unwrap();
                }
            }
            (_, Some(StepType::Checks)) => {
                fakes.worktrees.script_check("cargo test", true, "ok");
                engine.dispatch(Command::RunProving { card: 1, repo: REPO.into() }).unwrap();
                let next = &phases[at.unwrap() + 1];
                if next.step == StepType::Approval {
                    engine.dispatch(Command::SendToReview { card: 1, approve_unproved: true }).unwrap();
                } else {
                    engine
                        .dispatch(Command::MoveCard {
                            card: 1,
                            to: factory_board_engine::Phase::new(next.name.clone()),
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
    let (fakes, mut engine) = board(&blueprint(&[PLANNING, BUILDING, PROVING, REVIEW, MERGE]));
    assert_eq!(
        run_to_done(&fakes, &mut engine),
        names(&["Inbox", "Planning", "Building", "Proving", "Review", "Done"])
    );
}

#[test]
fn an_added_phase_runs() {
    let (fakes, mut engine) = board(&blueprint(&[
        PLANNING,
        BUILDING,
        "Security pass|agent|prompt = \"Look for holes.\"",
        PROVING,
        REVIEW,
        MERGE,
    ]));
    assert_eq!(
        run_to_done(&fakes, &mut engine),
        names(&["Inbox", "Planning", "Building", "Security pass", "Proving", "Review", "Done"])
    );
    let prompts: Vec<String> = fakes.agent.requests.lock().unwrap().iter().map(|r| r.prompt.clone()).collect();
    assert!(prompts.iter().any(|p| p.contains("Look for holes.")), "the added phase's instructions reach its run");
}

#[test]
fn a_removed_phase_runs() {
    let (fakes, mut engine) = board(&blueprint(&[PLANNING, BUILDING, REVIEW, MERGE]));
    assert_eq!(
        run_to_done(&fakes, &mut engine),
        names(&["Inbox", "Planning", "Building", "Review", "Done"])
    );
}

#[test]
fn a_blueprint_with_no_planning_phase_runs() {
    let (fakes, mut engine) = board(&blueprint(&[BUILDING, PROVING, REVIEW, MERGE]));
    assert_eq!(run_to_done(&fakes, &mut engine), names(&["Inbox", "Building", "Proving", "Review", "Done"]));
}

#[test]
fn a_renamed_phase_runs() {
    let (fakes, mut engine) = board(&blueprint(&[
        "Think|agent|wait = true",
        "Make|agent|",
        "Verify|checks|project_checks = true;on_fail = { back_to = \"Make\" }",
        "Sign off|approval|",
        "Ship|deliver|pull_request = true",
    ]));
    assert_eq!(
        run_to_done(&fakes, &mut engine),
        names(&["Inbox", "Think", "Make", "Verify", "Sign off", "Done"])
    );
}

#[test]
fn a_reordered_phase_runs() {
    // The extra agent step comes after the checks, so passing the checks hands the card to an
    // agent, not to a person.
    let (fakes, mut engine) = board(&blueprint(&[
        PLANNING,
        BUILDING,
        PROVING,
        "Polish|agent|",
        REVIEW,
        MERGE,
    ]));
    assert_eq!(
        run_to_done(&fakes, &mut engine),
        names(&["Inbox", "Planning", "Building", "Proving", "Polish", "Review", "Done"])
    );
}

#[test]
fn a_failed_check_goes_back_to_the_phase_the_blueprint_names() {
    let (fakes, mut engine) = board(&blueprint(&[
        PLANNING,
        "Drafting|agent|",
        "Polish|agent|",
        "Verify|checks|project_checks = true;on_fail = { back_to = \"Drafting\" }",
        REVIEW,
        MERGE,
    ]));
    engine.dispatch(Command::PromoteToTicket { card: 1, criteria: vec![] }).unwrap();
    scripted_plan(&fakes);
    engine.dispatch(Command::PlanCard { card: 1, repo: REPO.into() }).unwrap();
    engine.dispatch(Command::ApprovePlan { card: 1 }).unwrap();
    for to in ["Drafting", "Polish"] {
        assert_eq!(here(&engine).0, to);
        fakes.agent.scripted.lock().unwrap().push(ScriptedRun::clean("work", &["Did it"], 0.1, 3));
        engine.dispatch(Command::StartRun { card: 1, repo: REPO.into(), prompt: None }).unwrap();
        fakes.worktrees.set_changed_files(&["src/lib.rs"]);
        if to == "Drafting" {
            let polish = factory_board_engine::Phase::new("Polish");
            engine.dispatch(Command::MoveCard { card: 1, to: polish, by: Mover::Agent }).unwrap();
        }
    }
    engine
        .dispatch(Command::MoveCard { card: 1, to: factory_board_engine::Phase::new("Verify"), by: Mover::Agent })
        .unwrap();
    fakes.worktrees.script_check("cargo test", false, "FAILED");
    engine.dispatch(Command::RunProving { card: 1, repo: REPO.into() }).unwrap();
    assert_eq!(here(&engine).0, "Drafting");
}

#[test]
fn a_phase_can_hold_the_card_until_a_person_approves() {
    let (fakes, mut engine) = board(&blueprint(&[
        PLANNING,
        "Building|agent|wait = true",
        PROVING,
        REVIEW,
        MERGE,
    ]));
    engine.dispatch(Command::PromoteToTicket { card: 1, criteria: vec![] }).unwrap();
    scripted_plan(&fakes);
    engine.dispatch(Command::PlanCard { card: 1, repo: REPO.into() }).unwrap();
    engine.dispatch(Command::ApprovePlan { card: 1 }).unwrap();
    fakes.agent.scripted.lock().unwrap().push(ScriptedRun::clean("build", &["Built"], 0.1, 3));
    engine.dispatch(Command::StartRun { card: 1, repo: REPO.into(), prompt: None }).unwrap();

    // The agent may not carry the card out of a phase that asks for a person.
    let events = engine
        .dispatch(Command::MoveCard { card: 1, to: factory_board_engine::Phase::new("Proving"), by: Mover::Agent })
        .unwrap();
    assert!(matches!(events[0], Event::MoveRefused { .. }), "{events:?}");
    assert_eq!(here(&engine).0, "Building");

    engine
        .dispatch(Command::MoveCard { card: 1, to: factory_board_engine::Phase::new("Proving"), by: Mover::Founder })
        .unwrap();
    assert_eq!(here(&engine).0, "Proving");
}

#[test]
fn an_agent_never_delivers_or_approves_whatever_the_phases() {
    let (fakes, mut engine) = board(&blueprint(&[BUILDING, REVIEW, MERGE]));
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
fn a_delivery_that_skips_a_person_is_refused_with_a_reason() {
    let file = parse(&blueprint(&[PLANNING, BUILDING, PROVING, MERGE])).unwrap();
    let why = not_runnable(&file).join("\n");
    assert!(why.contains("Merge") && why.contains("person") && why.contains("approval"), "{why}");

    let early = parse(&blueprint(&[PLANNING, BUILDING, REVIEW, MERGE, "Afterwards|agent|"])).unwrap();
    assert!(not_runnable(&early).join("\n").contains("last"), "a delivery ends the blueprint");
}

#[test]
fn a_file_asking_for_what_the_board_cannot_do_yet_is_refused_and_named() {
    let text = blueprint(&[PLANNING, BUILDING, "Proving|checks|project_checks = true;wait = true", REVIEW, MERGE]);
    let (fakes, mut engine) = board(&text);
    let why = engine.blueprint_problem(REPO).expect("reported before any run");
    assert!(why.contains("Proving") && why.contains("wait for a person after the checks"), "{why}");
    engine.dispatch(Command::PromoteToTicket { card: 1, criteria: vec![] }).unwrap();
    assert!(engine.dispatch(Command::PlanCard { card: 1, repo: REPO.into() }).is_err());
    assert!(fakes.agent.requests.lock().unwrap().is_empty());
    // The editor will not save it either.
    let save = Command::SaveBlueprint { repo: REPO.into(), text, previous: Some(fakes.repo.get("blueprint.toml").unwrap()) };
    assert!(engine.dispatch(save).is_err());
}

#[test]
fn no_phase_name_can_stand_for_inbox_or_done() {
    for reserved in ["Inbox", "Done"] {
        let why = parse(&blueprint(&[&format!("{reserved}|agent|"), REVIEW, MERGE])).unwrap_err().join("\n");
        assert!(why.contains(reserved) && why.contains("reserved"), "{why}");
    }
}

/// Take card #1 to the checks phase "Verify" of a blueprint whose only builder is "Drafting".
fn at_verify(on_fail: &str, factory: Option<&str>) -> (Fakes, Engine) {
    let verify = format!("Verify|checks|project_checks = true;on_fail = {on_fail}");
    let (fakes, mut engine) = board(&blueprint(&[PLANNING, "Drafting|agent|", &verify, REVIEW, MERGE]));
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
        .dispatch(Command::MoveCard { card: 1, to: factory_board_engine::Phase::new("Verify"), by: Mover::Agent })
        .unwrap();
}

fn fail_verify(fakes: &Fakes, engine: &mut Engine) {
    fakes.worktrees.script_check("cargo test", false, "assertion failed: export is empty");
    engine.dispatch(Command::RunProving { card: 1, repo: REPO.into() }).unwrap();
}

fn with_retries(n: u32) -> String {
    FACTORY_TOML.replace("concurrency = 2", &format!("concurrency = 2\nretries = {n}"))
}

#[test]
fn the_phase_it_returns_to_is_told_why_it_failed() {
    let (fakes, mut engine) = at_verify("{ back_to = \"Drafting\" }", None);
    fail_verify(&fakes, &mut engine);
    assert_eq!(here(&engine).0, "Drafting");
    fakes.agent.scripted.lock().unwrap().push(ScriptedRun::clean("work", &["Fixed"], 0.1, 3));
    engine.dispatch(Command::ResumeRun { card: 1, repo: REPO.into() }).unwrap();
    let prompt = fakes.agent.requests.lock().unwrap().last().unwrap().prompt.clone();
    assert!(prompt.contains("export is empty"), "{prompt}");
}

#[test]
fn a_phase_can_set_how_many_times_it_returns_before_asking_a_person() {
    // The project file allows two; the phase says one, and the phase wins.
    let (fakes, mut engine) = at_verify("{ back_to = \"Drafting\", retries = 1 }", Some(&with_retries(2)));
    fail_verify(&fakes, &mut engine);
    assert_eq!(here(&engine).0, "Drafting");
    redo(&fakes, &mut engine, true);
    fail_verify(&fakes, &mut engine);
    assert_eq!(here(&engine).0, "Verify", "the card stops where it failed");
    assert_eq!(engine.morning_review().needs_you.len(), 1);
}

#[test]
fn a_limit_left_out_comes_from_the_project_file() {
    let (fakes, mut engine) = at_verify("{ back_to = \"Drafting\" }", Some(&with_retries(2)));
    for _ in 0..2 {
        fail_verify(&fakes, &mut engine);
        assert_eq!(here(&engine).0, "Drafting");
        redo(&fakes, &mut engine, true);
    }
    fail_verify(&fakes, &mut engine);
    assert_eq!(here(&engine).0, "Verify");
    assert_eq!(engine.morning_review().needs_you.len(), 1);
}

#[test]
fn going_back_to_a_later_or_unknown_phase_is_refused_when_the_file_is_read() {
    for back in ["Review", "Verify", "Nowhere"] {
        let verify = format!("Verify|checks|project_checks = true;on_fail = {{ back_to = \"{back}\" }}");
        let why = parse(&blueprint(&[PLANNING, "Drafting|agent|", &verify, REVIEW, MERGE])).unwrap_err().join("\n");
        assert!(why.contains("Verify") && why.contains("earlier phase"), "{back}: {why}");
    }
}
