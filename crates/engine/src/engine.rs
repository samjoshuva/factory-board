use std::sync::Arc;

use crate::config::{self, ProjectConfig};
use crate::connect;
use crate::ports::{AgentRunner, Clock, GitHub, ProofFolder, RepoFiles, Store};
use crate::{BoardState, Card, Command, EngineError, Event, MorningReview, Phase, Status};

/// The injected adapters.
#[derive(Clone)]
pub struct Ports {
    pub agent: Arc<dyn AgentRunner>,
    pub github: Arc<dyn GitHub>,
    pub store: Arc<dyn Store>,
    pub clock: Arc<dyn Clock>,
    pub proof: Arc<dyn ProofFolder>,
    pub repo: Arc<dyn RepoFiles>,
}

pub struct Engine {
    ports: Ports,
    state: BoardState,
}

impl Engine {
    /// Build an engine, loading saved state from the store.
    pub fn new(ports: Ports) -> Result<Self, EngineError> {
        let state = ports.store.load()?;
        Ok(Self { ports, state })
    }

    pub fn state(&self) -> &BoardState {
        &self.state
    }

    /// Load and validate a repo's project file. Problems name their line and the fix.
    pub fn project_config(&self, repo: &str) -> Result<ProjectConfig, EngineError> {
        let text = self.ports.repo.read(repo, config::CONFIG_FILE)?.ok_or_else(|| {
            EngineError::Invalid(format!(
                "{} is missing from this repo. Fix: run the connect wizard to draft one, or create it by hand.",
                config::CONFIG_FILE
            ))
        })?;
        config::parse(&text).map_err(|p| EngineError::Invalid(config::describe(&p)))
    }

    /// The Morning review queue, derived from the board. Status wins over phase.
    pub fn morning_review(&self) -> MorningReview {
        let mut review = MorningReview::default();
        for card in &self.state.cards {
            let group = match (card.status, card.phase) {
                (Status::NeedsYou, _) => &mut review.needs_you,
                (Status::Failed, _) => &mut review.failed,
                (Status::Running, _) => &mut review.running,
                (Status::Idle, Phase::Inbox) => &mut review.inbox_ideas,
                (Status::Idle, Phase::Ready) => &mut review.ready,
                _ => continue,
            };
            group.push(card.clone());
        }
        review
    }

    /// The single entry point: apply a command, persist, return the events it caused.
    /// On error the state is unchanged.
    pub fn dispatch(&mut self, command: Command) -> Result<Vec<Event>, EngineError> {
        let mut next = self.state.clone();
        let events = self.apply(&mut next, command)?;
        self.ports.store.save(&next)?;
        self.state = next;
        Ok(events)
    }

    fn apply(&self, next: &mut BoardState, command: Command) -> Result<Vec<Event>, EngineError> {
        match command {
            Command::ProposeConfig { repo } => {
                let draft = connect::draft(self.ports.repo.as_ref(), &repo)?;
                next.pending_configs.retain(|d| d.repo != repo);
                next.pending_configs.push(draft.clone());
                Ok(vec![Event::ConfigProposed { draft }])
            }
            Command::ApproveConfig { repo } => {
                let Some(at) = next.pending_configs.iter().position(|d| d.repo == repo) else {
                    return Err(EngineError::Invalid(
                        "there is no draft for this repo. Fix: propose one first.".into(),
                    ));
                };
                let draft = next.pending_configs.remove(at);
                config::parse(&draft.text).map_err(|p| EngineError::Invalid(config::describe(&p)))?;
                self.ports.repo.write(&repo, config::CONFIG_FILE, &draft.text)?;
                Ok(vec![Event::ConfigApproved { repo, path: config::CONFIG_FILE.into() }])
            }
            Command::CaptureIdea { title } => {
                let title = title.trim().to_string();
                if title.is_empty() {
                    return Err(EngineError::Invalid("an idea needs a title".into()));
                }
                let id = self.ports.github.create_issue(&title)?;
                let card = Card {
                    id,
                    title,
                    phase: Phase::Inbox,
                    status: Status::Idle,
                    created_at: self.ports.clock.now_unix(),
                };
                next.cards.push(card.clone());
                Ok(vec![Event::CardCaptured { card }])
            }
        }
    }
}
