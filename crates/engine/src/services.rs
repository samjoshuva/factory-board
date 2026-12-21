//! What a Project needs running on this machine before its commands can work, such as a database.
//!
//! `[[services]]` in the project file says how to tell a service is up (`ready`) and how to start
//! it (`start`). The board checks each one before a build and before Proving, and starts what is
//! down. Services are shared by every Card and left running. One that will not come up is the
//! environment's failure, never the work's.

use crate::config::ProjectConfig;
use crate::ports::{CommandEnv, Worktrees};
use crate::runs::service_env;

/// Make sure every service of the project is up, in the order listed. `repo` is the Project's own
/// folder, so a service is the same one whichever Card asked for it. `Err` says which is down, why
/// and the fix.
pub(crate) fn bring_up(worktrees: &dyn Worktrees, config: &ProjectConfig, repo: &str) -> Result<(), String> {
    let env: CommandEnv = service_env(config);
    for service in &config.services {
        worktrees.ensure_service(repo, service, &env).map_err(|e| {
            format!("The service \"{}\" this project needs is not running and could not be started: {e}", service.name)
        })?;
    }
    Ok(())
}

/// What a Worker is told about them, so that it does not start its own copy where Proving will not look.
pub(crate) fn brief(config: &ProjectConfig) -> Option<String> {
    if config.services.is_empty() || config.sandbox.agent.is_some() {
        return None;
    }
    let list: Vec<String> = config.services.iter().map(|s| format!("{} (checked with `{}`)", s.name, s.ready)).collect();
    Some(format!(
        "The board has started what this project needs to run, and the Checks use the same: {}. Use these; do not start your own copy or stop them.",
        list.join(", ")
    ))
}

/// Whether a command's output says that something it connects to is not there.
pub(crate) fn says_unreachable(output: &str) -> bool {
    let text = output.to_lowercase();
    ["econnrefused", "connection refused", "could not connect to server", "can't reach database server"]
        .iter()
        .any(|sign| text.contains(sign))
}

/// What to tell the founder when a command could not reach a service.
pub(crate) fn unreachable_fix(config: &ProjectConfig) -> String {
    if config.services.is_empty() {
        "Fix: add a [[services]] entry to the Codebase file with `name`, `ready` and `start`, so the board starts it.".into()
    } else {
        let names: Vec<&str> = config.services.iter().map(|s| s.name.as_str()).collect();
        format!(
            "The board checked {} first, so either it listens somewhere else or another service is missing from [[services]] in the Codebase file. Fix: correct the address or add the service.",
            names.join(", ")
        )
    }
}
