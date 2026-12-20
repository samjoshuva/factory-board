//! A phase's own question (`question = { ask, when }`): raised when the phase's work is done, and
//! the card stays in the phase until the founder answers. The board cannot judge a condition in
//! words, so the Orchestrator does (`question_applies`); with it off the founder is asked, condition
//! and all. A question only adds a stop: it approves nothing and no answer passes a gate.

use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::orchestrator::questions::{Addressee, Asker};
use crate::placement::Stage;
use crate::blueprint::{PhaseQuestion, StepType};
use crate::{BoardState, Card, CardId, Engine, Event, Mover, Phase, PlanState, Status, TimelineKind};

/// Where a phase's question stands for the work a card has done in that phase.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PhaseAsk {
    pub phase: Phase,
    pub state: AskState,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AskState {
    /// The condition waits for the Orchestrator to judge it.
    ToJudge,
    /// The founder was asked; `was` is the status to give the card back.
    Asked { question: u64, was: Status },
    /// Answered, or its condition did not hold.
    Settled,
}

impl BoardState {
    /// Whether the card's phase has a question still to be judged or answered.
    pub(crate) fn question_pending(&self, card: &Card) -> bool {
        self.phase_questions.get(&card.id).is_some_and(|a| a.phase == card.phase && a.state != AskState::Settled)
    }

    /// The question the card's phase declares.
    pub(crate) fn phase_question(&self, card: &Card) -> Option<&PhaseQuestion> {
        let phase = self.flow_of(card)?.phase(card.phase.as_str())?;
        phase.question.as_ref().filter(|_| matches!(phase.step, StepType::Agent | StepType::Checks))
    }
}

impl Engine {
    /// The card's work in its phase is done: raise the phase's question, or have its condition
    /// judged. True while the card must stay for it.
    pub(crate) fn hold_for_question(&self, next: &mut BoardState, card: CardId) -> bool {
        let Some(c) = next.cards.iter().find(|c| c.id == card).cloned() else { return false };
        let Some(question) = next.phase_question(&c).cloned() else { return false };
        if let Some(ask) = next.phase_questions.get(&card).filter(|a| a.phase == c.phase) {
            return ask.state != AskState::Settled;
        }
        match &question.when {
            Some(when) if next.orchestrator.enabled => {
                next.phase_questions.insert(card, PhaseAsk { phase: c.phase.clone(), state: AskState::ToJudge });
                let text = format!(
                    "{} asks \"{}\" when {when}. The Orchestrator is to judge whether that holds.",
                    c.phase, question.ask
                );
                self.record(next, card, TimelineKind::Decision, text);
                let news = format!("Card #{card} is done in {} and its question has a condition: read_card, then question_applies.", c.phase);
                self.wake_for(next, news, false);
            }
            _ => self.raise_question(next, &c, &question),
        }
        true
    }

    /// The plan is approved while its question is open: the card still waits, for the answer only.
    pub(crate) fn keep_approved_in_place(&self, next: &mut BoardState, card: CardId) {
        let Some(PhaseAsk { state: AskState::Asked { was, .. }, .. }) = next.phase_questions.get_mut(&card) else { return };
        *was = Status::Idle;
        if let Some(c) = next.cards.iter_mut().find(|c| c.id == card) {
            c.status = Status::NeedsYou;
        }
    }

    fn raise_question(&self, next: &mut BoardState, c: &Card, question: &PhaseQuestion) {
        let id = self.ask(next, c.id, Asker::Phase, Addressee::Founder, question.ask.trim(), None);
        if let Some(q) = next.orchestrator.questions.iter_mut().find(|q| q.id == id) {
            q.phase = Some(c.phase.to_string());
            q.when = question.when.clone();
        }
        let was = c.status;
        next.phase_questions.insert(c.id, PhaseAsk { phase: c.phase.clone(), state: AskState::Asked { question: id, was } });
        if let Some(card) = next.cards.iter_mut().find(|x| x.id == c.id) {
            card.status = Status::NeedsYou;
        }
    }

    /// Nothing is left to judge the conditions with (the Orchestrator was turned off): ask.
    pub(crate) fn ask_unjudged_questions(&self, next: &mut BoardState) {
        let waiting: Vec<CardId> =
            next.phase_questions.iter().filter(|(_, a)| a.state == AskState::ToJudge).map(|(id, _)| *id).collect();
        for id in waiting {
            let Some(c) = next.cards.iter().find(|c| c.id == id).cloned() else { continue };
            if let Some(question) = next.phase_question(&c).cloned() {
                self.raise_question(next, &c, &question);
            }
        }
    }

    /// The founder answered: give the card its status back and go on from the phase.
    pub(crate) fn phase_question_answered(&self, next: &mut BoardState, card: CardId) -> Vec<Event> {
        let Some(ask) = next.phase_questions.get_mut(&card) else { return vec![] };
        let AskState::Asked { was, .. } = ask.state else { return vec![] };
        ask.state = AskState::Settled;
        if let Some(c) = next.cards.iter_mut().find(|c| c.id == card && c.status == Status::NeedsYou) {
            c.status = was;
        }
        self.go_on_after_question(next, card)
    }

    /// What the question held back. A plan phase still needs its plan approved; an approved one
    /// leaves as approval would have left it.
    fn go_on_after_question(&self, next: &mut BoardState, card: CardId) -> Vec<Event> {
        let Some(c) = next.cards.iter().find(|c| c.id == card).cloned() else { return vec![] };
        if next.stage_of(&c) == Stage::Plan {
            if !next.plans.get(&card).is_some_and(|p| p.state == PlanState::Approved) || c.status != Status::Idle {
                return vec![];
            }
            if !next.has_choice(&c) {
                let to = self.approved_dest(next, card);
                next.put_card(card, &to);
                let (from, to) = (c.phase, to.phase);
                self.record(next, card, TimelineKind::Moved { from: from.clone(), to: to.clone(), by: Mover::Founder }, format!("Moved from {from} to {to}"));
                return vec![Event::CardMoved { card, from, to, by: Mover::Founder }];
            }
        }
        self.leave_finished_phase(next, card)
    }

    /// The Orchestrator says whether a question's condition holds. The words asked are the file's.
    pub(crate) fn question_applies(&self, next: &mut BoardState, card: Option<CardId>, args: &Value) -> Result<String, String> {
        let card = card.ok_or_else(|| crate::orchestrator::tools::no_such_card(args))?;
        let holds = args["holds"].as_bool().ok_or("question_applies needs holds: true or false.")?;
        let reason = args["reason"].as_str().map(str::trim).filter(|r| !r.is_empty()).ok_or("question_applies needs a reason.")?;
        let reason = crate::orchestrator::tools::defang(reason);
        let c = next.cards.iter().find(|c| c.id == card).cloned().ok_or("no such card")?;
        let to_judge = next.phase_questions.get(&card).is_some_and(|a| a.phase == c.phase && a.state == AskState::ToJudge);
        let question = next.phase_question(&c).cloned().filter(|_| to_judge);
        let Some(question) = question else {
            return Err(format!("card #{card} has no question waiting to be judged."));
        };
        if holds {
            self.record(next, card, TimelineKind::Decision, format!("The Orchestrator judged that the question applies: {reason}"));
            self.raise_question(next, &c, &question);
            return Ok(format!("Asked the founder on card #{card}. Carry on with other Cards; you are woken when they answer."));
        }
        next.phase_questions.insert(card, PhaseAsk { phase: c.phase.clone(), state: AskState::Settled });
        self.record(next, card, TimelineKind::Decision, format!("The Orchestrator judged that {}'s question does not apply: {reason}", c.phase));
        self.go_on_after_question(next, card);
        Ok(format!("Recorded. Card #{card} has no question to wait for: read_card to see where it is."))
    }

    /// Forget a question's standing once the card leaves the phase or new work starts in it; an
    /// unanswered one is withdrawn. Run before every save.
    pub(crate) fn drop_stale_questions(&self, next: &mut BoardState) {
        let stale: Vec<CardId> = next
            .phase_questions
            .iter()
            .filter(|(id, ask)| !next.cards.iter().any(|c| c.id == **id && c.phase == ask.phase && c.status != Status::Running))
            .map(|(id, _)| *id)
            .collect();
        for card in stale {
            let Some(ask) = next.phase_questions.remove(&card) else { continue };
            let AskState::Asked { question, .. } = ask.state else { continue };
            let open = next.orchestrator.questions.iter_mut().find(|q| q.id == question && q.open());
            if let Some(q) = open {
                q.withdrawn = true;
                let text = format!("The question \"{}\" was withdrawn: the card went on without an answer.", q.text);
                self.record(next, card, TimelineKind::Decision, text);
            }
        }
    }
}
