//! The plan names the Card's Codebase (`docs/adr/0016`). In a Factory with several Codebases the
//! planning model reads what each owns and says which one the Card is built in, with a reason;
//! the person sees it on the plan and approving the plan sets the Card's Codebase. When the model
//! cannot tell, the Orchestrator asks the founder a Question and the plan cannot be approved
//! until a Codebase is picked, on the plan or by answering. A Factory with one Codebase skips it.

use serde::{Deserialize, Serialize};

use crate::orchestrator::questions::{Addressee, Asker};
use crate::{BoardState, CardId, ChildDraft, Codebase, Engine, EngineError, PlanDraft, Write};

/// What a plan says about where its Card is built, as the board keeps it until approval.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PlanCodebase {
    /// The Codebase folder; `None` while it is undecided.
    pub folder: Option<String>,
    pub reason: String,
    /// The founder's Question while it is undecided.
    #[serde(default)]
    pub question: Option<u64>,
}

fn find_codebase(all: &[Codebase], name: &str) -> Option<String> {
    let name = name.trim();
    all.iter().find(|c| c.name.eq_ignore_ascii_case(name) || c.folder == name).map(|c| c.folder.clone())
}

/// Why a split cannot be kept in a Factory with several Codebases: every Ticket must name one.
pub(crate) fn split_problem(state: &BoardState, split: &[ChildDraft]) -> Option<String> {
    if state.codebases.len() < 2 {
        return None;
    }
    let names: Vec<&str> = state.codebases.iter().map(|c| c.name.as_str()).collect();
    split.iter().any(|c| c.codebase.as_deref().and_then(|n| find_codebase(&state.codebases, n)).is_none()).then(|| {
        format!(
            "The plan split the ticket without saying which Codebase each Ticket is built in. Each needs one of: {}. Fix: plan again.",
            names.join(", ")
        )
    })
}

fn choices(codebases: &[Codebase]) -> String {
    codebases.iter().map(|c| format!("{} ({})", c.name, c.owns.trim())).collect::<Vec<_>>().join("; ")
}

/// The same, as a Card's page shows it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PlanCodebaseView {
    pub codebase: Option<Codebase>,
    pub reason: String,
    pub question: Option<u64>,
}

impl Engine {
    pub(crate) fn plan_codebase_view(&self, card: CardId) -> Option<PlanCodebaseView> {
        let kept = self.state.plan_codebase.get(&card)?;
        let codebase = kept.folder.as_ref().and_then(|f| self.state.codebases.iter().find(|c| &c.folder == f)).cloned();
        Some(PlanCodebaseView { codebase, reason: kept.reason.clone(), question: kept.question })
    }

    /// The prompt's part on choosing a Codebase; empty for a Factory with fewer than two.
    pub(crate) fn codebase_prompt(&self, card: CardId) -> String {
        let all = &self.state.codebases;
        if all.len() < 2 {
            return String::new();
        }
        let list: Vec<String> = all
            .iter()
            .map(|c| format!("- {} ({}): {}", c.name, c.folder, if c.owns.trim().is_empty() { "no description yet" } else { c.owns.trim() }))
            .collect();
        let mut out = format!("\nThis Factory has several Codebases. Each Card is built in exactly one. What each owns:\n{}\n", list.join("\n"));
        match self.state.card_codebase.get(&card).and_then(|f| all.iter().find(|c| &c.folder == f)) {
            Some(own) => out.push_str(&format!("A person chose {} for this Card: plan the work there and leave \"codebase\" out.\n", own.name)),
            None => out.push_str(
                "Read what each owns and choose the one this Card is built in: add \"codebase\" (its name) and \"codebase_reason\" (why) to the block below. \
If you cannot tell, set \"codebase\" to null and say in \"codebase_reason\" what makes it unclear: the founder is asked. Never guess.\n",
            ),
        }
        out.push_str(
            "If the work needs more than one Codebase, split it: one ticket per Codebase, each with \"codebase\" (its name) inside \"split\", \
listed in the order they must be built (a change others use comes first). Each ticket waits for the one before it.\n",
        );
        out
    }

    /// A split Ticket was made: it is built in the Codebase the plan names, and waits for the
    /// Ticket before it (the order the plan gives).
    pub(crate) fn place_split_ticket(&self, next: &mut BoardState, id: CardId, child: &ChildDraft, before: Option<CardId>) {
        let Some(folder) = child.codebase.as_deref().and_then(|n| find_codebase(&next.codebases, n)) else { return };
        next.card_codebase.insert(id, folder);
        if let Some(blocker) = before {
            next.github.issues.entry(id).or_default().blocked_by.push(blocker);
            next.github.outbox.push(Write::AddBlockedBy { issue: id, blocker });
        }
    }

    /// A plan was drafted: keep its choice of Codebase, or ask when it made none.
    pub(crate) fn keep_plan_codebase(&self, next: &mut BoardState, card: CardId, draft: &PlanDraft) {
        let older = next.plan_codebase.remove(&card);
        if let Some(q) = older.and_then(|o| o.question) {
            self.withdraw(next, q);
        }
        if next.codebases.len() < 2 || !draft.split.is_empty() {
            return;
        }
        let set = next.card_codebase.get(&card).cloned();
        let named = draft.codebase.as_deref().map(str::trim).and_then(|n| {
            next.codebases.iter().find(|c| c.name.eq_ignore_ascii_case(n) || c.folder == n).map(|c| c.folder.clone())
        });
        let kept = match (set, named) {
            (Some(folder), _) => PlanCodebase { folder: Some(folder), reason: "A person chose it before planning.".into(), question: None },
            (None, Some(folder)) => PlanCodebase { folder: Some(folder), reason: draft.codebase_reason.trim().to_string(), question: None },
            (None, None) => {
                let why = draft.codebase_reason.trim();
                let text = format!(
                    "Which Codebase is this Card built in? The plan could not tell{}. The choices: {}. Pick one on the plan, or answer here with its name.",
                    if why.is_empty() { String::new() } else { format!(": {why}") },
                    choices(&next.codebases)
                );
                let id = self.ask(next, card, Asker::Orchestrator, Addressee::Founder, &text, None);
                PlanCodebase { folder: None, reason: why.to_string(), question: Some(id) }
            }
        };
        next.plan_codebase.insert(card, kept);
    }

    /// A split was refused because a Ticket names no known Codebase: the Orchestrator cannot tell
    /// where the Tickets are built, so it asks the founder.
    pub(crate) fn ask_split_codebases(&self, next: &mut BoardState, card: CardId) {
        let text = format!(
            "This ticket needs more than one Codebase, but the plan did not say which Codebase each Ticket is built in. \
Which Codebases does it touch, and in what order? The choices: {}. Answer here with their names in build order; the ticket is planned again with it.",
            choices(&next.codebases)
        );
        self.ask(next, card, Asker::Orchestrator, Addressee::Founder, &text, None);
    }

    fn withdraw(&self, next: &mut BoardState, question: u64) {
        if let Some(q) = next.orchestrator.questions.iter_mut().find(|q| q.id == question && q.open()) {
            q.withdrawn = true;
        }
    }

    /// Approving a plan sets the Card's Codebase. Refused while the plan has none.
    pub(crate) fn apply_plan_codebase(&self, next: &mut BoardState, card: CardId) -> Result<(), EngineError> {
        let Some(kept) = next.plan_codebase.get(&card) else { return Ok(()) };
        let Some(folder) = kept.folder.clone() else {
            return Err(EngineError::Invalid(format!(
                "card #{card}'s plan does not say which Codebase it is built in. Fix: pick one on the plan, or answer the Question."
            )));
        };
        next.card_codebase.insert(card, folder);
        Ok(())
    }

    /// A person picked the Codebase while the Card had a plan waiting: the plan shows their pick.
    pub(crate) fn plan_follows_pick(&self, next: &mut BoardState, card: CardId, folder: &str) {
        let Some(kept) = next.plan_codebase.get_mut(&card) else { return };
        kept.folder = Some(folder.to_string());
        kept.reason = "You chose it.".into();
        if let Some(q) = kept.question.take() {
            self.withdraw(next, q);
        }
    }

    /// The founder answered a Question: if it was about a plan's Codebase and names one, that is it.
    pub(crate) fn codebase_answered(&self, next: &mut BoardState, question: u64, answer: &str) {
        let Some(card) = next.plan_codebase.iter().find(|(_, k)| k.question == Some(question) && k.folder.is_none()).map(|(c, _)| *c) else {
            return;
        };
        let words: Vec<String> =
            answer.split(|c: char| !c.is_alphanumeric()).filter(|w| !w.is_empty()).map(str::to_lowercase).collect();
        let hits: Vec<&Codebase> = next.codebases.iter().filter(|c| words.contains(&c.name.to_lowercase())).collect();
        if let [one] = hits.as_slice() {
            let folder = one.folder.clone();
            next.plan_codebase.insert(card, PlanCodebase { folder: Some(folder), reason: format!("You answered: {}", answer.trim()), question: Some(question) });
        } else {
            // Naming none or several is no answer: ask again, with the choices.
            let text = format!(
                "That did not name exactly one Codebase. Which one is this Card built in? The choices: {}. Answer with one name.",
                choices(&next.codebases)
            );
            let again = self.ask(next, card, Asker::Orchestrator, Addressee::Founder, &text, None);
            if let Some(kept) = next.plan_codebase.get_mut(&card) {
                kept.question = Some(again);
            }
        }
    }
}
