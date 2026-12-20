//! Secrets a delivery command needs: named by the Blueprint, kept in the keychain, handed only to
//! the approved delivery command, and written nowhere else.

use factory_board_engine::fakes::{Fakes, ScriptedRun};
use factory_board_engine::ports::Store;
use factory_board_engine::{Command, CriterionState, Engine, Event, Mover, Phase, Secret};

const REPO: &str = "/repo";
const VALUE: &str = "tok-9f3a7c-SECRET-VALUE";

const BLUEPRINT: &str = r#"
version = 1
default = "writing"

[blueprints.writing]

[[blueprints.writing.phases]]
name = "Draft"
step = "agent"

[[blueprints.writing.phases]]
name = "Check"
step = "checks"
commands = ["wc -w draft.md"]
on_fail = { back_to = "Draft", retries = 1 }

[[blueprints.writing.phases]]
name = "Sign off"
step = "approval"

[[blueprints.writing.phases]]
name = "Publish"
step = "deliver"
commands = ["./publish.sh draft.md"]
secrets = ["PUBLISH_TOKEN"]
"#;

fn card_at_sign_off() -> (Fakes, Engine) {
    let fakes = Fakes::new();
    fakes.repo.put("factory.toml", "[repo]\nbase_branch = \"main\"\n");
    fakes.repo.put("blueprint.toml", BLUEPRINT);
    let mut engine = Engine::new(fakes.ports(100)).unwrap();
    engine.dispatch(Command::ConnectRepo { repo: "me/app".into() }).unwrap();
    fakes.github.file_issue("Essay", "Write it.\n\n## Acceptance criteria\n\n1. Reads well\n", &["inbox"]);
    engine.dispatch(Command::Sync).unwrap();
    engine.dispatch(Command::ApproveAsWritten { card: 1, proof_kinds: vec![] }).unwrap();
    fakes.agent.scripted.lock().unwrap().push(ScriptedRun::clean("build", &["Drafted"], 0.1, 3));
    engine.dispatch(Command::StartRun { card: 1, repo: REPO.into(), prompt: None }).unwrap();
    engine.dispatch(Command::MoveCard { card: 1, to: Phase::new("Check"), by: Mover::Agent }).unwrap();
    engine
        .dispatch(Command::ApproveCommands { repo: REPO.into(), blueprint: "writing".into(), phase: "Check".into(), commands: vec!["wc -w draft.md".into()] })
        .unwrap();
    engine.dispatch(Command::RunProving { card: 1, repo: REPO.into() }).unwrap();
    engine.dispatch(Command::SetCriterion { card: 1, number: 1, state: CriterionState::NotApplicable, evidence: None }).unwrap();
    engine
        .dispatch(Command::ApproveCommands { repo: REPO.into(), blueprint: "writing".into(), phase: "Publish".into(), commands: vec!["./publish.sh draft.md".into()] })
        .unwrap();
    engine.dispatch(Command::MoveCard { card: 1, to: Phase::new("Sign off"), by: Mover::Founder }).unwrap();
    (fakes, engine)
}

fn store_secret(engine: &mut Engine, value: &str) {
    engine.dispatch(Command::SetSecret { repo: REPO.into(), name: "PUBLISH_TOKEN".into(), value: Secret(value.into()) }).unwrap();
}

fn deliver(engine: &mut Engine) -> Vec<Event> {
    engine.dispatch(Command::MoveCard { card: 1, to: Phase::done(), by: Mover::Founder }).unwrap()
}

#[test]
fn a_secret_that_is_not_stored_is_asked_for_before_delivery() {
    let (fakes, mut engine) = card_at_sign_off();
    let shown = engine.secrets(REPO);
    assert_eq!(shown.len(), 1);
    assert_eq!((shown[0].name.as_str(), shown[0].stored), ("PUBLISH_TOKEN", false));
    assert_eq!(shown[0].used_by, ["writing / Publish"]);

    let events = deliver(&mut engine);
    assert!(matches!(&events[0], Event::MoveRefused { reason, .. } if reason.contains("PUBLISH_TOKEN") && reason.contains("not stored")), "{events:?}");
    assert!(!fakes.worktrees.commands().iter().any(|c| c.contains("publish.sh")), "nothing ran");
    assert!(!engine.state().cards[0].phase.is_done());
}

#[test]
fn the_stored_secret_reaches_only_the_delivery_command_as_an_environment_variable() {
    let (fakes, mut engine) = card_at_sign_off();
    store_secret(&mut engine, VALUE);
    assert_eq!(fakes.secrets.peek("PUBLISH_TOKEN").as_deref(), Some(VALUE));
    assert!(engine.secrets(REPO)[0].stored);

    deliver(&mut engine);
    assert!(engine.state().cards[0].phase.is_done());
    let envs = fakes.worktrees.command_envs();
    let delivery: Vec<_> = envs.iter().filter(|(c, _)| c.contains("publish.sh")).collect();
    assert_eq!(delivery.len(), 1);
    assert!(delivery[0].1.contains(&("PUBLISH_TOKEN".to_string(), VALUE.to_string())));
    // No other command, and no agent run, ever saw it.
    assert!(envs.iter().filter(|(c, _)| !c.contains("publish.sh")).all(|(_, e)| e.iter().all(|(_, v)| v != VALUE)));
    assert!(fakes.agent.requests.lock().unwrap().iter().all(|r| !format!("{r:?}").contains(VALUE)));
}

#[test]
fn the_value_is_written_nowhere_even_when_a_command_echoes_it() {
    let (fakes, mut engine) = card_at_sign_off();
    let mut seen = format!("{:?}", engine.dispatch(Command::SetSecret { repo: REPO.into(), name: "PUBLISH_TOKEN".into(), value: Secret(VALUE.into()) }));
    // A failing delivery echoes the secret, as a badly written script might.
    fakes.worktrees.script_check("publish.sh", false, &format!("curl: 401 for token {VALUE}"));
    let events = deliver(&mut engine);
    seen += &format!("{events:?}");
    assert!(matches!(&events[0], Event::MoveRefused { reason, .. } if reason.contains("401") && reason.contains("[secret PUBLISH_TOKEN]")), "{events:?}");

    // A passing delivery that echoes it too.
    fakes.worktrees.script_check("publish.sh", true, &format!("uploaded with {VALUE}"));
    seen += &format!("{:?}", deliver(&mut engine));

    let page = engine.card_page(1).unwrap();
    let timeline: String = page.timeline.iter().map(|e| e.text.clone()).collect::<Vec<_>>().join("\n");
    assert!(timeline.contains("401"), "the output is still shown: {timeline}");
    let saved = serde_json::to_string(&fakes.store.load().unwrap()).unwrap();
    let live = serde_json::to_string(engine.state()).unwrap();
    let file = fakes.repo.list_all().iter().filter_map(|p| fakes.repo.get(p)).collect::<Vec<_>>().join("\n");
    for (where_, text) in [("timeline", timeline), ("saved state", saved), ("live state", live), ("blueprint file", file), ("events", seen)] {
        assert!(!text.contains(VALUE), "the secret leaked into the {where_}");
    }
}

#[test]
fn a_person_can_replace_and_remove_it() {
    let (fakes, mut engine) = card_at_sign_off();
    store_secret(&mut engine, VALUE);
    store_secret(&mut engine, "second-value");
    assert_eq!(fakes.secrets.peek("PUBLISH_TOKEN").as_deref(), Some("second-value"));

    let events = engine.dispatch(Command::RemoveSecret { repo: REPO.into(), name: "PUBLISH_TOKEN".into() }).unwrap();
    assert_eq!(events, [Event::SecretRemoved { name: "PUBLISH_TOKEN".into() }]);
    assert!(fakes.secrets.peek("PUBLISH_TOKEN").is_none());
    assert!(!engine.secrets(REPO)[0].stored);
    let events = deliver(&mut engine);
    assert!(matches!(events[0], Event::MoveRefused { .. }), "asked for again");
}

#[test]
fn only_a_secret_a_blueprint_names_can_be_stored_and_the_debug_form_hides_the_value() {
    let (_fakes, mut engine) = card_at_sign_off();
    let err = engine.dispatch(Command::SetSecret { repo: REPO.into(), name: "OTHER".into(), value: Secret("x".into()) }).unwrap_err();
    assert!(err.to_string().contains("OTHER"), "{err}");
    let command = Command::SetSecret { repo: REPO.into(), name: "PUBLISH_TOKEN".into(), value: Secret(VALUE.into()) };
    assert!(!format!("{command:?}").contains(VALUE));
}

#[test]
fn secret_names_must_be_environment_variable_names_on_a_delivery_with_commands() {
    let fakes = Fakes::new();
    fakes.repo.put("factory.toml", "[repo]\nbase_branch = \"main\"\n");
    for (from, to, expect) in [
        ("secrets = [\"PUBLISH_TOKEN\"]", "secrets = [\"not a name\"]", "environment variable"),
        ("secrets = [\"PUBLISH_TOKEN\"]", "secrets = [\"A\", \"A\"]", "twice"),
    ] {
        fakes.repo.put("blueprint.toml", &BLUEPRINT.replace(from, to));
        let engine = Engine::new(fakes.ports(100)).unwrap();
        let problem = engine.blueprint_problem(REPO).unwrap_or_default();
        assert!(problem.contains(expect), "{problem}");
    }
    let on_agent = BLUEPRINT.replace("name = \"Draft\"\nstep = \"agent\"", "name = \"Draft\"\nstep = \"agent\"\nsecrets = [\"X\"]");
    fakes.repo.put("blueprint.toml", &on_agent);
    let engine = Engine::new(fakes.ports(100)).unwrap();
    assert!(engine.blueprint_problem(REPO).unwrap_or_default().contains("deliver"), "an agent step cannot name secrets");
}
