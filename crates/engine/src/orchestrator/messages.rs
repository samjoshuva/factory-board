//! What the founder says to the Orchestrator, and what it says back.
//!
//! An instruction ("do the login work first") is recorded, wakes the Orchestrator and is part of
//! every later turn's prompt, so a fresh session honours it as much as a resumed one. Asking what is
//! stuck is answered at once from the board (each stuck Card with its reason) and also wakes it. These
//! are recorded messages, not a chat: nothing here waits on a reply.

use serde::{Deserialize, Serialize};
use serde_json::Value;

use super::tools::defang;
use crate::placement::Stage;
use crate::{BoardState, CardId, Engine, EngineError, Event, Status};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MessageFrom {
    Founder,
    Orchestrator,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MessageKind {
    /// A standing instruction.
    Instruction,
    /// The founder asked what is stuck.
    Ask,
    /// An answer: the board's own to an Ask, or the Orchestrator's.
    Reply,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct OrchestratorMessage {
    pub id: u64,
    pub at: u64,
    pub from: MessageFrom,
    pub kind: MessageKind,
    pub text: String,
}

/// A Card that cannot go on by itself, and why.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct StuckCard {
    pub card: CardId,
    pub title: String,
    pub status: Status,
    pub reason: String,
}

/// Instructions put in a prompt: the latest ones, which is all a person gives in practice.
const INSTRUCTIONS_KEPT: usize = 20;

/// Standing instructions as lines for the Orchestrator's prompt.
pub(crate) fn instruction_notes(messages: &[OrchestratorMessage]) -> String {
    let given: Vec<&OrchestratorMessage> = messages.iter().filter(|m| m.kind == MessageKind::Instruction).collect();
    if given.is_empty() {
        return String::new();
    }
    let mut out = String::from("\nStanding instructions from the founder (act on them in every turn until a later one replaces them):\n");
    for m in given.iter().skip(given.len().saturating_sub(INSTRUCTIONS_KEPT)) {
        out.push_str(&format!("- {}\n", super::questions::in_message(&m.text)));
    }
    out
}

impl Engine {
    /// Every message, oldest first.
    pub fn orchestrator_messages(&self) -> Vec<OrchestratorMessage> {
        self.state.orchestrator.messages.clone()
    }

    /// The Cards that cannot go on by themselves, each with its reason.
    pub fn stuck_cards(&self) -> Vec<StuckCard> {
        stuck(&self.state)
    }

    fn say(&self, next: &mut BoardState, from: MessageFrom, kind: MessageKind, text: String) {
        let id = next.orchestrator.messages.iter().map(|m| m.id).max().unwrap_or(0) + 1;
        next.orchestrator.messages.push(OrchestratorMessage { id, at: self.ports.clock.now_unix(), from, kind, text });
    }

    pub(crate) fn send_instruction(&self, next: &mut BoardState, text: &str) -> Result<Vec<Event>, EngineError> {
        let text = text.trim();
        if text.is_empty() {
            return Err(EngineError::Invalid("an instruction is empty. Fix: write the instruction first.".into()));
        }
        self.say(next, MessageFrom::Founder, MessageKind::Instruction, text.to_string());
        self.wake_for(next, "The founder gave you a new standing instruction; see the list above.".into(), true);
        Ok(vec![Event::InstructionRecorded])
    }

    pub(crate) fn ask_what_is_stuck(&self, next: &mut BoardState) -> Result<Vec<Event>, EngineError> {
        self.say(next, MessageFrom::Founder, MessageKind::Ask, "What is stuck, and why?".into());
        let stuck = stuck(next);
        self.say(next, MessageFrom::Orchestrator, MessageKind::Reply, describe(&stuck));
        self.wake_for(next, "The founder asked what is stuck. The board has already answered; add to it with reply_to_founder if you know more.".into(), true);
        Ok(vec![Event::StuckReported { stuck }])
    }

    pub(super) fn read_stuck(&self, next: &BoardState) -> String {
        serde_json::to_string(&stuck(next)).unwrap_or_default()
    }

    /// Its own words to the founder, kept on the board.
    pub(super) fn reply(&self, next: &mut BoardState, text: &str) {
        self.say(next, MessageFrom::Orchestrator, MessageKind::Reply, defang(text.trim()));
    }

    pub(super) fn reply_to_founder(&self, next: &mut BoardState, args: &Value) -> Result<String, String> {
        let text = args["text"].as_str().map(str::trim).filter(|s| !s.is_empty()).ok_or("reply_to_founder needs a text.")?;
        self.reply(next, text);
        next.orchestrator.replied = true;
        Ok("Recorded. The founder sees it on the board.".into())
    }
}

fn describe(stuck: &[StuckCard]) -> String {
    if stuck.is_empty() {
        return "Nothing is stuck.".into();
    }
    let lines: Vec<String> = stuck.iter().map(|s| format!("#{} {}: {}", s.card, s.title, s.reason)).collect();
    format!("{} stuck. {}", stuck.len(), lines.join(" | "))
}

fn open_blockers(state: &BoardState, card: CardId) -> Vec<CardId> {
    let github = &state.github;
    let Some(meta) = github.issues.get(&card) else { return vec![] };
    let closed = |b: &CardId| {
        github.issue_states.get(b).or_else(|| github.issues.get(b).map(|m| &m.state)) == Some(&crate::IssueState::Closed)
    };
    meta.blocked_by.iter().copied().filter(|b| !closed(b)).collect()
}

fn stuck(state: &BoardState) -> Vec<StuckCard> {
    let last = |id: CardId| {
        state.timelines.get(&id).and_then(|t| t.last()).map(|e| e.text.clone()).filter(|t| !t.is_empty())
    };
    state
        .cards
        .iter()
        .filter(|c| c.kind != crate::CardKind::Spec && !c.phase.is_done())
        .filter_map(|c| {
            let blockers = open_blockers(state, c.id);
            let waiting_on = || {
                let ids: Vec<String> = blockers.iter().map(|b| format!("#{b}")).collect();
                format!("It is waiting on {} to close.", ids.join(", "))
            };
            // Why Proving stopped the card outlasts later timeline lines, such as a refused tool.
            let stopped = state.proving.get(&c.id).and_then(|p| p.stopped.clone()).filter(|_| state.stage_of(c) == Stage::Prove);
            let reason = match c.status {
                Status::Failed => format!("It failed. {}", last(c.id).unwrap_or_else(|| "See its timeline.".into())),
                Status::NeedsYou => match state.orchestrator.open_questions(c.id).find(|q| q.to == super::Addressee::Founder) {
                    Some(q) => format!("It is waiting for your answer: {}", q.text),
                    None => format!("It needs you. {}", stopped.or_else(|| last(c.id)).unwrap_or_else(|| "See its timeline.".into())),
                },
                Status::Blocked if !blockers.is_empty() => waiting_on(),
                Status::Blocked => format!("It is blocked. {}", last(c.id).unwrap_or_else(|| "See its timeline.".into())),
                Status::Idle if !blockers.is_empty() => waiting_on(),
                _ => return None,
            };
            Some(StuckCard { card: c.id, title: c.title.clone(), status: c.status, reason: defang(&reason) })
        })
        .collect()
}
