//! The founder's choice of the Orchestrator's agent and model. App-level: kept with the board's
//! state, never read from a project or Blueprint file, and set only by commands that are not
//! board tools, so no agent can change it. Workers keep the project file's `[agent]`.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use crate::ports::AgentRunner;
use crate::{BoardState, Effort, Engine, EngineError, Event};

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct OrchestratorSettings {
    /// The id of the agent it runs on, from the adapter's list.
    pub agent: String,
    /// The model chosen for each agent. No entry: that agent's own default.
    pub models: BTreeMap<String, String>,
    /// How hard it thinks. `None`: the agent's own default.
    pub effort: Option<Effort>,
    /// What its own turns may cost in one day (UTC). `None`: the founder chose no limit.
    pub daily_limit_usd: Option<f64>,
}

/// The daily limit until the founder sets their own. It is always there to be woken, so it does
/// not start without one.
const DAILY_LIMIT_USD: f64 = 5.0;

impl Default for OrchestratorSettings {
    fn default() -> Self {
        Self { agent: "claude".into(), models: BTreeMap::new(), effort: None, daily_limit_usd: Some(DAILY_LIMIT_USD) }
    }
}

impl OrchestratorSettings {
    /// The model the next wake asks for. `None`: the agent's default.
    pub fn model(&self) -> Option<&str> {
        self.models.get(&self.agent).map(String::as_str)
    }
}

/// One agent the Orchestrator can run on, as Settings shows it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AgentChoice {
    pub id: String,
    pub name: String,
    /// Models the adapter suggests. Any other name may be typed.
    pub models: Vec<String>,
    /// Effort levels it takes, lowest first. Empty: it has no such setting.
    pub efforts: Vec<Effort>,
    pub installed: bool,
    pub signed_in: bool,
}

/// Ask the adapter what it offers. It may be slow (it asks each agent's command), so a client
/// does not hold the engine across it.
pub fn agent_choices(runner: &dyn AgentRunner) -> Vec<AgentChoice> {
    runner
        .agents()
        .into_iter()
        .map(|a| {
            let status = runner.agent_status(&a.id);
            AgentChoice { id: a.id, name: a.name, models: a.models, efforts: a.efforts, installed: status.installed, signed_in: status.signed_in }
        })
        .collect()
}

/// What setup finds before anything else: the agents the board can run, and those it cannot yet.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FoundAgents {
    /// Whether at least one is installed and signed in, so work can run.
    pub ready: bool,
    pub agents: Vec<AgentChoice>,
    /// Names of agents on this computer that have no adapter yet.
    pub not_yet: Vec<String>,
}

/// Look for agents on this computer. As slow as [`agent_choices`], and for the same reason.
pub fn find_agents(runner: &dyn AgentRunner) -> FoundAgents {
    let agents = agent_choices(runner);
    FoundAgents { ready: agents.iter().any(|a| a.installed && a.signed_in), agents, not_yet: runner.found_without_adapter() }
}

impl Engine {
    pub fn find_agents(&self) -> FoundAgents {
        find_agents(self.ports.agent.as_ref())
    }

    pub fn agent_choices(&self) -> Vec<AgentChoice> {
        agent_choices(self.ports.agent.as_ref())
    }

    fn known_agent(&self, agent: &str) -> Result<(), EngineError> {
        if self.ports.agent.agents().iter().any(|a| a.id == agent) {
            return Ok(());
        }
        Err(EngineError::Invalid(format!("the board cannot run an agent called {agent}. Fix: pick one listed in Settings.")))
    }

    pub(crate) fn set_orchestrator_agent(&mut self, next: &mut BoardState, agent: &str) -> Result<Vec<Event>, EngineError> {
        self.known_agent(agent)?;
        next.orchestrator.settings.agent = agent.into();
        Ok(vec![Event::OrchestratorSettingsChanged])
    }

    pub(crate) fn set_orchestrator_limit(&mut self, next: &mut BoardState, usd: Option<f64>) -> Result<Vec<Event>, EngineError> {
        if usd.is_some_and(|u| u <= 0.0) {
            return Err(EngineError::Invalid("the daily limit must be more than zero. Fix: type an amount in dollars, or clear it for no limit.".into()));
        }
        next.orchestrator.settings.daily_limit_usd = usd;
        Ok(vec![Event::OrchestratorSettingsChanged])
    }

    pub(crate) fn set_orchestrator_effort(&mut self, next: &mut BoardState, effort: Option<Effort>) -> Result<Vec<Event>, EngineError> {
        next.orchestrator.settings.effort = effort;
        Ok(vec![Event::OrchestratorSettingsChanged])
    }

    pub(crate) fn set_orchestrator_model(
        &mut self,
        next: &mut BoardState,
        agent: &str,
        model: &str,
    ) -> Result<Vec<Event>, EngineError> {
        self.known_agent(agent)?;
        let model = model.trim();
        // It goes on the agent's command line, where a leading dash would read as another option.
        if model.starts_with('-') || model.contains(char::is_whitespace) {
            return Err(EngineError::Invalid(format!(
                "\"{model}\" is not a model name. Fix: type the name as the agent spells it, with no spaces."
            )));
        }
        let models = &mut next.orchestrator.settings.models;
        match model {
            "" => models.remove(agent),
            _ => models.insert(agent.into(), model.into()),
        };
        Ok(vec![Event::OrchestratorSettingsChanged])
    }
}
