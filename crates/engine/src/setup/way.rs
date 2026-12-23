//! How a Project works, read from its files for a person: the phases, what "done" means, what the
//! board does on its own and what it may reach. Every sentence here comes from a setting, so it
//! holds whoever wrote the file.

use serde::{Deserialize, Serialize};

use crate::config::{self, AgentSandbox, Check, ProjectConfig};
use crate::ports::RepoFiles;
use crate::blueprint;
use crate::{skills, Engine, PhaseCommands, BlueprintOutline};

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct WayOfWorking {
    pub outline: BlueprintOutline,
    /// Whether the Project has a `blueprint.toml` or `factory.toml` of its own.
    pub set_up: bool,
    /// The branch work starts from; none for a folder without Git.
    pub base_branch: Option<String>,
    /// Commands run once in each Card's copy.
    pub prepare: Vec<String>,
    /// What "done" means: the project's checks, in order.
    pub checks: Vec<Check>,
    /// What it does without asking, and where it stops by itself.
    pub alone: Vec<String>,
    /// What agents and commands may use beyond the Card's own folder.
    pub reach: Vec<String>,
    /// Commands the Blueprints deliver with, with what a person has approved.
    pub commands: Vec<PhaseCommands>,
}

pub(super) fn read(engine: &Engine, files: &dyn RepoFiles, repo: &str) -> WayOfWorking {
    let own = files.read(repo, blueprint::BLUEPRINT_FILE).ok().flatten();
    let found = config::find(files, repo).ok().flatten();
    let settings = found.as_ref().map(|f| f.text.clone());
    let text = own.as_deref().unwrap_or(blueprint::DEFAULT_BLUEPRINT);
    let mut outline = engine.blueprint_outline_of(text);
    outline.on_disk = own.is_some();
    for s in outline.blueprints.iter_mut().flat_map(|w| &mut w.steps) {
        s.problems.extend(skills::blockers(files, repo, &s.step.skills));
    }
    let mut out = WayOfWorking { set_up: own.is_some() || settings.is_some(), outline, ..Default::default() };
    if let Ok((file, _)) = blueprint::read(text) {
        out.commands = engine.phase_commands_of(&file);
        for w in file.blueprints.values() {
            for step in w.steps.iter().filter(|s| !s.tools.is_empty()) {
                out.reach.push(format!("{} may use these connected tools: {}.", step.name, step.tools.join(", ")));
            }
            if let Some(own) = w.delivery_commands().filter(|d| !d.secrets.is_empty()) {
                out.reach.push(format!("The delivery needs these secrets, which you enter: {}.", own.secrets.join(", ")));
            }
        }
    }
    let settings = settings.map(|t| config::parse(&t)).transpose().unwrap_or_else(|p| {
        out.outline.problems.push(config::describe(&p));
        None
    });
    if let Some(c) = settings {
        out.base_branch = Some(c.repo.base_branch.clone());
        out.alone = alone(&c);
        out.reach.extend(reach(&c));
        out.prepare = c.worktree.setup;
        out.checks = c.checks;
    }
    out
}

fn alone(c: &ProjectConfig) -> Vec<String> {
    let mut out = vec![];
    if c.autopilot.build_ready_issues {
        out.push(format!(
            "Builds an issue or Task labelled {} that has acceptance criteria, with no plan for you to approve.",
            c.autopilot.ready_label()
        ));
    }
    if c.autopilot.open_pull_request {
        out.push("Opens the draft pull request once the checks pass.".into());
    }
    if c.autopilot.merge_when_proved {
        out.push("Merges what is fully proved, reviewed and clear, without waiting for you.".into());
    }
    if c.limits.concurrency > 1 {
        out.push(format!("Works on up to {} cards at the same time.", c.limits.concurrency));
    }
    out.push(match c.limits.retries {
        0 => "Stops and asks you as soon as a check fails.".into(),
        1 => "Tries once more after a failed check, then stops and asks you.".into(),
        n => format!("Tries again up to {n} times after a failed check, then stops and asks you."),
    });
    if let Some(cost) = c.limits.cost_usd_per_card {
        out.push(format!("Stops a card that has cost ${cost:.2}."));
    }
    out
}

fn reach(c: &ProjectConfig) -> Vec<String> {
    let mut out = vec![];
    let mut list = |what: &str, items: &[String]| {
        if !items.is_empty() {
            out.push(format!("{what}: {}.", items.join(", ")));
        }
    };
    list("Agents may reach these sites without asking", &c.gates.outward_allow);
    let sandboxed = c.sandbox.agent.is_some();
    if sandboxed {
        list("Commands may reach", &c.sandbox.domains);
        list("Commands may write to", &c.sandbox.write);
        list("Commands may connect to", &c.sandbox.unix_sockets);
        list("These commands run outside the sandbox", &c.sandbox.unsandboxed);
    }
    let services: Vec<String> = c.services.iter().map(|s| format!("{} (`{}`)", s.name, s.start)).collect();
    let outside = if sandboxed { ", outside the sandbox" } else { "" };
    list(&format!("The board starts these on this machine when they are down{outside}"), &services);
    let env: Vec<String> = c.agent.allowed_env.iter().filter(|n| !matches!(n.as_str(), "PATH" | "HOME")).cloned().collect();
    list("Agents and commands can read these environment variables", &env);
    if c.agent.api_key_switch {
        out.push("Agents use an API key instead of your Claude sign-in.".into());
    }
    out.push(match c.sandbox.agent {
        Some(AgentSandbox::Docker) => "Agents do their writing inside a Docker sandbox.".into(),
        None => "Agents and commands run directly on this machine, with your own access.".into(),
    });
    out
}
