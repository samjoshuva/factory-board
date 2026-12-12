//! Inbox destinations: where a Card enters its Workflow, through the engine interface.

use factory_board_engine::fakes::{Attempt, Fakes, ScriptedRun};
use factory_board_engine::workflow::{parse, read, DEFAULT_WORKFLOW};
use factory_board_engine::{CardKind, Command, Engine, Mover, Phase, PhaseChange, PhaseEdit, ProofKind, Status, TimelineKind};
use serde_json::json;

const FACTORY: &str = "[repo]\nbase_branch = \"main\"\n\n[[checks]]\nname = \"tests\"\ncommand = \"cargo test\"\n";
const CHOICE: &str = "inbox = [{ to = \"Planning\", when = \"a plan is asked for\" }, { to = \"Building\", when = \"the change is defined\" }]";

/// The software Workflow with `line` among its own settings.
fn with_inbox(line: &str) -> String {
    DEFAULT_WORKFLOW.replace("agent = \"claude\"\n", &format!("agent = \"claude\"\n{line}\n"))
}

fn refused(text: &str) -> String {
    match read(text) {
        Ok((_, all)) => all.join("\n"),
        Err(p) => p.join("\n"),
    }
}

/// A board with one Idea under `workflow`; returns its number.
fn board(workflow: &str, orchestrator: bool) -> (Fakes, Engine, u64) {
    let fakes = Fakes::new();
    fakes.repo.put("factory.toml", FACTORY);
    fakes.repo.put("workflow.toml", workflow);
    let mut engine = Engine::new(fakes.ports(100)).unwrap();
    engine.dispatch(Command::SetOrchestrator { repo: "/repo".into(), enabled: orchestrator }).unwrap();
    // Before a repo is connected a card has no issue to write criteria to.
    engine.dispatch(Command::ConnectRepo { repo: "me/app".into() }).unwrap();
    engine.dispatch(Command::CaptureIdea { title: "Export".into() }).unwrap();
    let id = engine.state().cards[0].id;
    (fakes, engine, id)
}

/// The same, with the Idea promoted to a Ticket by the founder.
fn ticket(workflow: &str, orchestrator: bool) -> (Fakes, Engine, u64) {
    let (fakes, mut engine, id) = board(workflow, orchestrator);
    promote(&mut engine, id);
    (fakes, engine, id)
}

fn promote(engine: &mut Engine, id: u64) {
    engine.dispatch(Command::PromoteToTicket { card: id, criteria: vec!["Export writes a file".into()] }).unwrap();
}

fn turn(fakes: &Fakes, engine: &mut Engine, calls: Vec<Attempt>) -> Vec<(String, bool)> {
    let before = fakes.agent.replies().len();
    fakes.agent.scripted.lock().unwrap().push(ScriptedRun::attempting("orch", calls));
    engine.dispatch(Command::WakeOrchestrator { repo: "/repo".into() }).unwrap();
    fakes.agent.replies()[before..].iter().map(|r| (r.text.clone(), r.is_error)).collect()
}

fn take(fakes: &Fakes, engine: &mut Engine, id: u64, to: &str, reason: &str) -> (String, bool) {
    turn(fakes, engine, vec![Attempt::board("take_path", json!({"card": id, "to": to, "reason": reason}))]).remove(0)
}

fn phase(engine: &Engine) -> String {
    engine.state().cards[0].phase.to_string()
}

fn timeline(engine: &Engine, id: u64) -> String {
    engine.timeline(id).iter().map(|e| e.text.clone()).collect::<Vec<_>>().join("\n")
}

#[test]
fn a_promoted_ticket_with_a_choice_stays_in_the_inbox_and_the_orchestrator_routes_it_with_a_reason() {
    let (fakes, mut engine, id) = ticket(&with_inbox(CHOICE), true);
    assert_eq!(phase(&engine), "Inbox");
    assert!(engine.orchestrator_wanted());

    let answer = turn(&fakes, &mut engine, vec![Attempt::board("read_card", json!({"card": id}))]).remove(0).0;
    let card: serde_json::Value = serde_json::from_str(&answer).unwrap();
    assert_eq!(
        card["paths"],
        json!([{"to": "Planning", "when": "a plan is asked for"}, {"to": "Building", "when": "the change is defined"}])
    );

    let (text, is_error) = take(&fakes, &mut engine, id, "Building", "The change is spelled out.");

    assert!(!is_error, "{text}");
    assert_eq!(phase(&engine), "Building");
    assert!(engine.state().cards[0].waiting);
    let log = timeline(&engine, id);
    assert!(log.contains("Inbox to Building") && log.contains("The change is spelled out."), "{log}");

    let answers = turn(&fakes, &mut engine, vec![Attempt::board("start_worker", json!({"card": id, "brief": "Build it."}))]);
    assert!(!answers[0].1, "{answers:?}");
}

#[test]
fn with_one_unconditional_inbox_destination_a_promoted_ticket_goes_there() {
    // Planning still leads somewhere, but nothing leads to it unless the Inbox does.
    let only = "inbox = [{ to = \"Building\" }]";
    assert!(refused(&with_inbox(only)).contains("nothing leads to it"));
    let text = with_inbox(only).replace("name = \"Building\"\nstep = \"agent\"", "name = \"Building\"\nstep = \"agent\"\npaths = [{ to = \"Planning\", when = \"it needs a plan\" }, { to = \"Proving\" }]");
    let text = text.replace("name = \"Planning\"\nstep = \"agent\"\nwait = true", "name = \"Planning\"\nstep = \"agent\"\npaths = [{ to = \"Proving\" }]");

    let (_, engine, _) = ticket(&text, false);

    assert_eq!(phase(&engine), "Building");
}

#[test]
fn a_workflow_without_inbox_destinations_still_starts_at_the_first_phase() {
    let (_, engine, _) = ticket(DEFAULT_WORKFLOW, false);
    assert_eq!(phase(&engine), "Planning");
}

#[test]
fn an_idea_is_never_routed_by_the_orchestrator() {
    let (fakes, mut engine, id) = board(&with_inbox(CHOICE), true);

    let (text, is_error) = take(&fakes, &mut engine, id, "Building", "Seems defined.");

    assert!(is_error && text.contains("Idea"), "{text}");
    assert_eq!(phase(&engine), "Inbox");
    assert_eq!(engine.state().cards[0].kind, CardKind::Idea);
}

#[test]
fn an_inbox_destination_that_is_not_declared_is_refused() {
    let (fakes, mut engine, id) = ticket(&with_inbox(CHOICE), true);

    let (text, is_error) = take(&fakes, &mut engine, id, "Proving", "Skip it all.");

    assert!(is_error && text.contains("not a declared path"), "{text}");
    assert_eq!(phase(&engine), "Inbox");
}

#[test]
fn without_the_orchestrator_the_ticket_waits_for_the_founder_who_picks() {
    let (_, mut engine, id) = ticket(&with_inbox(CHOICE), false);
    assert_eq!(phase(&engine), "Inbox");
    assert_eq!(engine.state().cards[0].status, Status::NeedsYou);
    assert!(timeline(&engine, id).contains("Pick where this goes"));

    engine
        .dispatch(Command::MoveCard { card: id, to: Phase::new("Building"), by: Mover::Founder })
        .unwrap();

    assert_eq!(phase(&engine), "Building");
    assert_eq!(engine.state().cards[0].status, Status::Idle);
}

#[test]
fn a_build_does_not_start_on_a_ticket_with_no_plan_and_no_criteria_and_the_founder_is_asked() {
    let (fakes, mut engine, id) = ticket(&with_inbox(CHOICE), true);
    // The criteria are gone from the issue since it became a Ticket.
    engine.dispatch(Command::SetBody { card: id, body: "Export the board.".into() }).unwrap();

    let (text, is_error) = take(&fakes, &mut engine, id, "Building", "Looks defined.");

    assert!(!is_error, "{text}");
    assert_eq!(phase(&engine), "Inbox");
    let questions = engine.founder_questions();
    assert_eq!(questions.len(), 1, "{questions:?}");
    assert!(questions[0].text.contains("no plan") && questions[0].text.contains("Building"), "{}", questions[0].text);
    assert!(engine.timeline(id).iter().any(|e| matches!(e.kind, TimelineKind::QuestionAsked { .. })));
}

#[test]
fn the_plan_phase_is_entered_by_choice_before_a_plan_is_drafted() {
    let (fakes, mut engine, id) = ticket(&with_inbox(CHOICE), true);

    let (text, is_error) = turn(&fakes, &mut engine, vec![Attempt::board("draft_plan", json!({"card": id}))]).remove(0);
    assert!(is_error && text.contains("take_path"), "{text}");

    let (text, is_error) = take(&fakes, &mut engine, id, "Planning", "A plan is asked for.");
    assert!(!is_error, "{text}");
    assert_eq!(phase(&engine), "Planning");
}

#[test]
fn every_entry_into_delivery_needs_an_approval() {
    let text = with_inbox("inbox = [{ to = \"Planning\", when = \"a plan is asked for\" }, { to = \"Merge\" }]");
    let why = refused(&text);
    assert!(why.contains("the Inbox") && why.contains("without an approval"), "{why}");
}

#[test]
fn an_inbox_destination_must_exist_and_only_the_last_may_have_no_condition() {
    let why = refused(&with_inbox("inbox = [{ to = \"Nowhere\" }, { to = \"Planning\" }]"));
    assert!(why.contains("\"Nowhere\" is not a phase") && why.contains("only the last"), "{why}");
}

#[test]
fn a_workflow_with_a_base_takes_the_bases_inbox() {
    let text = format!("{}\n[workflows.bugs]\nbase = \"software\"\nlabels = [\"bug\"]\n", with_inbox(CHOICE));
    let file = parse(&text).unwrap();
    assert_eq!(file.workflows["bugs"].inbox, file.workflows["software"].inbox);
}

#[test]
fn the_diagram_draws_every_inbox_destination_with_its_condition() {
    let (_, engine, _) = board(&with_inbox(CHOICE), false);
    let outline = engine.workflow_outline("/repo");
    let from_inbox: Vec<(String, Option<String>)> = outline
        .workflows
        .iter()
        .find(|w| w.name == "software")
        .unwrap()
        .diagram
        .paths
        .iter()
        .filter(|p| p.from == "Inbox")
        .map(|p| (p.to.clone(), p.when.clone()))
        .collect();
    assert_eq!(
        from_inbox,
        vec![("Planning".into(), Some("a plan is asked for".into())), ("Building".into(), Some("the change is defined".into()))]
    );
}

#[test]
fn a_build_entry_is_not_started_as_written_before_a_path_is_chosen() {
    let (fakes, mut engine, id) = ticket(&with_inbox(CHOICE), true);
    let (text, is_error) =
        turn(&fakes, &mut engine, vec![Attempt::board("start_worker", json!({"card": id, "brief": "Go."}))]).remove(0);
    assert!(is_error && text.contains("take_path"), "{text}");
    assert_eq!(phase(&engine), "Inbox");
}

#[test]
fn checks_are_not_entered_with_nothing_built_and_the_founder_is_asked() {
    let line = "inbox = [{ to = \"Planning\", when = \"a plan is asked for\" }, { to = \"Proving\", when = \"only a check is asked for\" }, { to = \"Building\" }]";
    let (fakes, mut engine, id) = ticket(&with_inbox(line), true);

    let (text, is_error) = take(&fakes, &mut engine, id, "Proving", "Only a check.");

    assert!(!is_error, "{text}");
    assert_eq!(phase(&engine), "Inbox");
    assert!(engine.founder_questions()[0].text.contains("nothing has been built"));
}

#[test]
fn a_ticket_is_not_routed_from_the_inbox_of_a_workflow_that_does_not_declare_one() {
    let (fakes, mut engine, id) = ticket(DEFAULT_WORKFLOW, true);
    engine
        .dispatch(Command::MoveCard { card: id, to: Phase::new("Inbox"), by: Mover::Founder })
        .unwrap();

    let (text, is_error) = take(&fakes, &mut engine, id, "Planning", "Back again.");

    assert!(is_error && text.contains("only the founder"), "{text}");
    assert_eq!(phase(&engine), "Inbox");
}

// A Docs phase after Proving, entered from the Inbox, goes straight to the review.
#[test]
fn an_agent_entered_from_the_inbox_still_has_to_pass_the_checks() {
    let text = with_inbox("inbox = [{ to = \"Planning\", when = \"a plan is asked for\" }, { to = \"Docs\" }]")
        .replace(
            "name = \"Proving\"\nstep = \"checks\"",
            "name = \"Proving\"\nstep = \"checks\"\npaths = [{ to = \"Review\" }]",
        )
        .replace(
            "[[workflows.software.phases]]\nname = \"Review\"",
            "[[workflows.software.phases]]\nname = \"Docs\"\nstep = \"agent\"\n\n[[workflows.software.phases]]\nname = \"Review\"",
        );
    let why = refused(&text);
    // Reached only through the Inbox's Docs entry: the review is met with the checks not run.
    assert!(why.contains("\"Review\"") && why.contains("without the checks"), "{why}");
}

#[test]
fn renaming_a_phase_renames_it_in_the_inbox_destinations() {
    let (_, engine, _) = board(DEFAULT_WORKFLOW, false);
    let own = "[workflows.bugs]\nbase = \"software\"\nlabels = [\"bug\"]\ninbox = [{ to = \"Building\" , when = \"Building it\" }, { to = \"Planning\" }]\n";
    let text = format!("{}\n{own}", with_inbox(CHOICE));

    let out = engine
        .edit_workflow_text(
            &text,
            &PhaseEdit { workflow: "software".into(), phase: 1, change: PhaseChange::Name("Making".into()) },
        )
        .unwrap();

    let file = parse(&out).unwrap_or_else(|p| panic!("{p:?}\n{out}"));
    for name in ["software", "bugs"] {
        let to: Vec<&str> = file.workflows[name].inbox.iter().map(|p| p.to.as_str()).collect();
        assert!(to.contains(&"Making") && !to.contains(&"Building"), "{name}: {to:?}");
    }
    assert!(out.contains("when = \"Building it\""), "{out}");
}

#[test]
fn an_exported_workflow_keeps_its_inbox() {
    let (_, engine, _) = board(&with_inbox(CHOICE), false);
    let shared = engine.export_workflow("/repo", "software").unwrap();

    let preview = engine.preview_workflow_import("/repo", &shared);

    assert!(preview.problems.is_empty(), "{:?}\n{shared}", preview.problems);
    assert!(shared.contains("the change is defined"), "{shared}");
}

/// A Ticket routed straight from the Inbox to Building, with its build run.
fn built_as_written(factory: &str) -> (Fakes, Engine, u64) {
    let (fakes, mut engine, id) = ticket(&with_inbox(CHOICE), false);
    fakes.repo.put("factory.toml", factory);
    engine.dispatch(Command::MoveCard { card: id, to: Phase::new("Building"), by: Mover::Founder }).unwrap();
    fakes.agent.scripted.lock().unwrap().push(ScriptedRun::clean("s", &["Built it"], 0.1, 3));
    engine.dispatch(Command::StartRun { card: id, repo: "/repo".into(), prompt: None }).unwrap();
    (fakes, engine, id)
}

#[test]
fn a_ticket_built_as_written_is_proved_by_the_projects_failing_first_test() {
    let recipe = format!("{FACTORY}\n[proof.behaviour]\ntest = \"cargo test --test export\"\ntest_paths = [\"tests/**\"]\n");

    let (fakes, engine, id) = built_as_written(&recipe);

    let plan = &engine.state().plans[&id];
    assert_eq!(plan.proof_kinds, vec![ProofKind::BehaviourOrData]);
    assert_eq!(plan.criteria.iter().map(|c| (c.number, c.proof)).collect::<Vec<_>>(), vec![(1, ProofKind::BehaviourOrData)]);
    // The builder is told, since there is no plan text to tell it.
    let prompt = fakes.agent.requests.lock().unwrap().last().unwrap().prompt.clone();
    assert!(prompt.contains("fails without your change") && prompt.contains("tests/**"), "{prompt}");
}

#[test]
fn a_ticket_built_as_written_asks_for_no_proof_when_the_project_has_no_test_recipe() {
    let (fakes, engine, id) = built_as_written(FACTORY);

    let plan = &engine.state().plans[&id];
    assert_eq!((plan.proof_kinds.clone(), plan.criteria.len()), (vec![ProofKind::None], 0));
    assert!(!fakes.agent.requests.lock().unwrap().last().unwrap().prompt.contains("fails without your change"));
}
