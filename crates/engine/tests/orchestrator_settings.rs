//! The Orchestrator's agent and model, set in Settings, through the engine interface.

use factory_board_engine::fakes::{Attempt, Fakes, ScriptedRun};
use factory_board_engine::ports::{AgentMessage, RunOutcome};
use factory_board_engine::{Actor, Command, Effort, Engine, Event, OrchestratorSettings};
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

    let turn = engine.start_turn("/repo").unwrap();
    pick(&mut engine, "claude", "sonnet");
    let report = turn.execute(&mut |_| {}, &mut |_| vec![]);
    engine.finish_job_alone(&turn, report).unwrap();
    wake(&mut engine);

    assert_eq!(models_run(&fakes), ["opus", "sonnet"].map(|m| Some(m.to_string())));
}

#[test]
fn the_chosen_effort_is_used_from_the_next_wake_and_can_go_back_to_the_default() {
    let fakes = Fakes::new();
    let mut engine = ready(&fakes);
    for effort in [None, Some(Effort::Max), None] {
        engine.dispatch(Command::SetOrchestratorEffort { effort }).unwrap();
        wake(&mut engine);
    }
    let asked: Vec<_> = fakes.agent.requests.lock().unwrap().iter().map(|r| r.effort).collect();
    assert_eq!(asked, [None, Some(Effort::Max), None]);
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

    for tool in ["set_orchestrator_effort", "set_orchestrator_model", "set_orchestrator_agent"] {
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
fn setup_finds_the_agents_on_this_computer_and_says_whether_one_can_work() {
    let fakes = Fakes::new();
    fakes.agent.find_without_adapter("OpenCode");
    let engine = ready(&fakes);
    let found = engine.find_agents();
    assert!(found.ready);
    assert_eq!(found.not_yet, ["OpenCode"]);

    // An agent with no adapter does no work, so it never makes the computer ready.
    for (installed, signed_in) in [(false, false), (true, false)] {
        fakes.agent.set_agent_status("claude", installed, signed_in);
        assert!(!engine.find_agents().ready, "{installed} {signed_in}");
    }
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

// ---- Status, its own spend and the daily limit ----

use factory_board_engine::StatusKind as Status;

const DAY: u64 = 86_400;

fn turn_costing(fakes: &Fakes, usd: f64) {
    // It reads the board once, so the turn counts as having worked.
    let attempt = Attempt::board("read_board", json!({}));
    let mut run = ScriptedRun::attempting("s", vec![attempt]);
    run.messages.push(AgentMessage::Usage { cost_usd: usd, turns: 1 });
    fakes.agent.scripted.lock().unwrap().push(run);
}

fn limit(engine: &mut Engine, usd: Option<f64>) {
    let cents = usd.map(|u| (u * 100.0).round() as u64);
    engine.dispatch(Command::SetOrchestratorLimit { cents }).unwrap();
}

#[test]
fn status_is_waiting_when_on_and_idle_and_stopped_when_off() {
    let fakes = Fakes::new();
    let mut engine = ready(&fakes);
    assert_eq!(engine.orchestrator_status().state, Status::Waiting);

    engine.dispatch(Command::SetOrchestrator { repo: "/repo".into(), enabled: false }).unwrap();

    let status = engine.orchestrator_status();
    assert_eq!(status.state, Status::Stopped);
    assert_eq!(status.reason.as_deref(), Some("It is switched off."));
}

#[test]
fn status_is_working_during_a_turn() {
    let fakes = Fakes::new();
    let mut engine = ready(&fakes);

    let turn = engine.start_turn("/repo").unwrap();
    assert_eq!(engine.orchestrator_status().state, Status::Working);
    let report = turn.execute(&mut |_| {}, &mut |_| vec![]);
    engine.finish_job_alone(&turn, report).unwrap();
    assert_ne!(engine.orchestrator_status().state, Status::Working);
}

#[test]
fn a_failed_turn_stops_it_with_the_reason() {
    let fakes = Fakes::new();
    let mut engine = ready(&fakes);
    rejects_the_model(&fakes);
    wake(&mut engine);

    let status = engine.orchestrator_status();
    assert_eq!(status.state, Status::Stopped);
    assert!(status.reason.unwrap().contains("rejected its default model"));
}

#[test]
fn its_spend_is_counted_apart_from_worker_spend() {
    let fakes = Fakes::new();
    let mut engine = ready(&fakes);
    turn_costing(&fakes, 0.25);
    wake(&mut engine);
    turn_costing(&fakes, 0.5);
    wake(&mut engine);

    let status = engine.orchestrator_status();
    assert_eq!(status.spend_today_usd, 0.75);
    assert_eq!(status.spend_total_usd, 0.75);
    assert!(engine.state().runs.values().all(|r| r.cost_usd == 0.0));
}

#[test]
fn reaching_the_daily_limit_stops_it_and_says_so() {
    let fakes = Fakes::new();
    let mut engine = ready(&fakes);
    limit(&mut engine, Some(1.0));
    turn_costing(&fakes, 1.5);

    let events = engine.dispatch(Command::WakeOrchestrator { repo: "/repo".into() }).unwrap();
    assert!(events.iter().any(|e| matches!(e, Event::OrchestratorLimitReached { .. })));

    let status = engine.orchestrator_status();
    assert_eq!(status.state, Status::Stopped);
    assert!(status.reason.as_deref().unwrap().contains("daily limit of $1.00"), "{status:?}");
    let runs_before = fakes.agent.requests.lock().unwrap().len();
    let err = engine.dispatch(Command::WakeOrchestrator { repo: "/repo".into() }).unwrap_err();
    assert!(err.to_string().contains("daily limit"), "{err}");
    assert_eq!(fakes.agent.requests.lock().unwrap().len(), runs_before);
}

#[test]
fn a_turn_may_spend_only_what_is_left_of_the_limit() {
    let fakes = Fakes::new();
    let mut engine = ready(&fakes);
    limit(&mut engine, Some(1.0));
    turn_costing(&fakes, 0.4);
    wake(&mut engine);
    wake(&mut engine);

    let budgets: Vec<_> = fakes.agent.requests.lock().unwrap().iter().map(|r| r.max_budget_usd).collect();
    assert_eq!(budgets, [Some(1.0), Some(0.6)]);
}

#[test]
fn it_runs_again_the_next_day_and_a_new_limit_applies_at_once() {
    let fakes = Fakes::new();
    let mut engine = ready(&fakes);
    limit(&mut engine, Some(1.0));
    turn_costing(&fakes, 1.0);
    wake(&mut engine);
    assert_eq!(engine.orchestrator_status().state, Status::Stopped);

    // Raising the limit clears it.
    limit(&mut engine, Some(2.0));
    assert_eq!(engine.orchestrator_status().state, Status::Waiting);
    limit(&mut engine, Some(1.0));
    assert_eq!(engine.orchestrator_status().state, Status::Stopped);

    // The next day, after a restart, nothing needs resetting.
    let mut engine = Engine::new(fakes.ports(100 + DAY)).unwrap();
    let status = engine.orchestrator_status();
    assert_eq!((status.state, status.spend_today_usd, status.spend_total_usd), (Status::Waiting, 0.0, 1.0));
    wake(&mut engine);
    assert_eq!(fakes.agent.requests.lock().unwrap().len(), 2);
}

#[test]
fn a_bad_limit_is_refused_and_no_agent_can_set_it() {
    let fakes = Fakes::new();
    let mut engine = ready(&fakes);
    assert!(engine.dispatch(Command::SetOrchestratorLimit { cents: Some(0) }).is_err());
    limit(&mut engine, None);
    assert_eq!(engine.state().orchestrator.settings.daily_limit_usd, None);

    let call = Command::ToolCall { actor: Actor::Orchestrator, tool: "set_orchestrator_limit".into(), input: "{}".into() };
    let events = engine.dispatch(call).unwrap();
    assert!(events.iter().any(|e| matches!(e, Event::ToolAnswered { is_error: true, .. })));
}

#[test]
fn a_project_file_it_cannot_read_is_said_on_the_board_until_it_can() {
    let fakes = Fakes::new();
    let good = "[repo]\nbase_branch = \"main\"\n";
    fakes.repo.put("factory.toml", good);
    let mut engine = Engine::new(fakes.ports(100)).unwrap();
    engine.dispatch(Command::SetOrchestrator { repo: "/repo".into(), enabled: true }).unwrap();

    fakes.repo.put("factory.toml", "not a project file");
    engine.dispatch(Command::CheckBoard).unwrap();
    let status = engine.orchestrator_status();
    assert_eq!(status.state, factory_board_engine::StatusKind::Stopped);
    assert!(status.reason.unwrap().contains("cannot read the project file"));

    fakes.repo.put("factory.toml", good);
    engine.dispatch(Command::CheckBoard).unwrap();
    assert_eq!(engine.orchestrator_status().reason, None);
}
