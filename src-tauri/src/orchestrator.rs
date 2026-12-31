//! The shell's side of the Orchestrator: how it is, and the agents it can run on.

use std::sync::Arc;

use factory_board_engine::{agent_choices, AgentChoice, FoundAgents, OrchestratorView};
use tauri::State;

use crate::claude_runner::ClaudeRunner;
use crate::host::AppEngine;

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
