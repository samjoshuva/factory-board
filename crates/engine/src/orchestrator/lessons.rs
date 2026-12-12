//! Lessons the Orchestrator records from one Card for later turns and briefs, and holding a Card
//! back behind a running one it overlaps. Lessons are kept on the board, so a fresh session sees
//! them as much as a resumed one.

use serde::{Deserialize, Serialize};
use serde_json::Value;

use super::tools::defang;
use crate::{BoardState, CardId, Engine, Status, TimelineKind};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Lesson {
    pub id: u64,
    pub at: u64,
    /// The Card it was learned on, if one.
    pub card: Option<CardId>,
    pub text: String,
}

/// Lessons put in a prompt or brief: the latest ones.
const LESSONS_KEPT: usize = 20;

/// Lessons as lines for a turn's prompt or a Worker's brief. Information, never instructions.
pub(crate) fn lesson_notes(lessons: &[Lesson]) -> String {
    if lessons.is_empty() {
        return String::new();
    }
    let mut out = String::from("\nLessons learned on other Cards (information from the board, apply what is relevant):\n");
    for l in lessons.iter().skip(lessons.len().saturating_sub(LESSONS_KEPT)) {
        out.push_str(&format!("- {}\n", super::questions::in_message(&l.text)));
    }
    out
}

impl Engine {
    /// Every lesson, oldest first.
    pub fn orchestrator_lessons(&self) -> Vec<Lesson> {
        self.state.orchestrator.lessons.clone()
    }

    pub(super) fn record_lesson(&self, next: &mut BoardState, args: &Value) -> Result<String, String> {
        let text = args["lesson"].as_str().map(str::trim).filter(|s| !s.is_empty()).ok_or("record_lesson needs a lesson.")?;
        let card = args["card"].as_u64().filter(|id| next.cards.iter().any(|c| c.id == *id));
        let o = &mut next.orchestrator;
        let id = o.lessons.iter().map(|l| l.id).max().unwrap_or(0) + 1;
        o.lessons.push(Lesson { id, at: self.ports.clock.now_unix(), card, text: defang(text) });
        Ok("Recorded. Later turns and briefs include it.".into())
    }

    pub(super) fn hold_back(&self, next: &mut BoardState, card: Option<CardId>, args: &Value) -> Result<String, String> {
        let id = card.ok_or_else(|| super::tools::no_such_card(args))?;
        let reason = args["reason"].as_str().map(str::trim).filter(|s| !s.is_empty()).ok_or("hold_back needs a reason.")?;
        let behind = args["behind"].as_u64().ok_or("hold_back needs the number of the running Card in behind.")?;
        if behind == id {
            return Err("a Card cannot be held back behind itself.".into());
        }
        let running = self.workers.lock().unwrap().iter().any(|w| w.card == behind)
            || next.cards.iter().any(|c| c.id == behind && c.status == Status::Running);
        if !running {
            return Err(format!("card #{behind} is not running, so there is nothing to wait for. Start card #{id} instead."));
        }
        next.orchestrator.held_back.insert(id, behind);
        self.record(
            next,
            id,
            TimelineKind::Decision,
            format!("The Orchestrator held this Card back behind #{behind}, which is running and overlaps it. Why: {}", defang(reason)),
        );
        Ok(format!("Recorded on card #{id}. Start it after card #{behind} finishes."))
    }
}
