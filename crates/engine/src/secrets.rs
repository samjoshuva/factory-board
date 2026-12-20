//! Secrets a delivery command needs (`secrets = ["NAME"]` on a deliver phase). The Blueprint only
//! names them. The value lives in the operating system's keychain behind the `SecretStore` port,
//! and reaches one place: the environment of the approved delivery command the board runs. It is
//! never in the Blueprint file, the saved board state, an event, the timeline or an agent run, and
//! any output of a command that echoes it is redacted before it is recorded.

use serde::{Deserialize, Serialize};

use crate::blueprint::StepType;
use crate::{Engine, EngineError, Event};

/// A secret's value in flight. Its `Debug` hides it, so a logged command or event cannot leak it.
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(transparent)]
pub struct Secret(pub String);

impl std::fmt::Debug for Secret {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Secret(..)")
    }
}

/// One secret a Blueprint names, and whether a person has stored it. Never carries the value.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SecretStatus {
    pub name: String,
    pub stored: bool,
    /// Where it is used: each Blueprint and phase that names it.
    pub used_by: Vec<String>,
}

/// An environment variable name: letters, digits and underscores, not starting with a digit.
pub(crate) fn valid_name(name: &str) -> bool {
    let mut chars = name.chars();
    matches!(chars.next(), Some(c) if c.is_ascii_alphabetic() || c == '_') && chars.all(|c| c.is_ascii_alphanumeric() || c == '_')
}

/// `text` with every secret value replaced by its name.
pub(crate) fn redact(text: &str, secrets: &[(String, String)]) -> String {
    let mut out = text.to_string();
    for (name, value) in secrets.iter().filter(|(_, v)| !v.is_empty()) {
        out = out.replace(value.as_str(), &format!("[secret {name}]"));
    }
    out
}

impl Engine {
    /// The secrets the repo's Blueprints name and whether each is stored. Empty when the file
    /// cannot be read.
    pub fn secrets(&self, repo: &str) -> Vec<SecretStatus> {
        let Ok(file) = self.project_blueprints(repo) else { return vec![] };
        let mut out: Vec<SecretStatus> = vec![];
        for (blueprint, flow) in &file.blueprints {
            for phase in flow.phases.iter().filter(|p| p.step == StepType::Deliver) {
                for name in &phase.secrets {
                    let used = format!("{blueprint} / {}", phase.name);
                    match out.iter_mut().find(|s| &s.name == name) {
                        Some(s) => s.used_by.push(used),
                        None => {
                            let stored = matches!(self.ports.secrets.get(name), Ok(Some(_)));
                            out.push(SecretStatus { name: name.clone(), stored, used_by: vec![used] });
                        }
                    }
                }
            }
        }
        out
    }

    fn named_by_blueprint(&self, repo: &str, name: &str) -> Result<(), EngineError> {
        if self.secrets(repo).iter().any(|s| s.name == name) {
            Ok(())
        } else {
            Err(EngineError::Invalid(format!(
                "no Blueprint of this project names a secret \"{name}\". Fix: add secrets = [\"{name}\"] to a deliver phase."
            )))
        }
    }

    pub(crate) fn set_secret(&self, repo: &str, name: &str, value: &Secret) -> Result<Vec<Event>, EngineError> {
        self.named_by_blueprint(repo, name)?;
        if value.0.trim().is_empty() {
            return Err(EngineError::Invalid(format!("the secret \"{name}\" is empty. Fix: enter its value.")));
        }
        self.ports.secrets.set(name, &value.0)?;
        Ok(vec![Event::SecretStored { name: name.to_string() }])
    }

    pub(crate) fn remove_secret(&self, repo: &str, name: &str) -> Result<Vec<Event>, EngineError> {
        self.named_by_blueprint(repo, name)?;
        self.ports.secrets.remove(name)?;
        Ok(vec![Event::SecretRemoved { name: name.to_string() }])
    }

    /// The (name, value) of each secret a delivery phase names, or why one cannot be had.
    pub(crate) fn delivery_secrets(&self, phase_name: &str, names: &[String]) -> Result<Vec<(String, String)>, String> {
        let mut found = vec![];
        let mut missing = vec![];
        for name in names {
            match self.ports.secrets.get(name) {
                Ok(Some(value)) => found.push((name.clone(), value)),
                Ok(None) => missing.push(name.clone()),
                Err(e) => return Err(format!("phase \"{phase_name}\" could not read its secret \"{name}\": {e}")),
            }
        }
        if missing.is_empty() {
            Ok(found)
        } else {
            Err(format!(
                "phase \"{phase_name}\" needs secrets that are not stored: {}. Fix: enter them (the delivery asks for them), then deliver again.",
                missing.join(", ")
            ))
        }
    }
}
