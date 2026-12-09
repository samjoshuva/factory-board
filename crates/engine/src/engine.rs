use std::sync::Arc;

use crate::config::{self, ProjectConfig};
use crate::connect;
use crate::ports::{AgentRunner, Clock, GitHub, IssueList, ProofFolder, RepoFiles, Store, Worktrees};
use crate::gates::{DeniedAction, Gate, Grant};
use crate::{
    BoardState, BodyChoice, Card, CardId, CardKind, CardPage, Command, Criterion, CriterionProgress, CriterionState,
    EngineError, Event, GateDecision, IssueMirror, IssueState, Kanban, KanbanColumn, MorningReview, Mover, Phase,
    PlanState, RunState, SpecProgress, Status, TimelineEntry, TimelineKind, Write,
};

/// The label that marks an issue as a captured thought. Removed from GitHub on import.
/// The phases in board order.
const PHASES: [Phase; 7] = [
    Phase::Inbox,
    Phase::Planning,
    Phase::Ready,
    Phase::Building,
    Phase::Proving,
    Phase::Review,
    Phase::Shipped,
];

/// Why an agent may not make this move, or None if it may. Agents go forward along
/// the edges below; Proving back to Building is the one way back. Three edges are gates
/// and need the founder.
fn agent_refusal(from: Phase, to: Phase) -> Option<String> {
    use Phase::*;
    match (from, to) {
        (Planning, Ready) | (Proving, Review) | (Review, Shipped) => {
            Some(format!("{from:?} to {to:?} is a gate: only the founder can approve it"))
        }
        (Inbox, Planning) | (Ready, Building) | (Building, Proving) | (Proving, Building) => None,
        _ => Some(format!(
            "agents move cards forward along allowed edges only (and Proving back to Building); {from:?} to {to:?} is not one"
        )),
    }
}

const INBOX_LABEL: &str = "inbox";

/// The injected adapters.
#[derive(Clone)]
pub struct Ports {
    pub agent: Arc<dyn AgentRunner>,
    pub github: Arc<dyn GitHub>,
    pub store: Arc<dyn Store>,
    pub clock: Arc<dyn Clock>,
    pub proof: Arc<dyn ProofFolder>,
    pub repo: Arc<dyn RepoFiles>,
    pub worktrees: Arc<dyn Worktrees>,
    /// GitHub OAuth Device Flow (Sign in with GitHub).
    pub auth: Arc<dyn crate::ports::GitHubAuth>,
    /// Where the OAuth token is kept. Only the shell's adapters and the auth service touch it.
    pub tokens: Arc<dyn crate::ports::TokenStore>,
    /// The OAuth App client id from `FACTORY_BOARD_GITHUB_CLIENT_ID`, read by the shell.
    pub env_client_id: Option<String>,
}

pub struct Engine {
    pub(crate) ports: Ports,
    pub(crate) state: BoardState,
    /// Proof runners by kind: see `proving.rs`.
    pub(crate) proof_runners: Vec<Arc<dyn crate::ProofRunner>>,
    /// Whether the GitHub adapter has been pointed at the saved repo in this run.
    connected: bool,
    /// Cards already announced as needing the founder (see `recovery.rs`).
    pub(crate) notified: std::collections::BTreeSet<CardId>,
    auth: Arc<crate::auth::GithubAuthService>,
}

impl Engine {
    /// Build an engine, loading saved state from the store.
    pub fn new(ports: Ports) -> Result<Self, EngineError> {
        let state = ports.store.load()?;
        // Cards already waiting for the founder are old news; ones recovery fails now are new.
        let notified = crate::recovery::attention(&state);
        let auth = Arc::new(crate::auth::GithubAuthService::new(
            ports.auth.clone(),
            ports.tokens.clone(),
            ports.github.clone(),
            ports.clock.clone(),
            ports.env_client_id.clone(),
            state.github.client_id.clone(),
        ));
        let mut engine =
            Self { ports, state, proof_runners: crate::proving::builtin_runners(), connected: false, notified, auth };
        engine.recover()?;
        Ok(engine)
    }

    /// The sign-in service. Shared, so the shell can poll GitHub without holding the engine
    /// (a network call under the engine lock would freeze the board).
    pub fn github_auth(&self) -> Arc<crate::auth::GithubAuthService> {
        self.auth.clone()
    }

    /// Who the board acts as on GitHub: the OAuth token when there is one, else the gh login.
    pub fn github_auth_status(&self) -> crate::auth::GithubAuthStatus {
        self.auth.status()
    }

    /// The repos the founder can pick to connect, filtered by `query`. Read-only; no command.
    /// Repos the founder cannot push to are listed but marked not connectable, with the reason
    /// in plain words: the board pushes branches and opens pull requests as the founder.
    pub fn list_repos(&self, query: Option<&str>) -> Result<Vec<crate::RepoChoice>, EngineError> {
        Ok(self.ports.github.list_repos(query)?.into_iter().map(crate::RepoChoice::from_summary).collect())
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
        for card in self.state.cards.iter().filter(|c| c.kind != CardKind::Spec) {
            let group = match (card.status, card.phase) {
                (Status::NeedsYou, _) => &mut review.needs_you,
                (Status::Failed, _) => &mut review.failed,
                (Status::Running, _) => &mut review.running,
                (Status::Idle, Phase::Inbox) => &mut review.inbox_ideas,
                (Status::Idle, Phase::Ready) => &mut review.ready,
                (Status::Idle, Phase::Review) => &mut review.in_review,
                _ => continue,
            };
            group.push(card.clone());
        }
        let order = &self.state.ready_order;
        review.ready.sort_by_key(|c| order.iter().position(|id| *id == c.id).unwrap_or(usize::MAX));
        review
    }

    /// The Kanban view: seven phase columns in order. Specs are not cards in a column.
    pub fn kanban(&self) -> Kanban {
        let cards = || self.state.cards.iter().filter(|c| c.kind != CardKind::Spec);
        Kanban {
            columns: PHASES
                .iter()
                .map(|&phase| KanbanColumn {
                    phase,
                    cards: if phase == Phase::Ready {
                        crate::plans::ordered_ready(&self.state)
                    } else {
                        cards().filter(|c| c.phase == phase).cloned().collect()
                    },
                })
                .collect(),
            need_you: cards().filter(|c| c.status == Status::NeedsYou).count(),
        }
    }

    /// A card's timeline, oldest first.
    pub fn timeline(&self, card: CardId) -> &[TimelineEntry] {
        self.state.timelines.get(&card).map(Vec::as_slice).unwrap_or(&[])
    }

    /// Everything the card page shows for one card.
    pub fn card_page(&self, card: CardId) -> Result<CardPage, EngineError> {
        let c = self.state.cards.iter().find(|c| c.id == card).ok_or_else(|| Self::no_card(card))?;
        let body = self.state.github.issues.get(&card).map(|m| m.body.as_str()).unwrap_or("");
        let progress = self.state.criteria.get(&card);
        let criteria = parse_criteria(body)
            .into_iter()
            .enumerate()
            .map(|(i, text)| {
                let number = i as u32 + 1;
                let p = progress.and_then(|p| p.get(&number)).cloned().unwrap_or_default();
                Criterion { number, text, state: p.state, evidence: p.evidence }
            })
            .collect();
        let carries = self
            .state
            .carries
            .get(&card)
            .map(|ids| ids.iter().filter_map(|id| self.state.cards.iter().find(|c| c.id == *id).cloned()).collect())
            .unwrap_or_default();
        Ok(CardPage {
            card: c.clone(),
            criteria,
            timeline: self.state.timelines.get(&card).cloned().unwrap_or_default(),
            pending_comments: self.pending_comments(card),
            carries,
            pending_approval: self.state.gates.get(&card).and_then(|g| g.pending.clone()),
            // A Review card shows the badge of everything its Tickets touch.
            gated_paths: match crate::pr::pull_request_of(&self.state, card).filter(|p| p.number == card) {
                Some(pr) => crate::merge::gated_paths_of(&self.state, &pr.tickets),
                None => self.state.runs.get(&card).map(|r| r.gated_paths.clone()).unwrap_or_default(),
            },
            merge_gate_approved: self
                .state
                .pull_requests
                .get(&card)
                .is_some_and(|pr| crate::merge::gate_approved(&self.state, card, &pr.tickets)),
            plan: self.state.plans.get(&card).cloned(),
            proving: self.state.proving.get(&card).cloned(),
            pull_request: crate::pr::pull_request_of(&self.state, card).cloned(),
            retro: self.state.retros.get(&card).cloned(),
        })
    }

    /// Comments on a card that no agent run has taken yet, oldest first. The agent runner
    /// reads this when it starts and dispatches `MarkCommentsDelivered` once it has them.
    pub fn pending_comments(&self, card: CardId) -> Vec<TimelineEntry> {
        self.state
            .timelines
            .get(&card)
            .map(|t| t.iter().filter(|e| e.kind == TimelineKind::Comment && !e.delivered).cloned().collect())
            .unwrap_or_default()
    }

    fn no_card(card: CardId) -> EngineError {
        EngineError::Invalid(format!("card #{card} is not on the board. Fix: sync, then open a card from the board."))
    }

    pub(crate) fn record(&self, next: &mut BoardState, card: CardId, kind: TimelineKind, text: impl Into<String>) {
        let at = self.ports.clock.now_unix();
        next.timelines.entry(card).or_default().push(TimelineEntry { at, kind, text: text.into(), delivered: false });
    }

    /// Progress of every Spec: shipped (closed or in Shipped) of total child cards.
    /// Specs are not cards in a column; this is how a client shows them.
    pub fn specs(&self) -> Vec<SpecProgress> {
        let issues = &self.state.github.issues;
        self.state
            .cards
            .iter()
            .filter(|c| c.kind == CardKind::Spec)
            .map(|spec| {
                let children: Vec<&Card> = self
                    .state
                    .cards
                    .iter()
                    .filter(|c| issues.get(&c.id).is_some_and(|m| m.parent == Some(spec.id)))
                    .collect();
                let shipped = children
                    .iter()
                    .filter(|c| {
                        c.phase == Phase::Shipped
                            || issues.get(&c.id).is_some_and(|m| m.state == IssueState::Closed)
                    })
                    .count();
                SpecProgress {
                    id: spec.id,
                    title: spec.title.clone(),
                    shipped,
                    total: children.len(),
                }
            })
            .collect()
    }

    /// The single entry point: apply a command, persist, return the events it caused.
    /// On error the state is unchanged.
    pub fn dispatch(&mut self, command: Command) -> Result<Vec<Event>, EngineError> {
        self.dispatch_with(command, &mut |_| {})
    }

    /// Like [`Engine::dispatch`], but also hands each event to `emit` as it happens, so a
    /// long command (an agent run) shows live progress before it returns.
    pub fn dispatch_with(
        &mut self,
        command: Command,
        emit: &mut dyn FnMut(&Event),
    ) -> Result<Vec<Event>, EngineError> {
        let mut events = self.dispatch_inner(command, emit)?;
        for e in self.notices() {
            emit(&e);
            events.push(e);
        }
        Ok(events)
    }

    fn dispatch_inner(
        &mut self,
        command: Command,
        emit: &mut dyn FnMut(&Event),
    ) -> Result<Vec<Event>, EngineError> {
        match command {
            Command::AutopilotTick { repo } => {
                return self.autopilot_blocking(&repo, emit);
            }
            // Sign-in commands change no board state: they only talk to the auth service.
            Command::StartGithubLogin => {
                return Ok(vec![Event::GithubLoginStarted { login: self.auth.start()? }]);
            }
            Command::PollGithubLogin => {
                return Ok(vec![Event::GithubLoginPolled { poll: self.auth.poll()? }]);
            }
            Command::CancelGithubLogin => {
                self.auth.cancel();
                return Ok(vec![]);
            }
            Command::SignOutGithub => {
                self.auth.sign_out()?;
                return Ok(vec![Event::GithubSignedOut]);
            }
            Command::StartRun { card, repo, prompt } => {
                return self.run_blocking(card, &repo, prompt, false, emit);
            }
            Command::ResumeRun { card, repo } => {
                return self.run_blocking(card, &repo, None, true, emit);
            }
            Command::PlanCard { card, repo } => {
                return self.plan_blocking(card, &repo, emit);
            }
            Command::RunBuilder { repo } => {
                return self.run_builder(&repo, emit);
            }
            Command::RunProving { card, repo } => {
                return self.proving_blocking(card, &repo, emit);
            }
            Command::RunRetroNow { repo } => {
                return self.retro_blocking(&repo, false, emit);
            }
            Command::Tick { repo } => {
                return self.retro_blocking(&repo, true, emit);
            }
            Command::ShipApprovedProposals { retro, repo } => {
                return self.ship_blocking(retro, &repo, emit);
            }
            _ => {}
        }
        let mut next = self.state.clone();
        let events = self.apply(&mut next, command)?;
        Self::refresh_derived(&mut next);
        self.ports.store.save(&next)?;
        self.state = next;
        for e in &events {
            emit(e);
        }
        Ok(events)
    }

    pub(crate) fn apply(&mut self, next: &mut BoardState, command: Command) -> Result<Vec<Event>, EngineError> {
        match command {
            Command::DecideGate { card, decision } => {
                let waiting = next.gates.get_mut(&card).and_then(|g| g.pending.take().map(|p| (g, p)));
                let Some((gates, pending)) = waiting else {
                    return Err(EngineError::Invalid(format!(
                        "there is nothing waiting for a decision on card #{card}"
                    )));
                };
                let action = pending.action.clone();
                let text = match &decision {
                    GateDecision::ApproveOnce => {
                        if let Some(gate) = pending.gate {
                            gates.grants.push(Grant { gate, action: Some(action.clone()) });
                        }
                        gates.notes.push(format!("The founder approved this once. You may run it now: {action}"));
                        format!("You approved once: {action}")
                    }
                    GateDecision::ApproveForCard => {
                        if let Some(gate) = pending.gate {
                            gates.grants.push(Grant { gate, action: None });
                        }
                        gates.notes.push(format!(
                            "The founder approved this kind of action for the rest of this card. You may run it now: {action}"
                        ));
                        format!(
                            "You approved for this card ({}): {action}",
                            pending.gate.map(Gate::label).unwrap_or("guard")
                        )
                    }
                    GateDecision::Deny { note } => {
                        let note = if note.trim().is_empty() { "No reason given.".to_string() } else { note.trim().to_string() };
                        gates.denied.push(DeniedAction { action: action.clone(), note: note.clone() });
                        gates.notes.push(format!(
                            "The founder denied this and said: {note}. Do not try it again; find another way. The action: {action}"
                        ));
                        format!("You denied: {action}. Note: {note}")
                    }
                };
                if let Some(c) = next.cards.iter_mut().find(|c| c.id == card) {
                    c.status = Status::Idle;
                }
                if let Some(r) = next.runs.get_mut(&card) {
                    r.state = RunState::Stopped;
                    r.reason = Some("Your decision is recorded. Resume to continue.".into());
                }
                self.record(next, card, TimelineKind::GateDecision, text);
                Ok(vec![Event::GateDecided { card, decision }])
            }
            Command::MoveCard { card, to, by } => {
                let at = self.ports.clock.now_unix();
                let ready_now: Vec<CardId> = crate::plans::ordered_ready(next).iter().map(|c| c.id).collect();
                let unproved = crate::proving::unproved_criteria(next, card);
                let has_pr = crate::pr::pull_request_of(next, card).is_some();
                let Some(c) = next.cards.iter_mut().find(|c| c.id == card) else {
                    return Err(EngineError::Invalid(format!("card #{card} is not on the board")));
                };
                let from = c.phase;
                if from == to {
                    return Err(EngineError::Invalid(format!("card #{card} is already in {to:?}")));
                }
                let plan_approved = next.plans.get(&card).is_some_and(|p| p.state == PlanState::Approved);
                let refusal = if by == Mover::Agent {
                    agent_refusal(from, to)
                } else if to == Phase::Shipped && has_pr {
                    Some("Shipping happens by merging the pull request. Fix: use Merge on the Review card.".to_string())
                } else if (from, to) == (Phase::Planning, Phase::Ready) && !plan_approved {
                    Some("Planning to Ready is the plan approval gate: approve the plan on the card (or plan it first)".to_string())
                } else if (from, to) == (Phase::Proving, Phase::Review) && !unproved.is_empty() {
                    Some(format!(
                        "Criteria {} are not proved. Fix: prove them with evidence, mark them not applicable, or use Send to review with explicit approval of the unproved criteria.",
                        unproved.iter().map(u32::to_string).collect::<Vec<_>>().join(", ")
                    ))
                } else {
                    None
                };
                let timeline = next.timelines.entry(card).or_default();
                if let Some(reason) = refusal {
                    timeline.push(TimelineEntry {
                        at,
                        kind: TimelineKind::MoveRefused { from, to, by, reason: reason.clone() },
                        text: reason.clone(),
                        delivered: false,
                    });
                    return Ok(vec![Event::MoveRefused { card, from, to, reason }]);
                }
                c.phase = to;
                c.status = Status::Idle;
                if from == Phase::Proving && by == Mover::Founder {
                    // The founder took over: the retry count and any stop reason start fresh.
                    if let Some(p) = next.proving.get_mut(&card) {
                        p.retries_used = 0;
                        p.stopped = None;
                    }
                }
                if to == Phase::Ready {
                    next.ready_order = ready_now;
                    next.ready_order.retain(|id| *id != card);
                    next.ready_order.push(card);
                }
                timeline.push(TimelineEntry {
                    at,
                    kind: TimelineKind::Moved { from, to, by },
                    text: format!("Moved from {from:?} to {to:?}"),
                    delivered: false,
                });
                Ok(vec![Event::CardMoved { card, from, to, by }])
            }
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
            Command::SetCriterion { card, number, state, evidence } => {
                if !next.cards.iter().any(|c| c.id == card) {
                    return Err(Self::no_card(card));
                }
                let body = next.github.issues.get(&card).map(|m| m.body.clone()).unwrap_or_default();
                if number == 0 || number as usize > parse_criteria(&body).len() {
                    return Err(EngineError::Invalid(format!(
                        "criterion {number} does not exist on card #{card}. Fix: pick a number from the list on the card page."
                    )));
                }
                let evidence = evidence.map(|e| e.trim().to_string()).filter(|e| !e.is_empty());
                if state == CriterionState::Proved && evidence.is_none() {
                    return Err(EngineError::Invalid(format!(
                        "criterion {number} cannot be proved without evidence. Fix: link the proof (a check log, a screenshot, a metric) or mark it unproved."
                    )));
                }
                let note = match &evidence {
                    Some(link) => format!("Criterion {number} marked {} ({link})", state.label()),
                    None => format!("Criterion {number} marked {}", state.label()),
                };
                next.criteria.entry(card).or_default().insert(number, CriterionProgress { state, evidence });
                self.record(next, card, TimelineKind::CriterionUpdated, note);
                Ok(vec![])
            }
            Command::AddComment { card, text } => {
                if !next.cards.iter().any(|c| c.id == card) {
                    return Err(Self::no_card(card));
                }
                let text = text.trim().to_string();
                if text.is_empty() {
                    return Err(EngineError::Invalid("a comment is empty. Fix: write the update or instruction first.".into()));
                }
                self.record(next, card, TimelineKind::Comment, text);
                Ok(vec![Event::CommentAdded { card, at: self.ports.clock.now_unix() }])
            }
            Command::MarkCommentsDelivered { card } => {
                if !next.cards.iter().any(|c| c.id == card) {
                    return Err(Self::no_card(card));
                }
                let mut n = 0;
                for e in next.timelines.entry(card).or_default().iter_mut() {
                    if e.kind == TimelineKind::Comment && !e.delivered {
                        e.delivered = true;
                        n += 1;
                    }
                }
                if n > 0 {
                    self.record(next, card, TimelineKind::CommentsDelivered, format!("{n} comment(s) passed to the agent"));
                }
                Ok(vec![])
            }
            Command::CarryTickets { review, tickets } => {
                if !next.cards.iter().any(|c| c.id == review) {
                    return Err(Self::no_card(review));
                }
                for t in &tickets {
                    if *t == review {
                        return Err(EngineError::Invalid("a review card cannot carry itself. Fix: list only the tickets in the pull request.".into()));
                    }
                    if !next.cards.iter().any(|c| c.id == *t) {
                        return Err(Self::no_card(*t));
                    }
                }
                let list = next.carries.entry(review).or_default();
                for t in tickets {
                    if !list.contains(&t) {
                        list.push(t);
                    }
                }
                if let Some(c) = next.cards.iter_mut().find(|c| c.id == review) {
                    c.kind = CardKind::Review;
                }
                Ok(vec![])
            }
            Command::TeardownRun { card, repo } => self.teardown(next, card, &repo),
            Command::StartRun { .. }
            | Command::ResumeRun { .. }
            | Command::PlanCard { .. }
            | Command::RunProving { .. }
            | Command::RunRetroNow { .. }
            | Command::Tick { .. }
            | Command::ShipApprovedProposals { .. }
            | Command::AutopilotTick { .. }
            | Command::RunBuilder { .. } => unreachable!("handled in dispatch_with"),
            Command::SetAutopilot { repo, enabled } => self.set_autopilot(next, &repo, enabled),
            Command::AddProposal { retro, proposal } => self.add_proposal(next, retro, proposal),
            Command::ApproveProposal { retro, number } => self.approve_proposal(next, retro, number),
            Command::RejectProposal { retro, number } => self.reject_proposal(next, retro, number),
            Command::SendToReview { card, approve_unproved } => self.send_to_review(next, card, approve_unproved),
            Command::OpenPullRequest { card, repo } => self.open_pull_request(next, card, &repo),
            Command::ApproveMergeGate { card } => self.approve_merge_gate(next, card),
            Command::MergePullRequest { card, repo } => self.merge_pull_request(next, card, &repo),
            Command::UpdatePullRequest { card, repo } => self.update_pull_request(next, card, &repo),
            Command::ApprovePlan { card } => self.approve_plan(next, card),
            Command::DenyPlan { card, note } => self.deny_plan(next, card, &note),
            Command::MoveInReady { card, direction } => Self::move_in_ready(next, card, direction),
            Command::CaptureIdea { title } => {
                let title = title.trim().to_string();
                if title.is_empty() {
                    return Err(EngineError::Invalid("an idea needs a title".into()));
                }
                self.ensure_connected(next)?;
                let id = self.ports.github.create_issue(&title)?;
                if next.github.repo.is_some() {
                    next.github.issues.insert(id, IssueMirror::default());
                }
                let card = Card {
                    id,
                    title,
                    phase: Phase::Inbox,
                    status: Status::Idle,
                    kind: CardKind::Idea,
                    created_at: self.ports.clock.now_unix(),
                };
                next.cards.push(card.clone());
                self.record(next, id, TimelineKind::Captured, "Captured as an idea");
                Ok(vec![Event::CardCaptured { card }])
            }
            Command::ConnectRepo { repo } => {
                let repo = repo.trim().to_string();
                let mut parts = repo.split('/');
                let valid = matches!((parts.next(), parts.next(), parts.next()),
                    (Some(o), Some(n), None) if !o.is_empty() && !n.is_empty());
                if !valid {
                    return Err(EngineError::Invalid(
                        "a repo is written owner/name, for example me/app".into(),
                    ));
                }
                self.ports.github.connect(&repo)?;
                self.connected = true;
                next.github.repo = Some(repo.clone());
                next.github.etag = None;
                Ok(vec![Event::RepoConnected { repo }])
            }
            Command::SetGithubClientId { client_id } => {
                let id = Some(client_id.trim().to_string()).filter(|s| !s.is_empty());
                next.github.client_id = id.clone();
                self.auth.set_saved_client_id(id.clone());
                Ok(vec![Event::GithubClientIdSaved { saved: id.is_some() }])
            }
            Command::Sync => self.sync(next),
            Command::SetBody { card, body } => {
                let mirror = Self::mirror_mut(next, card)?;
                mirror.body = body.clone();
                next.github.outbox.retain(|w| !matches!(w, Write::SetBody { issue, .. } if *issue == card));
                next.github.outbox.push(Write::SetBody { issue: card, body });
                Ok(vec![])
            }
            Command::AddLabel { card, label } => {
                let mirror = Self::mirror_mut(next, card)?;
                if !mirror.labels.contains(&label) {
                    mirror.labels.push(label.clone());
                }
                next.github.outbox.push(Write::AddLabel { issue: card, label });
                Ok(vec![])
            }
            Command::PromoteToTicket { card, criteria } => {
                let criteria: Vec<String> =
                    criteria.iter().map(|c| c.trim().to_string()).filter(|c| !c.is_empty()).collect();
                if criteria.is_empty() {
                    return Err(EngineError::Invalid(
                        "a ticket needs at least one acceptance criterion".into(),
                    ));
                }
                let is_idea = next.cards.iter().any(|c| c.id == card && c.kind == CardKind::Idea);
                if !is_idea {
                    return Err(EngineError::Invalid("only an idea can be promoted".into()));
                }
                let mirror = Self::mirror_mut(next, card)?;
                let list: Vec<String> =
                    criteria.iter().enumerate().map(|(i, c)| format!("{}. {c}", i + 1)).collect();
                let section = format!("## Acceptance criteria\n{}", list.join("\n"));
                mirror.body =
                    if mirror.body.trim().is_empty() { section } else { format!("{}\n\n{section}", mirror.body.trim_end()) };
                let body = mirror.body.clone();
                next.github.outbox.retain(|w| !matches!(w, Write::SetBody { issue, .. } if *issue == card));
                next.github.outbox.push(Write::SetBody { issue: card, body });
                let c = next.cards.iter_mut().find(|c| c.id == card).expect("checked above");
                c.kind = CardKind::Ticket;
                c.phase = Phase::Planning;
                self.record(next, card, TimelineKind::Promoted, "Promoted to a ticket");
                Ok(vec![])
            }
            Command::AddSubIssue { parent, child } => {
                if parent == child {
                    return Err(EngineError::Invalid("a card cannot be its own parent".into()));
                }
                Self::mirror_mut(next, parent)?;
                let m = Self::mirror_mut(next, child)?;
                if m.parent != Some(parent) {
                    m.parent = Some(parent);
                    next.github.outbox.push(Write::AddSubIssue { parent, child });
                }
                Ok(vec![])
            }
            Command::AddBlockedBy { card, blocker } => {
                if card == blocker {
                    return Err(EngineError::Invalid("a card cannot block itself".into()));
                }
                Self::mirror_mut(next, blocker)?;
                let m = Self::mirror_mut(next, card)?;
                if !m.blocked_by.contains(&blocker) {
                    m.blocked_by.push(blocker);
                    next.github.outbox.push(Write::AddBlockedBy { issue: card, blocker });
                }
                Ok(vec![])
            }
            Command::ResolveBodyConflict { card, keep } => {
                let mirror = Self::mirror_mut(next, card)?;
                let Some(theirs) = mirror.body_conflict.take() else {
                    return Err(EngineError::Invalid("that card has no body conflict".into()));
                };
                if keep == BodyChoice::GitHub {
                    mirror.body = theirs;
                } else {
                    let body = mirror.body.clone();
                    next.github.outbox.push(Write::SetBody { issue: card, body });
                }
                Ok(vec![])
            }
            // Answered in `dispatch_inner` before any state is cloned.
            Command::StartGithubLogin
            | Command::PollGithubLogin
            | Command::CancelGithubLogin
            | Command::SignOutGithub => Ok(vec![]),
        }
    }

    /// GitHub's database id for an issue; unknown until a pull has seen it.
    fn database_id(next: &BoardState, issue: CardId) -> Result<u64, EngineError> {
        match next.github.issues.get(&issue).map(|m| m.database_id) {
            Some(id) if id != 0 => Ok(id),
            _ => Err(EngineError::GitHub(format!(
                "issue #{issue} has no GitHub id yet; it is read on the next pull"
            ))),
        }
    }

    /// Recompute what follows from the mirror: parents become Specs, and a card with an open
    /// blocker is blocked until the blocker closes.
    fn refresh_derived(next: &mut BoardState) {
        let parents: Vec<CardId> = next.github.issues.values().filter_map(|m| m.parent).collect();
        let github = &next.github;
        let blocker_open = |b: &CardId| {
            let state = github.issue_states.get(b).or_else(|| github.issues.get(b).map(|m| &m.state));
            state != Some(&IssueState::Closed)
        };
        for card in next.cards.iter_mut() {
            if parents.contains(&card.id) {
                card.kind = CardKind::Spec;
            }
            if card.kind == CardKind::Spec {
                continue;
            }
            let open = github.issues.get(&card.id).is_some_and(|m| m.blocked_by.iter().any(blocker_open));
            match (open, card.status) {
                (true, Status::Idle) => card.status = Status::Blocked,
                (false, Status::Blocked) => card.status = Status::Idle,
                _ => {}
            }
        }
    }

    fn mirror_mut(next: &mut BoardState, card: CardId) -> Result<&mut IssueMirror, EngineError> {
        next.github
            .issues
            .get_mut(&card)
            .ok_or_else(|| EngineError::Invalid("that card has no GitHub issue to edit".into()))
    }

    /// Point the adapter at the saved repo once per run (also checks the `gh` login).
    pub(crate) fn ensure_connected(&mut self, next: &BoardState) -> Result<(), EngineError> {
        if let (Some(repo), false) = (&next.github.repo, self.connected) {
            self.ports.github.connect(repo)?;
            self.connected = true;
        }
        Ok(())
    }

    /// One pull: fetch if changed, import `inbox` issues, merge field by field, then send
    /// pending writes one at a time. A failed write stops the run and leaves the rest queued.
    fn sync(&mut self, next: &mut BoardState) -> Result<Vec<Event>, EngineError> {
        if next.github.repo.is_none() {
            return Err(EngineError::Invalid("connect a GitHub repo first".into()));
        }
        self.ensure_connected(next)?;
        let list = self.ports.github.list_issues(next.github.etag.as_deref())?;
        let mut events = vec![];
        let mut imported = 0;

        if let IssueList::Modified { etag, issues } = list {
            next.github.issue_states = issues.iter().map(|i| (i.number, i.state)).collect();
            let remotes = issues.clone();
            for remote in issues {
                let id = remote.number;
                let labels: Vec<String> =
                    remote.labels.iter().filter(|l| *l != INBOX_LABEL).cloned().collect();
                if let Some(card) = next.cards.iter_mut().find(|c| c.id == id) {
                    card.title = remote.title.clone();
                    let mirror = next.github.issues.entry(id).or_insert_with(|| IssueMirror {
                        body: remote.body.clone(),
                        synced_body: remote.body.clone(),
                        ..Default::default()
                    });
                    // GitHub wins open or closed.
                    mirror.state = remote.state;
                    mirror.database_id = remote.id;
                    // Edges: GitHub's view, plus any local edge still waiting in the outbox.
                    let pending_parent = next.github.outbox.iter().find_map(|w| match w {
                        Write::AddSubIssue { parent, child } if *child == id => Some(*parent),
                        _ => None,
                    });
                    mirror.parent = pending_parent.or(remote.parent);
                    let mut blockers = remote.blocked_by.clone();
                    for w in &next.github.outbox {
                        if let Write::AddBlockedBy { issue, blocker } = w {
                            if *issue == id && !blockers.contains(blocker) {
                                blockers.push(*blocker);
                            }
                        }
                    }
                    mirror.blocked_by = blockers;
                    // Labels are unioned; local additions are pushed by the outbox.
                    for l in labels {
                        if !mirror.labels.contains(&l) {
                            mirror.labels.push(l);
                        }
                    }
                    // Body text is never merged. If only one side changed, that side wins.
                    if remote.body != mirror.synced_body {
                        let board_changed = mirror.body != mirror.synced_body;
                        mirror.synced_body = remote.body.clone();
                        next.github
                            .outbox
                            .retain(|w| !matches!(w, Write::SetBody { issue, .. } if *issue == id));
                        if !board_changed || mirror.body == remote.body {
                            mirror.body = remote.body.clone();
                        } else {
                            mirror.body_conflict = Some(remote.body.clone());
                            events.push(Event::BodyConflictFlagged { card: id });
                        }
                    }
                } else if remote.labels.iter().any(|l| l == INBOX_LABEL) {
                    let card = Card {
                        id,
                        title: remote.title.clone(),
                        phase: Phase::Inbox,
                        status: Status::Idle,
                        kind: CardKind::Idea,
                        created_at: self.ports.clock.now_unix(),
                    };
                    next.cards.push(card.clone());
                    next.github.issues.insert(
                        id,
                        IssueMirror {
                            database_id: remote.id,
                            parent: remote.parent,
                            blocked_by: remote.blocked_by.clone(),
                            state: remote.state,
                            labels,
                            body: remote.body.clone(),
                            synced_body: remote.body,
                            body_conflict: None,
                        },
                    );
                    next.github.outbox.push(Write::RemoveLabel { issue: id, label: INBOX_LABEL.into() });
                    self.record(next, id, TimelineKind::Imported, "Imported from GitHub as an idea");
                    events.push(Event::IdeaImported { card });
                    imported += 1;
                }
            }
            // A parent of a card that is not a card yet is a Spec: keep it for its rollup.
            let parents: Vec<CardId> =
                next.github.issues.values().filter_map(|m| m.parent).collect();
            for p in parents {
                if next.cards.iter().any(|c| c.id == p) {
                    continue;
                }
                if let Some(remote) = remotes.iter().find(|r| r.number == p) {
                    next.cards.push(Card {
                        id: p,
                        title: remote.title.clone(),
                        phase: Phase::Inbox,
                        status: Status::Idle,
                        kind: CardKind::Spec,
                        created_at: self.ports.clock.now_unix(),
                    });
                    next.github.issues.insert(
                        p,
                        IssueMirror {
                            database_id: remote.id,
                            state: remote.state,
                            labels: remote.labels.iter().filter(|l| *l != INBOX_LABEL).cloned().collect(),
                            body: remote.body.clone(),
                            synced_body: remote.body.clone(),
                            ..Default::default()
                        },
                    );
                }
            }
            next.github.etag = etag;
        }

        let mut error = None;
        while let Some(write) = next.github.outbox.first().cloned() {
            let sent = match &write {
                Write::AddLabel { issue, label } => self.ports.github.add_label(*issue, label),
                Write::RemoveLabel { issue, label } => self.ports.github.remove_label(*issue, label),
                Write::SetBody { issue, body } => self.ports.github.set_body(*issue, body),
                Write::AddSubIssue { parent, child } => {
                    Self::database_id(next, *child).and_then(|id| self.ports.github.add_sub_issue(*parent, id))
                }
                Write::AddBlockedBy { issue, blocker } => Self::database_id(next, *blocker)
                    .and_then(|id| self.ports.github.add_blocked_by(*issue, id)),
                Write::CloseIssue { issue } => self.ports.github.close_issue(*issue),
            };
            match sent {
                Ok(()) => {
                    next.github.outbox.remove(0);
                    if let Write::SetBody { issue, body } = write {
                        if let Some(m) = next.github.issues.get_mut(&issue) {
                            m.synced_body = body;
                        }
                    }
                }
                Err(e) => {
                    error = Some(e.to_string());
                    break;
                }
            }
        }
        events.push(Event::Synced { imported, pending_writes: next.github.outbox.len(), error });
        Ok(events)
    }
}

/// The criteria under an "Acceptance criteria" heading: numbered items or checkbox bullets,
/// until the next heading. Numbers are positions, starting at 1.
pub(crate) fn parse_criteria(body: &str) -> Vec<String> {
    let mut out = vec![];
    let mut inside = false;
    for line in body.lines() {
        let t = line.trim();
        if t.starts_with('#') {
            inside = t.trim_start_matches('#').trim().eq_ignore_ascii_case("acceptance criteria");
            continue;
        }
        if !inside {
            continue;
        }
        let text = if let Some(r) = t.strip_prefix("- [ ]").or_else(|| t.strip_prefix("- [x]")).or_else(|| t.strip_prefix("- [X]")) {
            Some(r)
        } else {
            let digits = t.chars().take_while(|c| c.is_ascii_digit()).count();
            if digits > 0 { t[digits..].strip_prefix(". ").or_else(|| t[digits..].strip_prefix(") ")) } else { None }
        };
        if let Some(text) = text.map(str::trim).filter(|x| !x.is_empty()) {
            out.push(text.to_string());
        }
    }
    out
}
