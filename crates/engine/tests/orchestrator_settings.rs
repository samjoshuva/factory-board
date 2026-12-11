//! The Orchestrator's agent and model, set in Settings, through the engine interface.

use factory_board_engine::fakes::{Attempt, Fakes, ScriptedRun};
use factory_board_engine::ports::{AgentMessage, RunOutcome};
use factory_board_engine::{Actor, Command, Engine, Event, OrchestratorSettings};
use serde_json::json;

/// The project file names a Worker model, which the Orchestrator must not pick up.
const TOML: &str = "[repo]\nbase_branch = \"main\"\n\n[agent]\nmodel = \"worker-model\"\n";

fn ready(fakes: &Fakes) -> Engine {
    fakes.repo.put("factory.toml", TOML);
    let mut engine = Engine::new(fakes.ports(100)).unwrap();
    engine.dispatch(Command::SetOrchestrator { repo: "/repo".into(), enabled: true }).unwrap();
    engine
}

fn wake(engine: &mut Engine) {
    engine.dispatch(Command::WakeOrchestrator { repo: "/repo".into() }).unwrap();
}

fn pick(engine: &mut Engine, agent: &str, model: &str) {
    engine.dispatch(Command::SetOrchestratorModel { agent: agent.into(), model: model.into() }).unwrap();
}

fn use_agent(engine: &mut Engine, agent: &str) {
    engine.dispatch(Command::SetOrchestratorAgent { agent: agent.into() }).unwrap();
}

/// A turn whose command rejects the model it was asked for.
fn rejects_the_model(fakes: &Fakes) {
    let mut run = ScriptedRun::clean("s", &[], 0.0, 0);
    run.messages = vec![AgentMessage::ModelRejected];
    run.outcome = RunOutcome::Failed { reason: "API Error: 404".into() };
    fakes.agent.scripted.lock().unwrap().push(run);
}

/// The model each run so far asked for.
fn models_run(fakes: &Fakes) -> Vec<Option<String>> {
    fakes.agent.requests.lock().unwrap().iter().map(|r| r.model.clone()).collect()
}

#[test]
fn the_model_picked_in_settings_is_the_one_the_run_asks_for() {
    let fakes = Fakes::new();
    let mut engine = ready(&fakes);

    pick(&mut engine, "claude", " opus ");
    wake(&mut engine);

    assert_eq!(models_run(&fakes), [Some("opus".to_string())]);
}

#[test]
fn with_no_choice_it_uses_the_agents_default_and_not_the_project_files_model() {
    let fakes = Fakes::new();
    let mut engine = ready(&fakes);

    wake(&mut engine);
    pick(&mut engine, "claude", "opus");
    pick(&mut engine, "claude", "");
    wake(&mut engine);

    assert_eq!(models_run(&fakes), [None, None]);
}

#[test]
fn the_model_is_kept_per_agent_and_survives_a_restart() {
    let fakes = Fakes::new();
    fakes.agent.offer_agent("other", "Other", &["tiny"]);
    let mut engine = ready(&fakes);

    pick(&mut engine, "claude", "opus");
    pick(&mut engine, "other", "tiny");
    use_agent(&mut engine, "other");
    wake(&mut engine);
    let mut engine = Engine::new(fakes.ports(200)).unwrap();
    wake(&mut engine);
    use_agent(&mut engine, "claude");
    wake(&mut engine);

    assert_eq!(models_run(&fakes), ["tiny", "tiny", "opus"].map(|m| Some(m.to_string())));
}

#[test]
fn a_change_during_a_turn_applies_from_the_next_wake() {
    let fakes = Fakes::new();
    let mut engine = ready(&fakes);
    pick(&mut engine, "claude", "opus");

    let turn = engine.prepare_turn("/repo").unwrap();
    pick(&mut engine, "claude", "sonnet");
    let report = turn.execute(&mut |_| {}, &mut |_| vec![]);
    engine.finish_turn(report).unwrap();
    wake(&mut engine);

    assert_eq!(models_run(&fakes), ["opus", "sonnet"].map(|m| Some(m.to_string())));
}

#[test]
fn an_agent_the_board_cannot_run_and_a_name_that_is_not_a_model_are_refused() {
    let fakes = Fakes::new();
    let mut engine = ready(&fakes);

    for command in [
        Command::SetOrchestratorAgent { agent: "nobody".into() },
        Command::SetOrchestratorModel { agent: "nobody".into(), model: "x".into() },
        Command::SetOrchestratorModel { agent: "claude".into(), model: "--dangerously".into() },
        Command::SetOrchestratorModel { agent: "claude".into(), model: "two words".into() },
    ] {
        assert!(engine.dispatch(command.clone()).is_err(), "{command:?}");
    }

    assert_eq!(engine.state().orchestrator.settings, OrchestratorSettings::default());
}

#[test]
fn no_agent_can_change_the_setting() {
    let fakes = Fakes::new();
    let mut engine = ready(&fakes);
    pick(&mut engine, "claude", "opus");
    let input = json!({"agent": "claude", "model": "sonnet"});

    for tool in ["set_orchestrator_model", "set_orchestrator_agent"] {
        let attempt = Attempt::board(tool, input.clone());
        fakes.agent.scripted.lock().unwrap().push(ScriptedRun::attempting("s", vec![attempt]));
        wake(&mut engine);
        let call = Command::ToolCall { actor: Actor::Orchestrator, tool: tool.into(), input: input.to_string() };
        let events = engine.dispatch(call).unwrap();
        assert!(events.iter().any(|e| matches!(e, Event::ToolAnswered { is_error: true, .. })), "{tool}");
    }

    assert_eq!(engine.state().orchestrator.settings.model(), Some("opus"));
}

#[test]
fn settings_shows_whether_each_agent_is_installed_and_signed_in_and_what_it_suggests() {
    let fakes = Fakes::new();
    fakes.agent.offer_agent("other", "Other", &["tiny"]);
    fakes.agent.set_agent_status("other", true, false);
    let engine = ready(&fakes);

    let choices = engine.agent_choices();

    let seen: Vec<_> = choices.iter().map(|c| (c.id.as_str(), c.installed, c.signed_in)).collect();
    assert_eq!(seen, [("claude", true, true), ("other", true, false)]);
    assert_eq!(choices[1].models, ["tiny"]);
}

#[test]
fn a_rejected_model_gives_an_error_naming_the_model_and_the_setting() {
    let fakes = Fakes::new();
    let mut engine = ready(&fakes);
    pick(&mut engine, "claude", "opsu");
    rejects_the_model(&fakes);

    wake(&mut engine);

    assert_eq!(
        engine.state().orchestrator.failure.as_deref(),
        Some("Claude rejected the model \"opsu\". Fix: pick another in Settings, under Orchestrator, Model, then wake it again.")
    );
}

#[test]
fn a_rejected_default_model_says_so() {
    let fakes = Fakes::new();
    let mut engine = ready(&fakes);
    rejects_the_model(&fakes);

    wake(&mut engine);

    let failure = engine.state().orchestrator.failure.clone().unwrap();
    assert!(failure.starts_with("Claude rejected its default model."), "{failure}");
}
