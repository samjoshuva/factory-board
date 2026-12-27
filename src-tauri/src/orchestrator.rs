//! The shell's side of the Orchestrator: the switch, and waking it for one turn.

use std::sync::Arc;

use factory_board_engine::{agent_choices, AgentChoice, Command, FoundAgents, OrchestratorView, ORCHESTRATOR_RUN};
use tauri::{AppHandle, State};

use crate::claude_runner::ClaudeRunner;
use crate::host::AppEngine;

/// Turn the Orchestrator on or off (`repo` is the local checkout). On wakes it once; off stops it.
#[tauri::command(async)]
pub fn set_orchestrator(
    app: AppHandle,
    engine: State<AppEngine>,
    runner: State<Arc<ClaudeRunner>>,
    repo: String,
    enabled: bool,
) -> Result<OrchestratorView, String> {
    engine.lock().dispatch(Command::SetOrchestrator { repo: repo.clone(), enabled }).map_err(|e| e.to_string())?;
    if enabled {
        // A turn already running carries on; there is never a second one.
        let turn = engine.lock().start_turn(&repo);
        if let Ok(turn) = turn {
            crate::jobs::spawn(app, turn);
        }
    } else {
        runner.stop(ORCHESTRATOR_RUN);
    }
    Ok(engine.lock().orchestrator_view())
}

/// Wake it for one turn.
#[tauri::command(async)]
pub fn wake_orchestrator(app: AppHandle, engine: State<AppEngine>) -> Result<OrchestratorView, String> {
    let turn = {
        let mut engine = engine.lock();
        let repo = engine.state().orchestrator.repo.clone().ok_or("The Orchestrator is off. Fix: turn it on first.")?;
        engine.start_turn(&repo).map_err(|e| e.to_string())?
    };
    crate::jobs::spawn(app, turn);
    Ok(engine.lock().orchestrator_view())
}

#[tauri::command(async)]
pub fn orchestrator_status(engine: State<AppEngine>) -> OrchestratorView {
    engine.lock().orchestrator_view()
}

/// The agents the Orchestrator can run on, the models each suggests, and whether each is
/// installed and signed in. Asks each agent's command, so it never holds the engine.
#[tauri::command(async)]
pub fn orchestrator_agents(runner: State<Arc<ClaudeRunner>>) -> Vec<AgentChoice> {
    agent_choices(runner.inner().as_ref())
}

/// What setup looks for first: the agents on this computer, and whether one can work.
#[tauri::command(async)]
pub fn find_agents(runner: State<Arc<ClaudeRunner>>) -> FoundAgents {
    factory_board_engine::find_agents(runner.inner().as_ref())
}
