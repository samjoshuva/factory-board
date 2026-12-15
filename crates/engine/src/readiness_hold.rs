//! Holding a Card for the Project: before a Card's first build the board looks at the readiness
//! result and keeps the Card back when something it needs is not ready (docs/specs/project-readiness.md).
//!
//! A held Card stays where it is and rests: it is not Failed and not Needs you, and no retry is
//! spent. The wait is recorded with the same record as the usage limit's (`UsageState::held`), so
//! a Card a person started goes on by itself, oldest first and within the concurrency limit.

use crate::config::BeforeBuild;
use crate::readiness::{ReadinessItem, ReadyState};
use crate::usage::{HeldKind, HeldWork};
use crate::workflow::StepType;
use crate::{BoardState, CardId, Engine, EngineError, Event, FailureClass, ProofKind, Status, TimelineKind};

/// The item that says the Project has not been tried.
pub(crate) const NOT_TRIED_YET: &str = "The Project has not been tried yet";

impl Engine {
    /// What the Project does about Readiness: its own word, or the board's default.
    pub(crate) fn before_build_of(&self, config: &crate::config::ProjectConfig) -> BeforeBuild {
        config.readiness.before_build.unwrap_or(self.ports.before_build)
    }

    /// The items that hold this Card, or `None` when nothing does. Reads `state`, so it can be
    /// asked inside a transaction.
    pub(crate) fn project_wait(&self, state: &BoardState, card: CardId, repo: &str) -> Option<Vec<String>> {
        if state.start_anyway.contains_key(&card) {
            return None;
        }
        let config = self.project_config(repo).ok()?;
        if self.before_build_of(&config) != BeforeBuild::Hold {
            return None;
        }
        let Some(view) = self.readiness_in(state, repo).filter(|v| v.trusted) else {
            return Some(vec![NOT_TRIED_YET.to_string()]);
        };
        let held = self.items_holding(state, card, repo, &view.items);
        (!held.is_empty()).then_some(held)
    }

    /// Which of the items a Card waits for, by the table in the spec: some hold every Card,
    /// Checks hold a Card whose Workflow runs them, and a proof recipe holds a Card whose
    /// approved plan asks for that kind of proof.
    fn items_holding(&self, state: &BoardState, card: CardId, repo: &str, items: &[ReadinessItem]) -> Vec<String> {
        let flow = self.card_workflow_named(card, repo).ok();
        let runs_checks = flow.as_ref().is_some_and(|(_, w)| w.phases.iter().any(|p| p.step == StepType::Checks && p.project_checks));
        let plan = state.plans.get(&card).filter(|p| matches!(p.state, crate::PlanState::Approved));
        let asks = |kind: ProofKind| plan.is_some_and(|p| p.proof_kinds.contains(&kind));
        let mut held = vec![];
        for item in items {
            let name = item.name.as_str();
            let not_ready = item.state == ReadyState::NotReady;
            let missing = not_ready || item.state == ReadyState::NotSetUp;
            let holds = match name {
                "Project file" | "Agent" | "Command sandbox" | "Setup" => not_ready,
                "Screenshot recipes" => missing && asks(ProofKind::Ui),
                "Behaviour proof" => missing && asks(ProofKind::BehaviourOrData),
                "Performance proof" => missing && asks(ProofKind::Performance),
                _ if name.starts_with("Service ") => not_ready,
                _ if name.starts_with("Check ") => not_ready && runs_checks,
                _ if name.starts_with("Screenshot recipe ") => not_ready && asks(ProofKind::Ui),
                _ if name.starts_with("Phase command ") => {
                    not_ready && flow.as_ref().is_some_and(|(wf, _)| name.starts_with(&format!("Phase command {wf} / ")))
                }
                // Delivery secrets, the agent sandbox and the end-to-end suite hold nobody.
                _ => false,
            };
            if holds {
                held.push(item.name.clone());
            }
        }
        held
    }

    /// A Card's first build, with the Project not ready: keep it back. A person's start is held and
    /// goes on by itself; the Orchestrator's is refused with the reason and nothing is kept, since
    /// it is woken when the Project becomes ready.
    pub(crate) fn hold_for_project(&mut self, card: CardId, repo: &str, asked: HeldKind, by_orchestrator: bool) -> Result<(), EngineError> {
        if self.state.start_anyway.contains_key(&card) {
            // Said once: it lasts until the build has started.
            let mut next = self.state.clone();
            next.start_anyway.remove(&card);
            return self.commit(next);
        }
        let Some(waits) = self.project_wait(&self.state, card, repo) else { return Ok(()) };
        let list = waits.join(", ");
        let reason = if waits.iter().any(|w| w == NOT_TRIED_YET) {
            format!("card #{card} waits until the Project has been tried. It starts by itself then.")
        } else {
            format!("card #{card} waits for the Project: {list}. It starts by itself once they are ready, or a person can start it anyway with a note.")
        };
        if by_orchestrator {
            return Err(EngineError::Invalid(reason));
        }
        let mut next = self.state.clone();
        if !next.usage.held.contains_key(&card) {
            self.hold_work(&mut next, card, repo, asked);
        }
        if let Some(h) = next.usage.held.get_mut(&card) {
            h.waits = waits;
        }
        self.record(&mut next, card, TimelineKind::Decision, format!("This waits for the Project: {list}. It starts by itself when the Project is ready."));
        self.commit(next)?;
        Err(EngineError::Invalid(reason))
    }

    /// Whether held work is still waiting for the Project and so must not go on yet.
    pub(crate) fn still_waits_for_project(&self, card: CardId, work: &HeldWork) -> bool {
        !work.waits.is_empty() && self.project_wait(&self.state, card, &work.repo).is_some()
    }

    /// Whether a Card waits for the Project right now, for the Orchestrator and the board.
    pub fn waiting_for_project(&self, card: CardId) -> Option<Vec<String>> {
        let work = self.state.usage.held.get(&card).filter(|h| !h.waits.is_empty())?;
        self.project_wait(&self.state, card, &work.repo)
    }

    /// Whether any held Card waits on a try that has not been made, so a job should make one.
    pub(crate) fn wants_a_try(&self) -> Option<String> {
        if self.readiness_running || self.readiness_stopped {
            return None;
        }
        let work = self.state.usage.held.values().find(|h| h.waits.iter().any(|w| w == NOT_TRIED_YET))?;
        self.readiness_in(&self.state, &work.repo).filter(|v| v.trusted).is_none().then(|| work.repo.clone())
    }

    /// `StartAnyway`: a person builds although the Project is not ready.
    pub(crate) fn start_anyway(&mut self, next: &mut BoardState, card: CardId, note: &str) -> Result<Vec<Event>, EngineError> {
        let note = note.trim();
        if note.is_empty() {
            return Err(EngineError::Invalid("a note is needed to start a Card anyway. Fix: say why it should go ahead, for example what you checked yourself.".into()));
        }
        let Some(c) = next.cards.iter().find(|c| c.id == card) else { return Err(Self::no_card(card)) };
        if c.status == Status::Running {
            return Err(EngineError::Invalid(format!("card #{card} is already running")));
        }
        next.start_anyway.insert(card, note.to_string());
        self.record(next, card, TimelineKind::Decision, format!("Started anyway by the founder, though the Project is not ready: {note}"));
        Ok(vec![])
    }

    /// What Proving found out about the Project: the item becomes `not_ready` at once, so the next
    /// Card that needs it waits instead of finding out for itself.
    pub(crate) fn learn_from_proving(&self, next: &mut BoardState, repo: &str, item: &str, output: &str, class: FailureClass) {
        let Some(r) = next.readiness.as_mut().filter(|r| r.repo == repo) else { return };
        let Some(i) = r.items.iter_mut().find(|i| i.name == item) else { return };
        i.state = ReadyState::NotReady;
        i.output = Some(output.chars().take(4_000).collect());
        i.ran.get_or_insert_with(|| "found while proving a Card".into());
        i.fix = Some(match class {
            FailureClass::Environment => "Proving could not run it here. Fix the machine or the project file, then try the Project again.".into(),
            _ => "It fails on the base branch too, so every Card will fail it. Repair it there, then try the Project again.".into(),
        });
    }
}

/// The kinds of Proof a project file can give, and the ones it cannot yet, in words for a plan.
pub(crate) fn proof_the_project_gives(config: &crate::config::ProjectConfig) -> (Vec<&'static str>, Vec<(ProofKind, &'static str)>) {
    let mut gives = vec![];
    let mut lacks = vec![];
    for (kind, name, have, needs) in [
        (ProofKind::Ui, "ui", !config.proof.screenshot.is_empty(), "a [[proof.screenshot]] recipe"),
        (ProofKind::BehaviourOrData, "behaviour_or_data", config.proof.behaviour.is_some(), "a [proof.behaviour] test"),
        (ProofKind::Performance, "performance", config.proof.performance.is_some(), "a [proof.performance] recipe"),
    ] {
        if have {
            gives.push(name);
        } else {
            lacks.push((kind, needs));
        }
    }
    (gives, lacks)
}

/// A Card that waits for the Project, and what for.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct WaitingCard {
    pub card: CardId,
    pub waits: Vec<String>,
}

/// Everything the "How you work" page and the board show about Readiness, in one read.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct ProjectReadiness {
    /// The last result, or `None` before the first try.
    pub view: Option<crate::ReadinessView>,
    /// The try that is running now.
    pub trying: Option<crate::TryingView>,
    /// Cards held for the Project, oldest first.
    pub waiting: Vec<WaitingCard>,
    /// Seconds now, from the board's clock, so a page can say how long ago.
    pub now: u64,
}

impl Engine {
    /// The Project's Readiness for the page and the board.
    pub fn project_readiness(&self, repo: &str) -> ProjectReadiness {
        let mut waiting: Vec<(u64, WaitingCard)> = self
            .state
            .usage
            .held
            .iter()
            .filter(|(_, h)| h.repo == repo && !h.waits.is_empty())
            .filter_map(|(card, h)| Some((h.at, WaitingCard { card: *card, waits: self.waiting_for_project(*card)? })))
            .collect();
        waiting.sort_by_key(|(at, w)| (*at, w.card));
        ProjectReadiness {
            view: self.readiness(repo),
            trying: self.trying(),
            waiting: waiting.into_iter().map(|(_, w)| w).collect(),
            now: self.ports.clock.now_unix(),
        }
    }
}
