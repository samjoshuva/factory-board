//! The shell's side of the Orchestrator: waking it for one turn, and the agents it can run on.

use std::sync::Arc;

use factory_board_engine::{agent_choices, AgentChoice, FoundAgents, OrchestratorView};
use tauri::{AppHandle, State};

use crate::claude_runner::ClaudeRunner;
use crate::host::AppEngine;

/// Wake it for one turn.
#[tauri::command(async)]
pub fn wake_orchestrator(app: AppHandle, engine: State<AppEngine>) -> Result<OrchestratorView, String> {
    let turn = {
        let mut engine = engine.lock();
        let repo = engine.open_folder().ok_or("No Project is open. Fix: connect its folder first.")?;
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
