//! In-memory fakes for every adapter. Scriptable where tests need it.

use std::collections::BTreeMap;
use std::sync::{Arc, Mutex};

use crate::ports::{AgentRunner, Clock, GitHub, ProofFolder, RunOutcome, RunRequest, Store};
use crate::{BoardState, CardId, EngineError, Ports};

/// Completes cleanly unless outcomes are scripted.
#[derive(Default)]
pub struct FakeAgentRunner {
    pub scripted: Mutex<Vec<RunOutcome>>,
    pub requests: Mutex<Vec<RunRequest>>,
}
impl AgentRunner for FakeAgentRunner {
    fn run(&self, request: &RunRequest) -> Result<RunOutcome, EngineError> {
        self.requests.lock().unwrap().push(request.clone());
        let mut s = self.scripted.lock().unwrap();
        Ok(if s.is_empty() { RunOutcome::Completed } else { s.remove(0) })
    }
}

/// Hands out issue numbers from 1.
#[derive(Default)]
pub struct FakeGitHub {
    pub issues: Mutex<Vec<String>>,
}
impl GitHub for FakeGitHub {
    fn create_issue(&self, title: &str) -> Result<CardId, EngineError> {
        let mut issues = self.issues.lock().unwrap();
        issues.push(title.to_string());
        Ok(issues.len() as CardId)
    }
}

#[derive(Default)]
pub struct InMemoryStore {
    pub saved: Mutex<BoardState>,
}
impl Store for InMemoryStore {
    fn load(&self) -> Result<BoardState, EngineError> {
        Ok(self.saved.lock().unwrap().clone())
    }
    fn save(&self, state: &BoardState) -> Result<(), EngineError> {
        *self.saved.lock().unwrap() = state.clone();
        Ok(())
    }
}

pub struct FixedClock(pub u64);
impl Clock for FixedClock {
    fn now_unix(&self) -> u64 {
        self.0
    }
}

#[derive(Default)]
pub struct InMemoryProofFolder {
    files: Mutex<BTreeMap<CardId, BTreeMap<String, Vec<u8>>>>,
}
impl ProofFolder for InMemoryProofFolder {
    fn write(&self, card: CardId, name: &str, bytes: &[u8]) -> Result<(), EngineError> {
        self.files.lock().unwrap().entry(card).or_default().insert(name.into(), bytes.to_vec());
        Ok(())
    }
    fn list(&self, card: CardId) -> Result<Vec<String>, EngineError> {
        Ok(self
            .files
            .lock()
            .unwrap()
            .get(&card)
            .map(|m| m.keys().cloned().collect())
            .unwrap_or_default())
    }
}

/// All fakes wired together; keep the concrete handles to script or inspect them.
pub struct Fakes {
    pub agent: Arc<FakeAgentRunner>,
    pub github: Arc<FakeGitHub>,
    pub store: Arc<InMemoryStore>,
    pub proof: Arc<InMemoryProofFolder>,
}

impl Fakes {
    pub fn new() -> Self {
        Self {
            agent: Arc::default(),
            github: Arc::default(),
            store: Arc::default(),
            proof: Arc::default(),
        }
    }

    pub fn ports(&self, now: u64) -> Ports {
        Ports {
            agent: self.agent.clone(),
            github: self.github.clone(),
            store: self.store.clone(),
            clock: Arc::new(FixedClock(now)),
            proof: self.proof.clone(),
        }
    }
}

impl Default for Fakes {
    fn default() -> Self {
        Self::new()
    }
}
