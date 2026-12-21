//! A Source that shows the board's work to its owner and takes their replies (ADR 0020).

use factory_board_engine::fakes::{Fakes, ScriptedRun};
use factory_board_engine::ports::{ReplyKind, ReportState, SourceContext, SourceFact, SourceSkill};
use factory_board_engine::{Command, Engine, PlanDraft, PlanState, ProofKind, Secret};

const BODY: &str = "Do it.\n\n## Acceptance criteria\n\n1. It works\n";

fn connected() -> (Fakes, Engine) {
    let fakes = Fakes::new();
    fakes.tasks.capabilities.lock().unwrap().exchange = true;
    let mut engine = Engine::new(fakes.ports(100)).unwrap();
    engine
        .dispatch(Command::ConnectTasks {
            address: "https://work.example/mcp".into(),
            token: Secret("t".into()),
            project_id: "p1".into(),
            project_name: "Acme".into(),
            more: vec![],
        })
        .unwrap();
    (fakes, engine)
}

fn run(engine: &mut Engine, command: Command) {
    engine.dispatch(command).unwrap();
}

fn card(engine: &Engine, key: &str) -> factory_board_engine::Card {
    engine.state().cards.iter().find(|c| c.origin.key == key).expect("a card").clone()
}

fn filed(labels: &[&str]) -> (Fakes, Engine, String) {
    let (fakes, mut engine) = connected();
    let key = fakes.tasks.file("Export invoices", BODY, labels);
    run(&mut engine, Command::Sync);
    (fakes, engine, key)
}

#[test]
fn a_card_is_published_once_until_it_changes() {
    let (fakes, mut engine, key) = filed(&["factory"]);
    run(&mut engine, Command::Exchange);
    run(&mut engine, Command::Exchange);

    assert_eq!(fakes.tasks.published(), 1);
    assert_eq!(fakes.tasks.shown(&key).unwrap().state, ReportState::Queued);
}

#[test]
fn a_task_sent_from_the_source_becomes_a_card_without_the_label() {
    let (fakes, mut engine, key) = filed(&[]);
    assert!(engine.state().cards.is_empty());

    let id = fakes.tasks.reply(&key, ReplyKind::Send, None, None, None);
    run(&mut engine, Command::Exchange);
    run(&mut engine, Command::Sync);
    run(&mut engine, Command::Exchange);

    assert_eq!(card(&engine, &key).title, "Export invoices");
    assert_eq!(fakes.tasks.outcomes(), [(id, true, None)]);
    // Not started is not the same as waiting on the person.
    let shown = fakes.tasks.shown(&key).unwrap();
    assert_eq!((shown.state, shown.ask.is_none()), (ReportState::Queued, true), "{shown:?}");
}

fn planned() -> (Fakes, Engine, String, u64) {
    let (fakes, mut engine, key) = filed(&["factory"]);
    fakes.repo.put("factory.toml", "[repo]\nbase_branch = \"main\"\n[worktree]\nsetup = []\n[[checks]]\nname = \"tests\"\ncommand = \"cargo test\"\n[limits]\nretries = 2\n");
    let id = card(&engine, &key).id;
    let draft = PlanDraft { summary: "Add an export button.".into(), proof_kinds: vec![ProofKind::None], ..Default::default() };
    fakes.agent.scripted.lock().unwrap().push(ScriptedRun::planning("p", draft));
    run(&mut engine, Command::PlanCard { card: id, repo: "/repo".into() });
    (fakes, engine, key, id)
}

#[test]
fn a_proposed_plan_is_asked_and_an_approval_from_the_source_approves_it() {
    let (fakes, mut engine, key, id) = planned();
    run(&mut engine, Command::Exchange);

    let ask = fakes.tasks.shown(&key).unwrap().ask.expect("an ask");
    assert!(ask.body.contains("Add an export button.") && ask.body.contains("It works"), "{}", ask.body);
    assert_eq!(fakes.tasks.shown(&key).unwrap().state, ReportState::NeedsYou);

    let reply = fakes.tasks.reply(&key, ReplyKind::Answer, Some(&ask.key), Some("approve"), None);
    run(&mut engine, Command::Exchange);
    run(&mut engine, Command::Exchange);

    assert_eq!(engine.state().plans[&id].state, PlanState::Approved);
    assert_eq!(fakes.tasks.outcomes(), [(reply, true, None)]);
}

#[test]
fn an_answer_to_something_no_longer_asked_is_refused_and_changes_nothing() {
    let (fakes, mut engine, key, id) = planned();
    let reply = fakes.tasks.reply(&key, ReplyKind::Answer, Some("plan-old"), Some("approve"), None);
    run(&mut engine, Command::Exchange);
    run(&mut engine, Command::Exchange);

    assert_eq!(engine.state().plans[&id].state, PlanState::Proposed);
    let outcomes = fakes.tasks.outcomes();
    assert_eq!((outcomes[0].0.as_str(), outcomes[0].1), (reply.as_str(), false));
}

#[test]
fn what_the_source_knows_reaches_no_agent_until_it_is_turned_on() {
    let (fakes, mut engine, _) = filed(&["factory"]);
    fakes.tasks.set_context(SourceContext {
        version: "1".into(),
        project: "Website".into(),
        facts: vec![SourceFact { kind: "rule".into(), statement: "Invoices show the tax line".into() }],
        skills: vec![SourceSkill { id: "s1".into(), name: "Invoices".into(), description: String::new(), body: "Use CSV.".into() }],
        ..Default::default()
    });
    run(&mut engine, Command::Exchange);
    assert!(engine.state().github.exchange.contexts.is_empty());

    run(&mut engine, Command::SetSourceContext { on: true });
    run(&mut engine, Command::Exchange);
    assert_eq!(engine.state().github.exchange.contexts["p1"].facts.len(), 1);
    assert!(engine.state().github.exchange.skills_on.is_empty());

    run(&mut engine, Command::SetSourceSkill { id: "s1".into(), on: true });
    assert!(engine.state().github.exchange.skills_on.contains_key("s1"));

    run(&mut engine, Command::SetSourceContext { on: false });
    assert!(engine.state().github.exchange.contexts.is_empty());
}

#[test]
fn the_planner_is_given_agreed_facts_and_only_the_skills_turned_on() {
    let (fakes, mut engine, _) = filed(&["factory"]);
    fakes.tasks.set_context(SourceContext {
        version: "1".into(),
        project: "Website".into(),
        facts: vec![SourceFact { kind: "rule".into(), statement: "Invoices show the tax line".into() }],
        skills: vec![
            SourceSkill { id: "s1".into(), name: "Invoices".into(), description: String::new(), body: "Use CSV.".into() },
            SourceSkill { id: "s2".into(), name: "Other".into(), description: String::new(), body: "Never turned on.".into() },
        ],
        ..Default::default()
    });
    run(&mut engine, Command::SetSourceContext { on: true });
    run(&mut engine, Command::Exchange);
    run(&mut engine, Command::SetSourceSkill { id: "s1".into(), on: true });
    fakes.repo.put("factory.toml", "[repo]\nbase_branch = \"main\"\n[worktree]\nsetup = []\n[[checks]]\nname = \"tests\"\ncommand = \"cargo test\"\n[limits]\nretries = 2\n");
    let draft = PlanDraft { summary: "s".into(), proof_kinds: vec![ProofKind::None], ..Default::default() };
    fakes.agent.scripted.lock().unwrap().push(ScriptedRun::planning("p", draft));
    let id = engine.state().cards[0].id;
    run(&mut engine, Command::PlanCard { card: id, repo: "/repo".into() });

    let prompt = fakes.agent.requests.lock().unwrap().last().unwrap().prompt.clone();
    assert!(prompt.contains("Invoices show the tax line") && prompt.contains("Use CSV."), "{prompt}");
    assert!(!prompt.contains("Never turned on."));
}

#[test]
fn changes_asked_after_delivery_become_a_follow_up_card() {
    let (fakes, mut engine, key) = filed(&["factory"]);
    let id = card(&engine, &key).id;
    fakes.tasks.edit(&key, |t| t.status = Some(factory_board_engine::WorkStatus::Done));
    run(&mut engine, Command::Sync);
    assert!(card(&engine, &key).phase.is_done(), "card {id} follows the Task");

    fakes.tasks.reply(&key, ReplyKind::Rework, None, None, Some("Add the totals row"));
    run(&mut engine, Command::Exchange);

    assert!(engine.state().cards.iter().any(|c| c.title == "Follow up: Export invoices"));
}

#[test]
fn a_suggested_rule_is_sent_once() {
    let (fakes, mut engine, key) = filed(&["factory"]);
    let id = card(&engine, &key).id;
    run(&mut engine, Command::SuggestRule { card: id, statement: "Exports are CSV".into() });
    run(&mut engine, Command::Exchange);
    run(&mut engine, Command::Exchange);

    assert_eq!(fakes.tasks.rules(), [(key, "Exports are CSV".to_string())]);
}

#[test]
fn screenshots_of_the_proof_go_with_the_card_once() {
    use factory_board_engine::ports::ProofFolder;
    let (fakes, mut engine, key) = filed(&["factory"]);
    let id = card(&engine, &key).id;
    fakes.proof.write(id, 1, "home.png", b"png").unwrap();
    fakes.proof.write(id, 1, "tests.log", b"log").unwrap();
    run(&mut engine, Command::Exchange);
    run(&mut engine, Command::SetLater { card: id, later: true });
    run(&mut engine, Command::Exchange);

    assert_eq!(fakes.tasks.images(), [(key, "home.png".to_string())]);
}
