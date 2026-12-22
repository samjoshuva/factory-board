//! What the founder says to the Orchestrator, and what it says back.
//!
//! A message is part of a conversation: it starts a turn, also while the Orchestrator is off, and the
//! turn is given what both sides said before. One the founder means to last becomes an instruction
//! (`keep_instruction`), which is part of every later turn's prompt until the founder drops it. Asking
//! what is stuck is answered at once from the board (each stuck Card with its reason) and also wakes it.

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
    /// Something the founder wrote in the chat, dealt with once.
    Message,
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
    /// The Card the founder was looking at when they wrote it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub card: Option<CardId>,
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
        self.say_about(next, from, kind, text, None);
    }

    fn say_about(&self, next: &mut BoardState, from: MessageFrom, kind: MessageKind, text: String, card: Option<CardId>) {
        let id = next.orchestrator.messages.iter().map(|m| m.id).max().unwrap_or(0) + 1;
        next.orchestrator.messages.push(OrchestratorMessage { id, at: self.ports.clock.now_unix(), from, kind, text, card });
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
        let repo = next.orchestrator.repo.clone().or_else(|| next.project.as_ref().map(|p| p.folder.clone())).or_else(|| self.project_folder.clone());
        let repo = repo.ok_or_else(|| EngineError::Invalid("there is no Codebase to work in yet. Fix: connect one first.".into()))?;
        self.project_config(&repo)?;
        if let Some(why) = next.orchestrator.limit_reached(self.ports.clock.now_unix() / super::SECONDS_PER_DAY) {
            return Err(EngineError::Invalid(why));
        }
        next.orchestrator.repo = Some(repo);
        // Speaking to it is trying again, as waking it by hand is.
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
        let newest = next.orchestrator.messages.iter_mut().rev().find(|m| m.from == MessageFrom::Founder && m.kind != MessageKind::Ask);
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
