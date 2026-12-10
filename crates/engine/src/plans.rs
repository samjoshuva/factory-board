//! Plan, approve and build. A card in Planning gets a planning run (the agent drafts a plan with
//! proposed Proof kinds and a PR grouping, stored on the card), the founder approves it (the
//! card moves to Ready) or denies it with a note (it is re-planned with the note), Ready has a
//! hand order, and the builder starts the top Ready cards whose blockers are closed, up to the
//! project's concurrency limit.
//!
//! A planning run has the same three steps as a build run so a client can hold the engine only
//! briefly: [`Engine::prepare_plan`], [`PreparedPlan::execute`] (touches no engine state) and
//! [`Engine::finish_plan`]. `Command::PlanCard` does all three in one blocking dispatch.

use std::sync::Arc;

use crate::config::ProjectConfig;
use crate::ports::{AgentMessage, AgentRunner, RunRequest};
use crate::runs::{card_env, database_name, gate_policy};
use crate::{
    BoardState, Card, CardId, CardKind, Direction, Engine, EngineError, Event, IssueState, Mover, Phase,
    Plan, PlanDraft, PlanState, ProofKind, Status, TimelineKind,
};

/// A planning run that has been checked and marked running, ready to execute.
pub struct PreparedPlan {
    card: CardId,
    request: RunRequest,
    agent: Arc<dyn AgentRunner>,
}

/// What happened during [`PreparedPlan::execute`], to be recorded by [`Engine::finish_plan`].
#[derive(Debug, Clone, PartialEq)]
pub struct PlanReport {
    plan: Option<PlanDraft>,
    /// Why no plan came back, in plain words.
    failure: Option<String>,
    cost_usd: f64,
}

impl PreparedPlan {
    /// Run the planning agent in the repo checkout. Never fails: problems are in the report.
    pub fn execute(&self, emit: &mut dyn FnMut(Event)) -> PlanReport {
        let card = self.card;
        let mut report = PlanReport { plan: None, failure: None, cost_usd: 0.0 };
        match self.agent.gate_canary(&self.request) {
            Ok(true) => {}
            other => {
                let why = match other {
                    Err(e) => format!("the guard could not be checked ({e})"),
                    _ => "the guard let the test action through".into(),
                };
                report.failure = Some(format!(
                    "The planning run did not start: {why}. Fix: check that the gate hook is installed and working, then plan again."
                ));
                return report;
            }
        }
        let mut plan: Option<PlanDraft> = None;
        let mut blocked: Option<String> = None;
        let mut cost = 0.0;
        let result = self.agent.run(&self.request, &mut |message| match message {
            AgentMessage::Session { .. } => true,
            AgentMessage::Progress { text } => {
                emit(Event::RunProgress { card, text });
                true
            }
            AgentMessage::Plan(draft) => {
                plan = Some(draft);
                true
            }
            AgentMessage::Retro(_) => true,
            AgentMessage::GateBlocked { action, approvable, .. } => {
                if approvable && blocked.is_none() {
                    blocked = Some(action);
                    return false;
                }
                true
            }
            AgentMessage::Usage { cost_usd, .. } => {
                cost = cost_usd;
                true
            }
        });
        report.cost_usd = cost;
        report.failure = match (&result, &blocked) {
            (Err(e), _) => Some(format!("The planning agent could not run: {e}")),
            (_, Some(action)) => Some(format!(
                "The planning agent tried an action that needs approval ({action}), so planning stopped. Planning only reads the repo. Fix: plan again, or move the work to Ready by hand."
            )),
            (Ok(r), _) => match &r.outcome {
                crate::ports::RunOutcome::Failed { reason } => Some(format!("The planning agent failed: {reason}")),
                _ => None,
            },
        };
        if report.failure.is_none() {
            report.plan = plan;
        }
        report
    }
}

/// Pull a plan out of an agent's text: a fenced block starting with ```factory-plan that holds
/// JSON (`summary`, `proof_kinds`, `pr_group`). The real runner uses this on the agent's text.
pub fn parse_plan(text: &str) -> Option<PlanDraft> {
    let start = text.find("```factory-plan")?;
    let rest = &text[start + "```factory-plan".len()..];
    let end = rest.find("```")?;
    serde_json::from_str(rest[..end].trim()).ok()
}

fn proof_label(kind: ProofKind) -> &'static str {
    match kind {
        ProofKind::Ui => "UI",
        ProofKind::Performance => "performance",
        ProofKind::BehaviourOrData => "behaviour or data",
        ProofKind::None => "none",
    }
}

/// Whether any blocker of this card is still open. A blocker we know nothing about counts as
/// open, the same rule the board uses to mark cards Blocked.
pub(crate) fn has_open_blocker(state: &BoardState, card: CardId) -> bool {
    let github = &state.github;
    github.issues.get(&card).is_some_and(|m| {
        m.blocked_by.iter().any(|b| {
            let s = github.issue_states.get(b).or_else(|| github.issues.get(b).map(|m| &m.state));
            s != Some(&IssueState::Closed)
        })
    })
}

/// Cards in Ready in the founder's order: those in `ready_order` first, then the rest in
/// board order. Specs are not cards in a column and never appear.
pub(crate) fn ordered_ready(state: &BoardState) -> Vec<Card> {
    let mut cards: Vec<Card> =
        state.cards.iter().filter(|c| c.phase == Phase::Ready && c.kind != CardKind::Spec).cloned().collect();
    cards.sort_by_key(|c| state.ready_order.iter().position(|id| *id == c.id).unwrap_or(usize::MAX));
    cards
}

/// Put a card at the bottom of the Ready order. Call before the card's phase changes, so the
/// cards already in Ready keep their places above it.
pub(crate) fn join_ready(state: &mut BoardState, card: CardId) {
    state.ready_order = ordered_ready(state).iter().map(|c| c.id).collect();
    state.ready_order.retain(|id| *id != card);
    state.ready_order.push(card);
}

impl Engine {
    /// Check a card can be planned and mark it running. Saves state.
    pub fn prepare_plan(&mut self, card: CardId, repo: &str) -> Result<PreparedPlan, EngineError> {
        let invalid = |m: String| EngineError::Invalid(m);
        let found = self
            .state
            .cards
            .iter()
            .find(|c| c.id == card)
            .ok_or_else(|| invalid(format!("there is no card #{card}")))?;
        if found.phase != Phase::Planning {
            return Err(invalid(format!(
                "card #{card} must be in Planning to be planned. Fix: move it to Planning first."
            )));
        }
        if found.status == Status::Running {
            return Err(invalid(format!("card #{card} is already running")));
        }
        let config = self.project_config(repo)?;
        let prompt = self.plan_prompt(card, &config);
        let gates = self.state.gates.get(&card).cloned().unwrap_or_default();
        let request = RunRequest {
            card,
            prompt,
            cwd: repo.to_string(),
            resume_session: None,
            model: config.agent.model.clone(),
            max_turns: config.limits.max_turns_per_card,
            max_budget_usd: config.limits.cost_usd_per_card,
            use_api_key: config.agent.api_key_switch,
            allowed_env: config.agent.allowed_env.clone(),
            env: card_env(card, &database_name(card)),
            gate: gate_policy(card, &config, &gates),
        };

        let mut next = self.state.clone();
        if let Some(c) = next.cards.iter_mut().find(|c| c.id == card) {
            c.status = Status::Running;
        }
        self.record(&mut next, card, TimelineKind::RunStarted, "Planning started");
        self.ports.store.save(&next)?;
        self.state = next;
        Ok(PreparedPlan { card, request, agent: self.ports.agent.clone() })
    }

    /// Record how a planning run ended. A plan with no Proof kinds is refused: the founder
    /// approves Proof kinds with the plan, so there must be a choice (`none` is one).
    pub fn finish_plan(&mut self, prepared: &PreparedPlan, report: PlanReport) -> Result<Vec<Event>, EngineError> {
        let card = prepared.card;
        let mut next = self.state.clone();
        let mut events = vec![];
        let failure = match (&report.failure, &report.plan) {
            (Some(f), _) => Some(f.clone()),
            (None, None) => Some("The agent finished without a plan. Fix: plan again.".to_string()),
            (None, Some(d)) if d.proof_kinds.is_empty() => Some(
                "The plan did not say which Proof kinds it needs (UI, performance, behaviour or data, or none). Fix: plan again."
                    .to_string(),
            ),
            _ => None,
        };
        let status = match (&failure, &report.plan) {
            (None, Some(draft)) => {
                let mut kinds = vec![];
                for k in &draft.proof_kinds {
                    if !kinds.contains(k) {
                        kinds.push(*k);
                    }
                }
                let mut group = draft.pr_group.clone();
                if !group.contains(&card) {
                    group.insert(0, card);
                }
                group.dedup();
                let notes = next.plans.get(&card).map(|p| p.notes.clone()).unwrap_or_default();
                let labels: Vec<_> = kinds.iter().map(|k| proof_label(*k)).collect();
                let text = format!(
                    "Plan drafted. Proof: {}. Ships in one pull request with: {}.",
                    labels.join(", "),
                    if group.len() == 1 { "nothing else (alone)".to_string() } else {
                        group.iter().filter(|g| **g != card).map(|g| format!("#{g}")).collect::<Vec<_>>().join(", ")
                    }
                );
                next.plans.insert(
                    card,
                    Plan {
                        summary: draft.summary.clone(),
                        proof_kinds: kinds,
                        pr_group: group,
                        state: PlanState::Proposed,
                        notes,
                        approved_at: None,
                    },
                );
                self.record(&mut next, card, TimelineKind::PlanDrafted, text);
                events.push(Event::PlanDrafted { card });
                Status::NeedsYou
            }
            _ => {
                let f = failure.clone().unwrap_or_default();
                self.record(&mut next, card, TimelineKind::RunEnded, format!("Planning failed: {f}"));
                Status::Failed
            }
        };
        if let Some(c) = next.cards.iter_mut().find(|c| c.id == card) {
            c.status = status;
        }
        self.ledger_push(&mut next, card, crate::LedgerKind::Plan, report.cost_usd, 0);
        self.ports.store.save(&next)?;
        self.state = next;
        events.extend(self.notices());
        Ok(events)
    }

    /// All three steps in one go, for `Command::PlanCard`.
    pub(crate) fn plan_blocking(
        &mut self,
        card: CardId,
        repo: &str,
        emit: &mut dyn FnMut(&Event),
    ) -> Result<Vec<Event>, EngineError> {
        let prepared = self.prepare_plan(card, repo)?;
        let mut events = vec![];
        let report = prepared.execute(&mut |e| {
            emit(&e);
            events.push(e);
        });
        for e in self.finish_plan(&prepared, report)? {
            emit(&e);
            events.push(e);
        }
        Ok(events)
    }

    fn plan_prompt(&self, card: CardId, config: &ProjectConfig) -> String {
        let title = self.state.cards.iter().find(|c| c.id == card).map(|c| c.title.as_str()).unwrap_or("");
        let body = self.state.github.issues.get(&card).map(|m| m.body.as_str()).unwrap_or("");
        let mut prompt = format!(
            "Plan issue #{card}: {title}\n\n{body}\n\nDo not change any files, and do not run gh or other network commands: the issue is above. Read the repo and write a plan: the steps, \
and for the whole ticket which Proof kinds it needs (ui, performance, behaviour_or_data, none) and which other \
tickets should ship in the same pull request.\n"
        );
        if !config.instructions.files.is_empty() {
            prompt.push_str(&format!("Read and follow these rules files first: {}.\n", config.instructions.files.join(", ")));
        }
        let notes = self.state.plans.get(&card).map(|p| p.notes.clone()).unwrap_or_default();
        if !notes.is_empty() {
            prompt.push_str("\nThe founder sent the earlier plan back. Plan again and address each note:\n");
            for n in &notes {
                prompt.push_str(&format!("- {n}\n"));
            }
        }
        prompt.push_str(
            "\nEnd with one fenced block exactly like this, with your own values:\n```factory-plan\n\
{\"summary\": \"the plan in plain words\", \"proof_kinds\": [\"ui\"], \"pr_group\": [ticket numbers sharing the pull request, this one included]}\n```\n",
        );
        prompt
    }

    /// Apply `ApprovePlan`: the plan is stored as approved and the card moves to Ready.
    pub(crate) fn approve_plan(&self, next: &mut BoardState, card: CardId) -> Result<Vec<Event>, EngineError> {
        let at = self.ports.clock.now_unix();
        let phase = Self::planning_card(next, card)?;
        let plan = next.plans.get_mut(&card).filter(|p| p.state == PlanState::Proposed).ok_or_else(|| {
            EngineError::Invalid(format!("card #{card} has no proposed plan to approve. Fix: plan it first."))
        })?;
        plan.state = PlanState::Approved;
        plan.approved_at = Some(at);
        join_ready(next, card);
        if let Some(c) = next.cards.iter_mut().find(|c| c.id == card) {
            c.phase = Phase::Ready;
            c.status = Status::Idle;
        }
        self.record(next, card, TimelineKind::PlanApproved, "You approved the plan");
        self.record(
            next,
            card,
            TimelineKind::Moved { from: phase, to: Phase::Ready, by: Mover::Founder },
            "Moved from Planning to Ready",
        );
        Ok(vec![
            Event::PlanApproved { card },
            Event::CardMoved { card, from: phase, to: Phase::Ready, by: Mover::Founder },
        ])
    }

    /// Apply `DenyPlan`: the note is kept for the next planning run.
    pub(crate) fn deny_plan(&self, next: &mut BoardState, card: CardId, note: &str) -> Result<Vec<Event>, EngineError> {
        Self::planning_card(next, card)?;
        let plan = next.plans.get_mut(&card).filter(|p| p.state == PlanState::Proposed).ok_or_else(|| {
            EngineError::Invalid(format!("card #{card} has no proposed plan to deny"))
        })?;
        let note = if note.trim().is_empty() { "No reason given.".to_string() } else { note.trim().to_string() };
        plan.state = PlanState::Denied;
        plan.notes.push(note.clone());
        if let Some(c) = next.cards.iter_mut().find(|c| c.id == card) {
            c.status = Status::Idle;
        }
        self.record(next, card, TimelineKind::PlanDenied, format!("You sent the plan back: {note}"));
        Ok(vec![Event::PlanDenied { card, note }])
    }

    fn planning_card(next: &BoardState, card: CardId) -> Result<Phase, EngineError> {
        let found = next
            .cards
            .iter()
            .find(|c| c.id == card)
            .ok_or_else(|| EngineError::Invalid(format!("card #{card} is not on the board")))?;
        if found.phase != Phase::Planning {
            return Err(EngineError::Invalid(format!("card #{card} is not in Planning")));
        }
        Ok(found.phase)
    }

    /// Apply `MoveInReady`: swap with the neighbour. At the edge nothing changes.
    pub(crate) fn move_in_ready(
        next: &mut BoardState,
        card: CardId,
        direction: Direction,
    ) -> Result<Vec<Event>, EngineError> {
        let mut order: Vec<CardId> = ordered_ready(next).iter().map(|c| c.id).collect();
        let Some(at) = order.iter().position(|id| *id == card) else {
            return Err(EngineError::Invalid(format!("card #{card} is not in Ready")));
        };
        let to = match direction {
            Direction::Up if at > 0 => at - 1,
            Direction::Down if at + 1 < order.len() => at + 1,
            _ => return Ok(vec![]),
        };
        order.swap(at, to);
        next.ready_order = order;
        Ok(vec![Event::ReadyReordered { card }])
    }

    /// The cards the builder would start now, top of Ready first: idle, with every blocker
    /// closed, no more than the project's concurrency limit minus the runs already going.
    pub fn build_candidates(&self, repo: &str) -> Result<Vec<CardId>, EngineError> {
        let config = self.project_config(repo)?;
        let running = self
            .state
            .cards
            .iter()
            .filter(|c| c.phase == Phase::Building && c.status == Status::Running)
            .count();
        let slots = (config.limits.concurrency as usize).saturating_sub(running);
        Ok(ordered_ready(&self.state)
            .into_iter()
            .filter(|c| c.status == Status::Idle && !has_open_blocker(&self.state, c.id))
            .map(|c| c.id)
            .take(slots)
            .collect())
    }

    /// `Command::RunBuilder`: start Building on each candidate through the existing run
    /// machinery. A card whose run cannot start is skipped; the others still go.
    pub(crate) fn run_builder(&mut self, repo: &str, emit: &mut dyn FnMut(&Event)) -> Result<Vec<Event>, EngineError> {
        let picked = self.build_candidates(repo)?;
        if picked.is_empty() {
            return Ok(vec![]);
        }
        let mut events = vec![Event::BuilderPicked { cards: picked.clone() }];
        emit(&events[0]);
        for card in picked {
            if let Ok(more) = self.run_blocking(card, repo, None, false, emit) {
                events.extend(more);
            }
        }
        Ok(events)
    }
}
