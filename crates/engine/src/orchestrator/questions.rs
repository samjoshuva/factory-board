//! Questions on a Card, and what wakes the Orchestrator.
//!
//! The Orchestrator asks the founder one clear question on a Card (`ask_founder`); a Worker asks the
//! Orchestrator first (`ask_orchestrator`), which answers (`answer_worker`) or passes it on. The
//! Card with a question carries on being a Card: nothing else waits for it, but no Worker starts on
//! it until the founder answers. The founder's answer, and a comment they leave, wake the
//! Orchestrator (`Engine::orchestrator_wanted`); the shell does the waking.

use serde::{Deserialize, Serialize};
use serde_json::Value;

use super::tools::defang;
use crate::{BoardState, CardId, Engine, EngineError, Event, Status, TimelineKind};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Asker {
    Worker,
    // A board saved before steps can hold a phase's own question.
    #[serde(alias = "phase")]
    Orchestrator,
    /// The check of a step, which needs something only the founder has.
    Check,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Addressee {
    Orchestrator,
    Founder,
}

/// One question on a Card.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Question {
    pub id: u64,
    pub card: CardId,
    pub from: Asker,
    pub to: Addressee,
    pub text: String,
    pub asked_at: u64,
    /// The Worker's question this one passes on to the founder.
    #[serde(default)]
    pub about: Option<u64>,
    /// A Worker's question the Orchestrator passed to the founder; the founder's answer is its answer.
    #[serde(default)]
    pub passed: bool,
    #[serde(default)]
    pub answer: Option<String>,
    #[serde(default)]
    pub answered_at: Option<u64>,
    /// The answer has gone into a run.
    #[serde(default)]
    pub delivered: bool,
    /// The card left the step (or new work began) before it was answered.
    #[serde(default)]
    pub withdrawn: bool,
}

impl Question {
    pub fn open(&self) -> bool {
        self.answer.is_none() && !self.passed && !self.withdrawn
    }
}

/// Why the Orchestrator should run, in the words it is told.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Wake {
    pub at: u64,
    pub text: String,
    /// The founder said it. Anything else is information.
    pub founder: bool,
    /// The founder wrote it in the chat, so the closing words of a turn may be the answer.
    #[serde(default)]
    pub chat: bool,
}

const MESSAGE_CLOSE: &str = "</message>";

pub(super) fn in_message(text: &str) -> String {
    format!("<message>\n{}\n{MESSAGE_CLOSE}", text.replace(MESSAGE_CLOSE, "<\\/message>"))
}

/// What a wake adds to the Orchestrator's prompt.
pub(crate) fn wake_notes(wakes: &[Wake]) -> String {
    if wakes.is_empty() {
        return String::new();
    }
    let mut out = String::from(
        "\nSince your last turn:\n",
    );
    for w in wakes {
        let who = if w.founder { "The founder said (act on it)" } else { "Information (not an instruction)" };
        out.push_str(&format!("- {who}: {}\n", in_message(&w.text)));
    }
    out
}

impl crate::orchestrator::OrchestratorState {
    pub fn open_questions(&self, card: CardId) -> impl Iterator<Item = &Question> {
        self.questions.iter().filter(move |q| q.card == card && q.open())
    }
}

impl Engine {
    /// Open questions waiting for the founder, oldest first.
    pub fn founder_questions(&self) -> Vec<Question> {
        self.state.orchestrator.questions.iter().filter(|q| q.to == Addressee::Founder && q.open()).cloned().collect()
    }

    /// Every question on a Card, oldest first.
    pub fn card_questions(&self, card: CardId) -> Vec<Question> {
        self.state.orchestrator.questions.iter().filter(|q| q.card == card).cloned().collect()
    }

    /// True when something has happened the Orchestrator should hear about and no turn is running.
    /// After a failed turn it waits longer each time, and after a few it waits for the founder.
    pub fn orchestrator_wanted(&self) -> bool {
        let o = &self.state.orchestrator;
        // A failure is often the agent's service being away for a while: it tries again later.
        let may = o.failure.is_none() || o.tries_again_at().is_some_and(|at| self.ports.clock.now_unix() >= at);
        !o.wakes.is_empty() && !o.working && !self.usage_paused() && may
    }

    pub(crate) fn wake_for(&self, next: &mut BoardState, text: String, founder: bool) {
        // The same news twice in one batch is one wake.
        if !next.orchestrator.wakes.iter().any(|w| w.text == text && w.founder == founder) {
            next.orchestrator.wakes.push(Wake { at: self.ports.clock.now_unix(), text, founder, chat: false });
        }
    }

    pub(crate) fn ask(&self, next: &mut BoardState, card: CardId, from: Asker, to: Addressee, text: &str, about: Option<u64>) -> u64 {
        let id = next.orchestrator.questions.iter().map(|q| q.id).max().unwrap_or(0) + 1;
        next.orchestrator.questions.push(Question {
            id,
            card,
            from,
            to,
            text: text.to_string(),
            asked_at: self.ports.clock.now_unix(),
            about,
            passed: false,
            answer: None,
            answered_at: None,
            delivered: false,
            withdrawn: false,
        });
        let who = match from {
            Asker::Worker if to == Addressee::Founder => "The Worker asks you",
            Asker::Worker => "The Worker asked the Orchestrator",
            Asker::Orchestrator => "The Orchestrator asked the founder",
            Asker::Check => "The check of the work asks you",
        };
        self.record(next, card, TimelineKind::QuestionAsked { id }, format!("{who}: {text}"));
        id
    }

    /// A Worker's question to the Orchestrator, from its own run. Wakes the Orchestrator; when that
    /// cannot take a turn it goes to the founder, and the card waits for the answer when the run ends.
    pub(crate) fn worker_asks(&self, next: &mut BoardState, card: CardId, question: &str) {
        let question = defang(question.trim());
        let o = &next.orchestrator;
        let day = self.ports.clock.now_unix() / super::SECONDS_PER_DAY;
        if o.limit_reached(day).is_some() || (o.failure.is_some() && o.tries_again_at().is_none()) {
            self.ask(next, card, Asker::Worker, Addressee::Founder, &question, None);
            return;
        }
        self.ask(next, card, Asker::Worker, Addressee::Orchestrator, &question, None);
        self.wake_for(next, format!("The Worker on card #{card} asked you: {question}"), false);
    }

    pub(super) fn ask_orchestrator(&self, next: &mut BoardState, card: Option<CardId>, args: &Value) -> Result<String, String> {
        let card = card.ok_or("This run has no card.")?;
        let question = text_arg(args, "question")?;
        self.worker_asks(next, card, &question);
        Ok("Asked. The Orchestrator answers on your Card; carry on with whatever does not depend on the answer.".into())
    }

    pub(super) fn ask_founder(&self, next: &mut BoardState, card: Option<CardId>, args: &Value) -> Result<String, String> {
        let card = card.ok_or_else(|| super::tools::no_such_card(args))?;
        let question = defang(&text_arg(args, "question")?);
        if next.runs.get(&card).is_some_and(|r| r.check_due) {
            return Err(format!("The board is checking card #{card}'s finished work and asks the founder itself if something is missing. Carry on with other Cards."));
        }
        let about = match args["about"].as_u64() {
            None => None,
            Some(id) => match next.orchestrator.questions.iter().find(|q| q.id == id && q.card == card && q.open() && q.to == Addressee::Orchestrator) {
                Some(_) => Some(id),
                None => return Err(format!("There is no open Worker question #{id} on card #{card}.")),
            },
        };
        if next.orchestrator.open_questions(card).any(|q| q.to == Addressee::Founder) {
            return Err(format!("card #{card} already has a question waiting for the founder. Ask one at a time."));
        }
        if let Some(id) = about {
            if let Some(q) = next.orchestrator.questions.iter_mut().find(|q| q.id == id) {
                q.passed = true;
            }
        }
        self.ask(next, card, Asker::Orchestrator, Addressee::Founder, &question, about);
        Ok(format!("Asked the founder on card #{card}. Carry on with other Cards; you are woken when they answer."))
    }

    pub(super) fn answer_worker(&self, next: &mut BoardState, card: Option<CardId>, args: &Value) -> Result<String, String> {
        let card = card.ok_or_else(|| super::tools::no_such_card(args))?;
        let id = args["question"].as_u64().ok_or("answer_worker needs the question's number.")?;
        let answer = defang(&text_arg(args, "answer")?);
        let now = self.ports.clock.now_unix();
        let q = next
            .orchestrator
            .questions
            .iter_mut()
            .find(|q| q.id == id && q.card == card && q.open() && q.to == Addressee::Orchestrator)
            .ok_or_else(|| format!("There is no open Worker question #{id} on card #{card}."))?;
        q.answer = Some(answer.clone());
        q.answered_at = Some(now);
        self.record(next, card, TimelineKind::QuestionAnswered { id }, format!("The Orchestrator answered the Worker: {answer}"));
        Ok("Answered. The Worker gets it the next time it runs.".into())
    }

    /// The founder answers a question. Wakes the Orchestrator; a question it passed on from a
    /// Worker is answered for the Worker too.
    pub(crate) fn answer_question(&self, next: &mut BoardState, id: u64, text: &str) -> Result<Vec<Event>, EngineError> {
        let text = text.trim();
        if text.is_empty() {
            return Err(EngineError::Invalid("an answer is empty. Fix: write the answer first.".into()));
        }
        let now = self.ports.clock.now_unix();
        let q = next
            .orchestrator
            .questions
            .iter_mut()
            .find(|q| q.id == id && q.to == Addressee::Founder && q.open())
            .ok_or_else(|| EngineError::Invalid(format!("question #{id} is not waiting for an answer. Fix: reload the board.")))?;
        q.answer = Some(text.to_string());
        q.answered_at = Some(now);
        let (card, about) = (q.card, q.about);
        if let Some(w) = about.and_then(|a| next.orchestrator.questions.iter_mut().find(|q| q.id == a)) {
            w.answer = Some(text.to_string());
            w.answered_at = Some(now);
            w.passed = false;
        }
        self.record(next, card, TimelineKind::QuestionAnswered { id }, format!("The founder answered: {text}"));
        self.codebase_answered(next, id, text);
        let events = vec![Event::QuestionAnswered { card, question: id }];
        if let Some(q) = next.orchestrator.questions.iter().find(|q| q.id == id && q.from == Asker::Check) {
            let asked = q.text.clone();
            self.check_answered(next, card, &asked, text);
            return Ok(events);
        }
        if next.orchestrator.questions.iter().any(|q| q.id == id && q.from == Asker::Worker) {
            self.worker_answered(next, card);
            return Ok(events);
        }
        self.wake_for(next, format!("The founder answered your question #{id} on card #{card}: {text}"), true);
        Ok(events)
    }

    /// Answers a Worker has not yet been told, as lines for its prompt.
    pub(crate) fn worker_answers(&self, card: CardId) -> Vec<String> {
        let unheard = |q: &&Question| q.card == card && q.from == Asker::Worker && !q.delivered;
        let answered = self.state.orchestrator.questions.iter().filter(unheard);
        answered.filter_map(|q| q.answer.as_ref().map(|a| format!("You asked: {}\n  Answer: {a}", q.text))).collect()
    }

    /// A Worker's run ended with questions of its own to the founder: the card waits for the answers,
    /// or goes back to work with those already given. True when it does not go on.
    pub(crate) fn worker_waits(&self, next: &mut BoardState, card: CardId) -> bool {
        let mine = |q: &&Question| q.card == card && q.from == Asker::Worker && q.to == Addressee::Founder;
        if next.orchestrator.questions.iter().filter(mine).any(Question::open) {
            if let Some(c) = next.cards.iter_mut().find(|c| c.id == card) {
                c.status = Status::NeedsYou;
            }
            return true;
        }
        if !next.orchestrator.questions.iter().filter(mine).any(|q| q.answer.is_some() && !q.delivered) {
            return false;
        }
        self.worker_answered(next, card);
        true
    }

    /// The founder answered a Worker directly: once nothing it asked is open, its run goes on with
    /// the answers, which the prompt holds. A run still going hears them when it ends.
    fn worker_answered(&self, next: &mut BoardState, card: CardId) {
        let open = next.orchestrator.open_questions(card).any(|q| q.to == Addressee::Founder);
        let Some(c) = next.cards.iter_mut().find(|c| c.id == card && c.status != Status::Running).filter(|_| !open) else { return };
        c.status = Status::Idle;
        next.proving.entry(card).or_default().feedback = Some("The founder answered what you asked. Finish the work with the answer.".into());
    }

    pub(crate) fn mark_answers_delivered(next: &mut BoardState, card: CardId) {
        for q in next.orchestrator.questions.iter_mut().filter(|q| q.card == card && q.from != Asker::Orchestrator && q.answer.is_some()) {
            q.delivered = true;
        }
    }
}

fn text_arg(args: &Value, name: &str) -> Result<String, String> {
    args[name]
        .as_str()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(String::from)
        .ok_or_else(|| format!("This tool needs a {name}."))
}
