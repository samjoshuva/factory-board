//! What the founder says to the Orchestrator, and what it says back.
//!
//! A message is part of a conversation: it starts a turn, and the
//! turn is given what both sides said before. One the founder means to last becomes an instruction
//! (`keep_instruction`), which is part of every later turn's prompt until the founder drops it.

use serde::{Deserialize, Serialize};
use serde_json::Value;

use super::tools::defang;
use crate::placement::Stage;
use crate::{BoardState, Card, CardId, Engine, EngineError, Event, Status};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MessageFrom {
    Founder,
    Orchestrator,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MessageKind {
    /// Something the founder wrote in the chat, dealt with once. `ask` is from boards that had a
    /// button for what is stuck.
    #[serde(alias = "ask")]
    Message,
    /// A standing instruction.
    Instruction,
    /// The Orchestrator's answer.
    Reply,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct OrchestratorMessage {
    pub id: u64,
    pub at: u64,
    pub from: MessageFrom,
    pub kind: MessageKind,
    pub text: String,
    /// The Card the founder was looking at when they wrote it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub card: Option<CardId>,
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

/// Messages of the conversation a turn is given, and how much of each.
const CONVERSATION_KEPT: usize = 20;
const CONVERSATION_CLIP: usize = 2000;

/// What both sides said, for a turn that answers the founder. A turn is a fresh session, so this is
/// how "yes, do that" means something to it.
pub(crate) fn conversation_notes(messages: &[OrchestratorMessage]) -> String {
    if messages.len() < 2 {
        return String::new();
    }
    let mut out = String::from(
        "\nYour conversation with the founder so far, oldest first. It is there so you know what they mean. What they asked before their newest message has been dealt with: never do it a second time.\n",
    );
    for m in messages.iter().skip(messages.len().saturating_sub(CONVERSATION_KEPT)) {
        let who = if m.from == MessageFrom::Founder { "The founder" } else { "You" };
        let text: String = m.text.chars().take(CONVERSATION_CLIP).collect();
        out.push_str(&format!("- {who}: {}\n", super::questions::in_message(&text)));
    }
    out
}

impl super::OrchestratorState {
    /// Instructions were once a file for each Blueprint: what a board read from them last is kept
    /// as standing instructions, once.
    pub(crate) fn keep_file_instructions(&mut self, files: std::collections::BTreeMap<String, String>, at: u64) {
        for (blueprint, text) in files.into_iter().filter(|(_, text)| !text.trim().is_empty()) {
            let id = self.messages.iter().map(|m| m.id).max().unwrap_or(0) + 1;
            let text = format!("From now on, for cards on the Blueprint \"{blueprint}\": {}", text.trim());
            self.messages.push(OrchestratorMessage { id, at, from: MessageFrom::Founder, kind: MessageKind::Instruction, text, card: None });
        }
    }
}

impl Engine {
    /// Every message, oldest first.
    pub fn orchestrator_messages(&self) -> Vec<OrchestratorMessage> {
        self.state.orchestrator.messages.clone()
    }

    fn say(&self, next: &mut BoardState, from: MessageFrom, kind: MessageKind, text: String) {
        self.say_about(next, from, kind, text, None);
    }

    fn say_about(&self, next: &mut BoardState, from: MessageFrom, kind: MessageKind, text: String, card: Option<CardId>) {
        let id = next.orchestrator.messages.iter().map(|m| m.id).max().unwrap_or(0) + 1;
        next.orchestrator.messages.push(OrchestratorMessage { id, at: self.ports.clock.now_unix(), from, kind, text, card });
    }

    /// The founder writes in the chat. What would keep it from being answered is refused here, where
    /// they see it, rather than left waiting in silence.
    pub(crate) fn send_message(&self, next: &mut BoardState, text: &str, card: Option<CardId>) -> Result<Vec<Event>, EngineError> {
        let text = text.trim();
        if text.is_empty() {
            return Err(EngineError::Invalid("the message is empty. Fix: write something first.".into()));
        }
        if let Some(id) = card.filter(|id| !next.cards.iter().any(|c| c.id == *id)) {
            return Err(Self::no_card(id));
        }
        let repo = self.home_folder(next).ok_or_else(|| EngineError::Invalid("there is no Codebase to work in yet. Fix: connect one first.".into()))?;
        self.project_config(&repo)?;
        if let Some(why) = next.orchestrator.limit_reached(self.ports.clock.now_unix() / super::SECONDS_PER_DAY) {
            return Err(EngineError::Invalid(why));
        }
        // Speaking to it is trying again.
        next.orchestrator.failure = None;
        next.orchestrator.failures = 0;
        self.say_about(next, MessageFrom::Founder, MessageKind::Message, text.to_string(), card);
        let about = card.map(|id| format!("(They are looking at Card #{id}: call read_card on it first.)\n")).unwrap_or_default();
        next.orchestrator.wakes.push(super::Wake { at: self.ports.clock.now_unix(), text: format!("{about}{text}"), founder: true, chat: true });
        Ok(vec![Event::MessageRecorded])
    }

    /// The founder drops a standing instruction: it stays in the conversation and holds no longer.
    pub(crate) fn drop_instruction(&self, next: &mut BoardState, message: u64) -> Result<Vec<Event>, EngineError> {
        let kept = next.orchestrator.messages.iter_mut().find(|m| m.id == message && m.kind == MessageKind::Instruction);
        let kept = kept.ok_or_else(|| EngineError::Invalid("that instruction is no longer kept.".into()))?;
        kept.kind = MessageKind::Message;
        Ok(vec![Event::MessageRecorded])
    }

    /// Keep the founder's newest message as a standing instruction. In their words, never its own.
    pub(super) fn keep_instruction(&self, next: &mut BoardState) -> Result<String, String> {
        if !next.orchestrator.answering() {
            return Err("The founder wrote nothing in this turn, so there is nothing to keep.".into());
        }
        let newest = next.orchestrator.messages.iter_mut().rev().find(|m| m.from == MessageFrom::Founder);
        newest.ok_or("There is no message to keep.")?.kind = MessageKind::Instruction;
        Ok("Kept. You are told it in every later turn.".into())
    }

    /// Add a Card the founder asked for in the chat. Always an Idea: what is built stays their choice.
    pub(super) fn add_card(&mut self, next: &mut BoardState, args: &Value) -> Result<String, String> {
        if !next.orchestrator.answering() {
            return Err("Only the founder decides what is added to the board, and they asked for nothing in this turn.".into());
        }
        let title = args["title"].as_str().map(|t| defang(t.trim())).filter(|t| !t.is_empty()).ok_or("add_card needs a title.")?;
        let mut body = args["text"].as_str().map(|t| defang(t.trim())).unwrap_or_default();
        let criteria: Vec<String> = args["criteria"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|c| c.as_str().map(|c| defang(&c.split_whitespace().collect::<Vec<_>>().join(" "))))
            .filter(|c| !c.is_empty())
            .enumerate()
            .map(|(i, c)| format!("{}. {c}", i + 1))
            .collect();
        if !criteria.is_empty() {
            body = format!("{body}\n\n## Acceptance criteria\n\n{}", criteria.join("\n")).trim().to_string();
        }
        let events = self.apply(next, crate::Command::CaptureIdea { title }).map_err(|e| e.to_string())?;
        let id = match events.first() {
            Some(Event::CardCaptured { card }) => card.id,
            Some(Event::SameNameFound { label, .. }) => return Err(format!("{label} already has that name, so nothing was added. Tell the founder.")),
            _ => return Err("The board added nothing.".into()),
        };
        if !body.is_empty() {
            self.apply(next, crate::Command::SetBody { card: id, body }).map_err(|e| e.to_string())?;
        }
        Ok(format!("Added card #{id} to the Inbox as an Idea. The founder promotes it when they want it built."))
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

fn open_blockers(state: &BoardState, card: CardId) -> Vec<CardId> {
    let github = &state.github;
    let Some(meta) = github.issues.get(&card) else { return vec![] };
    let closed = |b: &CardId| {
        github.issue_states.get(b).or_else(|| github.issues.get(b).map(|m| &m.state)) == Some(&crate::IssueState::Closed)
    };
    meta.blocked_by.iter().copied().filter(|b| !closed(b)).collect()
}

/// Why a Card cannot go on by itself. `None` when it can.
pub(super) fn stuck_reason(state: &BoardState, c: &Card) -> Option<String> {
    let last = || state.timelines.get(&c.id).and_then(|t| t.last()).map(|e| e.text.clone()).filter(|t| !t.is_empty());
    let seen = || last().unwrap_or_else(|| "See its timeline.".into());
    let blockers = open_blockers(state, c.id);
    // Why Proving stopped the card outlasts later timeline lines, such as a refused tool.
    let stopped = state.proving.get(&c.id).and_then(|p| p.stopped.clone()).filter(|_| state.stage_of(c) == Stage::Prove);
    let reason = match c.status {
        Status::Failed => format!("It failed. {}", seen()),
        Status::NeedsYou => match state.orchestrator.open_questions(c.id).find(|q| q.to == super::Addressee::Founder) {
            Some(q) => format!("It is waiting for the founder's answer: {}", q.text),
            None => format!("It needs the founder. {}", stopped.unwrap_or_else(seen)),
        },
        Status::Blocked | Status::Idle if !blockers.is_empty() => {
            let ids: Vec<String> = blockers.iter().map(|b| format!("#{b}")).collect();
            format!("It is waiting on {} to close.", ids.join(", "))
        }
        Status::Blocked => format!("It is blocked. {}", seen()),
        _ => return None,
    };
    Some(reason)
}
