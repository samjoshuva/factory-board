//! The commands a Blueprint delivers with (`deliver = { commands = [...] }`). The board runs them
//! in the card's worktree, and only once a person has approved the exact text: a new or changed
//! command is not approved, whatever the file says. Approval is by Blueprint name and the command
//! (an imported or renamed Blueprint starts unapproved), never by anything an agent can write, and
//! an agent never delivers.
//!
//! They run when the person delivers (the move to Done); a failure keeps the card where it was and
//! the reason is on its timeline.

use serde::{Deserialize, Serialize};

use crate::placement::Stage;
use crate::secrets::redact;
use crate::runs::{database_name, delivery_env, expand};
use crate::blueprint::{Blueprint, DELIVERY};
use crate::{BoardState, CardId, Engine, EngineError, Event, TimelineKind};

/// A person's approval of one command.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CommandApproval {
    /// The Blueprint it belongs to. A board saved before approvals named their Blueprint
    /// loads these as empty, which matches no Blueprint: they apply to none until a person approves
    /// again (the safer of the two ways to read an old approval).
    #[serde(default)]
    #[serde(alias = "workflow")]
    pub blueprint: String,
    /// Always "Delivery"; a board saved before steps names a phase here, which matches nothing.
    pub phase: String,
    pub command: String,
    pub at: u64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CommandToApprove {
    /// The exact text, as it will run.
    pub command: String,
    pub approved: bool,
}

/// The commands one Blueprint asks to run, and which a person has approved.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PhaseCommands {
    #[serde(alias = "workflow")]
    pub blueprint: String,
    pub phase: String,
    pub commands: Vec<CommandToApprove>,
}

impl BoardState {
    fn command_approved(&self, blueprint: &str, phase: &str, command: &str) -> bool {
        !blueprint.is_empty() && self.command_approvals.iter().any(|a| a.blueprint == blueprint && a.phase == phase && a.command == command)
    }

    pub(crate) fn unapproved_commands(&self, name: &str, blueprint: &Blueprint) -> Vec<String> {
        let all = blueprint.delivery_commands().map(|d| d.commands.as_slice()).unwrap_or_default();
        all.iter().filter(|c| !self.command_approved(name, DELIVERY, c)).cloned().collect()
    }
}

fn not_approved(unapproved: &[String]) -> String {
    let list: Vec<String> = unapproved.iter().map(|c| format!("`{c}`")).collect();
    format!(
        "the delivery has commands a person has not approved: {}. Fix: read them in the project's Blueprint view and approve them. A changed command needs approving again.",
        list.join(", ")
    )
}

impl Engine {
    /// The commands the repo's blueprint file asks to run, with what is approved. Empty when the
    /// file cannot be read.
    pub fn command_approvals(&self, repo: &str) -> Vec<PhaseCommands> {
        self.project_blueprints(repo).map(|file| self.phase_commands_of(&file)).unwrap_or_default()
    }

    /// The same for a file that may not be saved yet.
    pub(crate) fn phase_commands_of(&self, file: &crate::blueprint::BlueprintFile) -> Vec<PhaseCommands> {
        let mut out = vec![];
        for (name, blueprint) in &file.blueprints {
            let Some(own) = blueprint.delivery_commands() else { continue };
            let approved = |c: &str| self.state().command_approved(name, DELIVERY, c);
            out.push(PhaseCommands {
                blueprint: name.clone(),
                phase: DELIVERY.into(),
                commands: own.commands.iter().map(|c| CommandToApprove { command: c.clone(), approved: approved(c) }).collect(),
            });
        }
        out
    }

    pub(crate) fn approve_commands(
        &self,
        next: &mut BoardState,
        repo: &str,
        blueprint: &str,
        phase: &str,
        commands: &[String],
    ) -> Result<Vec<Event>, EngineError> {
        let file = self.project_blueprints(repo)?;
        let current = phase == DELIVERY
            && file.blueprints.get(blueprint).and_then(|w| w.delivery_commands()).is_some_and(|d| d.commands == commands);
        if commands.is_empty() || !current {
            return Err(EngineError::Invalid(format!(
                "the delivery commands of Blueprint \"{blueprint}\" are not what you were shown: blueprint.toml changed. Fix: reload and read them again."
            )));
        }
        let at = self.ports.clock.now_unix();
        for command in commands {
            if !next.command_approved(blueprint, phase, command) {
                next.command_approvals.push(CommandApproval {
                    blueprint: blueprint.to_string(),
                    phase: phase.to_string(),
                    command: command.clone(),
                    at,
                });
            }
        }
        Ok(vec![Event::CommandsApproved { blueprint: blueprint.to_string(), phase: phase.to_string(), commands: commands.to_vec() }])
    }

    /// Run the delivery commands of the card's Blueprint because a person is delivering it. Returns
    /// why the delivery cannot go ahead, or None when every command passed (or there are none).
    pub(crate) fn run_delivery_commands(&self, next: &mut BoardState, card: CardId) -> Option<String> {
        let c = next.cards.iter().find(|c| c.id == card)?;
        if next.stage_of(c) != Stage::Review {
            return None;
        }
        let flow = next.flow_of(c)?.clone();
        let own = flow.delivery_commands()?;
        let unapproved_gates = crate::merge::unapproved_gated_paths(next, card);
        if !unapproved_gates.is_empty() {
            return Some(crate::merge::gated_delivery_refusal(&unapproved_gates));
        }
        let flow_name = next.placements.get(&card).map(|p| p.blueprint.clone()).unwrap_or_default();
        let unapproved = next.unapproved_commands(&flow_name, &flow);
        if !unapproved.is_empty() {
            return Some(not_approved(&unapproved));
        }
        let Some(worktree) = next.runs.get(&card).and_then(|r| r.worktree.clone()) else {
            return Some("this card has no worktree to run the delivery commands in.".into());
        };
        let secrets = match self.delivery_secrets(&own.secrets) {
            Ok(s) => s,
            Err(why) => return Some(why),
        };
        // The project file adds `allowed_env`; with no project connected only the base names pass.
        let config = next.project.as_ref().and_then(|p| self.project_config(&p.folder).ok());
        let limits = config.as_ref().map(|c| c.limits.clone()).unwrap_or_default();
        let allowed = config.map(|c| c.agent.allowed_env).unwrap_or_default();
        let mut env = delivery_env(&allowed, card, &database_name(card));
        env.vars.extend(secrets.iter().cloned());
        env.time_limit = Some(limits.command_time());
        for raw in &own.commands {
            let command = expand(raw, card, &database_name(card));
            let (ok, output) = match self.ports.worktrees.run_check(&worktree, &command, &env) {
                Ok(o) => (o.success, redact(&o.output, &secrets)),
                Err(e @ crate::EngineError::TimedOut(_)) => (false, redact(&e.to_string(), &secrets)),
                Err(e) => (false, redact(&format!("The command could not be started: {e}"), &secrets)),
            };
            if !ok {
                let last: Vec<&str> = output.lines().filter(|l| !l.trim().is_empty()).collect();
                let last = last[last.len().saturating_sub(5)..].join(" | ");
                let why = format!("Delivery command `{raw}` failed, so nothing was delivered. Last output: {last}");
                self.record(next, card, TimelineKind::CheckFinished, why.clone());
                return Some(why);
            }
            self.record(next, card, TimelineKind::CheckFinished, format!("Delivery command `{raw}` passed"));
        }
        None
    }
}
