//! The Orchestrator starting a Worker: one agent session on one Card, in that Card's own
//! worktree or folder, told what to do in a brief. The Worker keeps everything a run has (guard,
//! caps, approvals) and holds one board tool, `report_progress`.
//!
//! `start_worker` checks the request and queues it; the caller takes the queue with
//! [`Engine::take_workers`] once the turn is over and starts each as an ordinary run
//! ([`Engine::prepare_worker`]), so a long build never holds the Orchestrator's tool call.

use serde_json::Value;

use crate::{BoardState, Card, CardId, Engine, EngineError, PlanState, PreparedRun, Status, TimelineKind};

/// A Worker the Orchestrator asked for.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WorkerStart {
    pub card: CardId,
    pub brief: String,
}

/// Where the card's text goes in a brief: marked as information, with the closing marker
/// removed from the text so it cannot end the block early.
pub(crate) const TEXT_OPEN: &str = "<card-text>";
pub(crate) const TEXT_CLOSE: &str = "</card-text>";

pub(crate) fn in_text_block(text: &str) -> String {
    format!("{TEXT_OPEN}\n{}\n{TEXT_CLOSE}", text.replace(TEXT_CLOSE, "<\\/card-text>"))
}

impl Engine {
    /// The Workers asked for since the last call, oldest first.
    pub fn take_workers(&mut self) -> Vec<WorkerStart> {
        std::mem::take(&mut *self.workers.lock().unwrap())
    }

    /// Prepare a Worker's run (marks the card running, saves state). Execute and finish it like
    /// any run.
    pub fn prepare_worker(&mut self, start: &WorkerStart) -> Result<PreparedRun, EngineError> {
        let repo = self
            .state
            .orchestrator
            .repo
            .clone()
            .ok_or_else(|| EngineError::Invalid("the Orchestrator has no checkout. Fix: turn it on first.".into()))?;
        self.prepare_run_as(start.card, &repo, None, false, Some(&start.brief))
    }

    pub(super) fn start_worker(&self, next: &BoardState, card: Option<CardId>, args: &Value) -> Result<String, String> {
        let id = card.ok_or_else(|| match args["card"].as_u64() {
            Some(id) => format!("There is no card #{id} on the board. Call read_board for the numbers."),
            None => "This tool needs a card number.".into(),
        })?;
        let brief = args["brief"].as_str().map(str::trim).filter(|b| !b.is_empty()).ok_or("start_worker needs a brief.")?;
        let c = next.cards.iter().find(|c| c.id == id).ok_or("no such card")?;
        let queued = self.workers.lock().unwrap().clone();
        if let Some(why) = self.start_refusal(next, c, queued.iter().map(|w| w.card).collect()) {
            return Err(why);
        }
        self.workers.lock().unwrap().push(WorkerStart { card: id, brief: brief.to_string() });
        Ok(format!("Worker started on card #{id}. It reports progress on the Card; you are woken when it finishes."))
    }

    /// Why a Worker may not start on `c` now, in plain words.
    fn start_refusal(&self, next: &BoardState, c: &Card, queued: Vec<CardId>) -> Option<String> {
        let id = c.id;
        if c.status == Status::Running || queued.contains(&id) {
            return Some(format!("card #{id} is already running. It is never started twice."));
        }
        if next.orchestrator.open_questions(id).any(|q| q.to == super::Addressee::Founder) {
            return Some(format!("card #{id} has a question waiting for the founder. Carry on with other Cards."));
        }
        if c.status == Status::Later {
            return Some(format!("card #{id} is Later: its owner decided not to work on it yet."));
        }
        if crate::plans::has_open_blocker(next, id) {
            return Some(format!("card #{id} is blocked by an issue that is still open."));
        }
        if crate::plans::issue_closed(next, id) {
            return Some(format!("card #{id}'s issue is closed."));
        }
        if !c.waiting {
            return Some(format!("card #{id} is not waiting to start. Call read_card to see where it is."));
        }
        if !next.is_building(c) {
            return Some(format!("card #{id} is not in an agent phase, so no Worker works on it."));
        }
        if !next.plans.get(&id).is_some_and(|p| p.state == PlanState::Approved) {
            return Some(format!("card #{id} has no approved plan. The founder approves plans."));
        }
        let repo = next.orchestrator.repo.clone()?;
        let config = self.card_config(id, &repo).ok()?;
        if let Some(run) = next.runs.get(&id) {
            if let Some(cap) = config.limits.cost_usd_per_card.filter(|cap| run.cost_usd >= *cap) {
                return Some(crate::runs::cost_cap_reason(cap, run.cost_usd));
            }
            if let Some(cap) = config.limits.max_turns_per_card.filter(|cap| run.turns >= *cap) {
                return Some(crate::runs::turn_cap_reason(cap));
            }
        }
        let running = next.cards.iter().filter(|c| c.status == Status::Running).count() + queued.len();
        let limit = config.limits.concurrency as usize;
        if running >= limit {
            return Some(format!("the concurrency limit is full: {running} of {limit} running. Wait for one to finish."));
        }
        None
    }

    /// A Worker's own tool: one line of progress on its own card.
    pub(super) fn report_progress(&self, next: &mut BoardState, card: Option<CardId>, args: &Value) -> Result<String, String> {
        let card = card.ok_or("This run has no card.")?;
        let text = args["text"].as_str().map(str::trim).filter(|t| !t.is_empty()).ok_or("report_progress needs some text.")?;
        self.record(next, card, TimelineKind::WorkerReport, format!("The Worker reported: {}", super::tools::defang(text)));
        Ok("Recorded.".into())
    }

    pub(crate) fn set_later(&self, next: &mut BoardState, card: CardId, later: bool) -> Result<Vec<crate::Event>, EngineError> {
        let c = next.cards.iter_mut().find(|c| c.id == card).ok_or_else(|| Self::no_card(card))?;
        match (later, c.status) {
            (true, Status::Running) => {
                return Err(EngineError::Invalid(format!("card #{card} is running. Fix: stop it first, then put it in Later.")))
            }
            (true, _) => c.status = Status::Later,
            (false, Status::Later) => c.status = Status::Idle,
            (false, _) => return Ok(vec![]),
        }
        Self::refresh_derived(next);
        self.record(next, card, TimelineKind::Later, if later { "Put in Later" } else { "Taken up again" });
        Ok(vec![])
    }
}
