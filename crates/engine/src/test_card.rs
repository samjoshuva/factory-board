//! A test Card: a person tries a Workflow end to end before it counts. It is a Ticket in the
//! Inbox that follows the Workflow they chose through every phase, by the same commands as any
//! Card. Delivery is skipped: no pull request is opened, nothing is merged, no issue is created
//! or closed, nothing is written to GitHub. It is left out of Activity, and removing it cleans
//! up its worktree, its proof and its records. Which phase delivers is decided by Step type, as
//! everywhere else; no phase name is read here.

use serde::{Deserialize, Serialize};

use crate::placement::{Dest, Placement, Stage};
use crate::{
    BoardState, Card, CardId, CardKind, Engine, EngineError, Event, IssueMirror, IssueState, Mover, Phase, Status,
    TimelineKind, Write,
};

/// Test Cards live in their own id space, above the ids of Cards captured before a repo was connected.
pub const TEST_ID_BASE: CardId = 2_000_000_000_000;

/// The mark on a test Card: the Workflow it was made to try.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TestCard {
    pub workflow: String,
}

const BODY: &str = "A test Card. It tries this Workflow end to end and delivers nothing.\n\n## Acceptance criteria\n\n1. The Card moves through every phase of the Workflow\n";

impl Engine {
    pub(crate) fn start_test_card(&self, next: &mut BoardState, repo: &str, workflow: &str) -> Result<Vec<Event>, EngineError> {
        let file = self.project_workflows(repo)?;
        let Some(flow) = file.workflows.get(workflow) else {
            return Err(EngineError::Invalid(format!(
                "there is no Workflow called {workflow} in this project. Fix: choose one of: {}.",
                file.workflows.keys().cloned().collect::<Vec<_>>().join(", ")
            )));
        };
        let id = next.test_cards.keys().max().map(|m| m + 1).unwrap_or(TEST_ID_BASE);
        let card = Card {
            id,
            title: format!("Test: {workflow}"),
            phase: Phase::inbox(),
            waiting: false,
            status: Status::Idle,
            kind: CardKind::Ticket,
            created_at: self.ports.clock.now_unix(),
        };
        next.cards.push(card.clone());
        next.github.issues.insert(
            id,
            IssueMirror { body: BODY.into(), synced_body: BODY.into(), state: IssueState::Open, ..Default::default() },
        );
        next.workflows.insert(workflow.to_string(), flow.clone());
        next.placements.insert(
            id,
            Placement { workflow: workflow.to_string(), phase: Phase::inbox().to_string(), step: None, waiting: false, pinned: None, pinned_skills: Default::default(), skills_read: false, pinned_instructions: None },
        );
        next.test_cards.insert(id, TestCard { workflow: workflow.to_string() });
        self.record(next, id, TimelineKind::Captured, format!("Test Card for the {workflow} Workflow. Nothing it does is delivered."));
        Ok(vec![Event::TestCardStarted { card, workflow: workflow.to_string() }])
    }

    /// A test Card reached a delivery. Nothing is pushed, merged or closed; the Card is brought to
    /// Done so the Workflow is seen to the end.
    pub(crate) fn skip_delivery(&self, next: &mut BoardState, card: CardId) -> Result<Vec<Event>, EngineError> {
        let Some(c) = next.cards.iter().find(|c| c.id == card).cloned() else {
            return Err(Self::no_card(card));
        };
        if next.stage_of(&c) != Stage::Review {
            return Err(EngineError::Invalid(format!(
                "test card #{card} is not waiting for delivery. Fix: move it to the approval phase first."
            )));
        }
        self.record(
            next,
            card,
            TimelineKind::DeliverySkipped,
            "Test Card: nothing was delivered. No pull request was opened, nothing was merged or sent.",
        );
        let from = c.phase.clone();
        next.put_card(card, &Dest { phase: Phase::done(), waiting: false });
        if let Some(c) = next.cards.iter_mut().find(|c| c.id == card) {
            c.status = Status::Idle;
        }
        self.record(
            next,
            card,
            TimelineKind::Moved { from: from.clone(), to: Phase::done(), by: Mover::Founder },
            format!("Moved from {from} to Done"),
        );
        Ok(vec![
            Event::DeliverySkipped { card },
            Event::CardMoved { card, from, to: Phase::done(), by: Mover::Founder },
        ])
    }

    pub(crate) fn remove_test_card(&mut self, next: &mut BoardState, card: CardId, repo: &str) -> Result<Vec<Event>, EngineError> {
        if !next.test_cards.contains_key(&card) {
            return Err(EngineError::Invalid(format!("card #{card} is not a test Card, so it cannot be removed this way")));
        }
        if next.runs.get(&card).is_some_and(|r| r.worktree.is_some()) {
            self.teardown(next, card, repo)?;
        }
        self.ports.proof.remove(card)?;
        next.cards.retain(|c| c.id != card);
        next.test_cards.remove(&card);
        next.placements.remove(&card);
        next.timelines.remove(&card);
        next.runs.remove(&card);
        next.gates.remove(&card);
        next.criteria.remove(&card);
        next.carries.remove(&card);
        next.plans.remove(&card);
        next.proving.remove(&card);
        next.return_counts.remove(&card);
        next.pull_requests.remove(&card);
        next.merge_approvals.remove(&card);
        next.cap_overrides.remove(&card);
        next.waiting_order.retain(|c| *c != card);
        next.ledger.retain(|l| l.card != card);
        next.github.issues.remove(&card);
        next.github.issue_states.remove(&card);
        next.github.issue_labels.remove(&card);
        next.github.local_cards.retain(|c| *c != card);
        next.github.outbox.retain(|w| !write_is_for(w, card));
        Ok(vec![Event::TestCardRemoved { card }])
    }
}

/// Whether a queued GitHub write names this Card.
fn write_is_for(w: &Write, card: CardId) -> bool {
    match w {
        Write::AddLabel { issue, .. } | Write::RemoveLabel { issue, .. } | Write::SetBody { issue, .. } | Write::CloseIssue { issue } | Write::ReopenIssue { issue } => {
            *issue == card
        }
        Write::AddSubIssue { parent, child } => *parent == card || *child == card,
        Write::AddBlockedBy { issue, blocker } => *issue == card || *blocker == card,
    }
}
