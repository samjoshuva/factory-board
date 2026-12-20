//! Where a card stands in its Blueprint, and where it goes next. A card's `phase` is the name of one
//! of its Blueprint's phases, or Inbox or Done; `waiting` says it is queued at the start of an
//! agent phase. What the board does with a card follows from the phase's step type and the order of
//! the Blueprint's phases, read from `BoardState::blueprints`, never from a phase's name.

use serde::{Deserialize, Serialize};

use crate::blueprint::{self, StepType, Blueprint};
use crate::{BoardState, Card, Engine, Phase, TimelineKind};

/// The version of the saved board. 0 (no field) is a board saved before placements existed; 1
/// kept the phase in a fixed list of seven; 2 holds the phase's name and whether the card waits.
pub const BOARD_VERSION: u32 = 2;

/// A card's Blueprint and phase in it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Placement {
    /// The Blueprint the card follows.
    #[serde(alias = "workflow")]
    pub blueprint: String,
    /// The phase's name in that Blueprint; "Inbox" before the first phase, "Done" after the last.
    pub phase: String,
    /// What the phase does; none for Inbox and Done.
    pub step: Option<StepType>,
    /// The card is queued at the start of this phase, not yet started.
    #[serde(default)]
    pub waiting: bool,
    /// The version of the Blueprint the card started with, kept so editing the file does not
    /// disturb it. None while the card is in the Inbox, which takes the current version.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pinned: Option<Blueprint>,
    /// The text of the skills `pinned` names, as they were when the card started: part of the
    /// version it keeps. Empty in the Inbox and in a board saved before skills were kept; a skill
    /// missing here is then read from the Project when a run needs it.
    #[serde(default, skip_serializing_if = "std::collections::BTreeMap::is_empty")]
    pub pinned_skills: crate::skills::SkillTexts,
    /// The Project's skills were read when the card started, so a skill absent from
    /// `pinned_skills` was missing or invalid then and later edits never reach this card; it
    /// offers the newer version instead. False for older boards, which read it from the Project.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub skills_read: bool,
    /// The Orchestrator's instructions for the Blueprint as they were when the card started: part
    /// of the version it keeps, like its skills. Some("") when there were none; None before the
    /// Project's files were read (an older board), when the current text is used until the next
    /// save fills it in.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pinned_instructions: Option<String>,
}

impl Placement {
    /// A card in the Inbox that will take `blueprint` when it leaves.
    pub(crate) fn in_inbox(blueprint: &str) -> Self {
        Placement {
            blueprint: blueprint.to_string(),
            phase: Phase::inbox().to_string(),
            step: None,
            waiting: false,
            pinned: None,
            pinned_skills: Default::default(),
            skills_read: false,
            pinned_instructions: None,
        }
    }
}

/// What a card is doing in its phase, by step type. These are the roles the board's behaviour
/// hangs on; which phase has which role is up to the Blueprint.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Stage {
    /// Before the first phase.
    Inbox,
    /// The agent phase that drafts a plan, which a person approves before the card moves on.
    Plan,
    /// Queued at the start of an agent phase.
    Queued,
    /// In an agent phase, started.
    Build,
    /// In a checks phase.
    Prove,
    /// In an approval phase.
    Review,
    /// In a person's task phase.
    Task,
    /// In a wait phase: for a person to mark it done, or a file to appear.
    Wait,
    /// After the last phase.
    Done,
    /// In a phase its Blueprint no longer has.
    Lost,
}

/// Where a move puts a card.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Dest {
    pub phase: Phase,
    pub waiting: bool,
}

impl Dest {
    fn done() -> Self {
        Dest { phase: Phase::done(), waiting: false }
    }
}

/// The names the fixed phases of boards saved before version 2 had, in the built-in Blueprint.
fn legacy_phase(old: &str, flow: Option<&Blueprint>) -> Option<(String, bool)> {
    let by_step = |step: StepType, fallback: &str, pick: fn(&Blueprint) -> Option<&blueprint::BlueprintPhase>| {
        flow.and_then(pick).filter(|p| p.step == step).map(|p| p.name.clone()).unwrap_or_else(|| fallback.to_string())
    };
    Some(match old {
        "inbox" => ("Inbox".into(), false),
        "planning" => (by_step(StepType::Agent, "Planning", |w| w.phases.first()), false),
        "ready" => (by_step(StepType::Agent, "Building", |w| w.phases.get(1)), true),
        "building" => (by_step(StepType::Agent, "Building", |w| w.phases.get(1)), false),
        "proving" => (by_step(StepType::Checks, "Proving", Blueprint::checks_phase), false),
        "review" => (by_step(StepType::Approval, "Review", |w| w.phases.iter().find(|p| p.step == StepType::Approval)), false),
        "shipped" => ("Done".into(), false),
        _ => return None,
    })
}

impl BoardState {
    /// The Blueprint a card follows: the version it started with, else the current one it was
    /// placed in, else the built-in one's name.
    pub(crate) fn flow_of(&self, card: &Card) -> Option<&Blueprint> {
        let placement = self.placements.get(&card.id);
        if let Some(pinned) = placement.and_then(|p| p.pinned.as_ref()) {
            return Some(pinned);
        }
        let name = placement.map(|p| p.blueprint.as_str()).unwrap_or(blueprint::DEFAULT_BLUEPRINT_NAME);
        self.blueprints.get(name).or_else(|| self.blueprints.get(blueprint::DEFAULT_BLUEPRINT_NAME)).or_else(|| self.blueprints.values().next())
    }

    /// The position of a card's phase in its Blueprint.
    pub(crate) fn index_of(&self, card: &Card) -> Option<usize> {
        self.flow_of(card)?.index_of(card.phase.as_str())
    }

    /// What the card is doing, by its phase's step type.
    pub(crate) fn stage_of(&self, card: &Card) -> Stage {
        if card.phase.is_inbox() {
            return Stage::Inbox;
        }
        if card.phase.is_done() {
            return Stage::Done;
        }
        let Some(flow) = self.flow_of(card) else { return Stage::Lost };
        let Some(at) = flow.index_of(card.phase.as_str()) else { return Stage::Lost };
        match flow.phases[at].step {
            StepType::Agent if flow.is_plan(at) => Stage::Plan,
            StepType::Agent if card.waiting => Stage::Queued,
            StepType::Agent => Stage::Build,
            StepType::Checks => Stage::Prove,
            StepType::Approval => Stage::Review,
            StepType::Task => Stage::Task,
            StepType::Wait => Stage::Wait,
            StepType::Deliver => Stage::Done,
        }
    }

    /// Whether the card sits in the plan phase.
    pub(crate) fn is_planning(&self, card: &Card) -> bool {
        self.stage_of(card) == Stage::Plan
    }

    /// Whether the card is in an agent phase, queued or started.
    pub(crate) fn is_building(&self, card: &Card) -> bool {
        matches!(self.stage_of(card), Stage::Queued | Stage::Build)
    }

    /// Whether the phase the card is in asks for a person before the card leaves it.
    pub(crate) fn leaves_waiting(&self, card: &Card) -> bool {
        let Some(flow) = self.flow_of(card) else { return false };
        flow.phase(card.phase.as_str()).is_some_and(|p| p.waits())
    }

    /// Where a move into phase index `at` of `flow` puts a card: queued when it enters an agent
    /// phase from before it, started when it comes back.
    fn dest_at(flow: &Blueprint, at: usize, forward: bool) -> Dest {
        let waiting = forward && flow.phases[at].step == StepType::Agent && !flow.is_plan(at);
        Dest { phase: Phase::new(flow.phases[at].name.clone()), waiting }
    }

    /// The first phase of the card's Blueprint, or Done when it has none.
    pub(crate) fn first_dest(&self, card: &Card) -> Dest {
        match self.flow_of(card) {
            Some(flow) if !flow.phases.is_empty() => Self::dest_at(flow, 0, true),
            _ => Dest::done(),
        }
    }

    /// Where a card from the Inbox goes when its plan is skipped: the phase after the plan phase,
    /// or the first phase when the Blueprint has no plan phase.
    pub(crate) fn after_plan_dest(&self, card: &Card) -> Dest {
        match self.flow_of(card) {
            // A plan phase that declares where it leads is followed; with a choice to make the
            // card waits in it, planned, for the choice.
            Some(flow) if flow.plan_phase().is_some_and(|p| !p.paths.is_empty()) => {
                let mut paths = flow.paths_from(0).into_iter().filter(|p| p.kind == blueprint::PathKind::Next);
                match (paths.next(), paths.next()) {
                    (Some(only), None) if only.when.is_none() => self.path_dest(card, flow, 0, only),
                    _ => Self::dest_at(flow, 0, true),
                }
            }
            Some(flow) if flow.plan_phase().is_some() => match flow.phases.get(1) {
                Some(p) if p.step != StepType::Deliver => Self::dest_at(flow, 1, true),
                _ => Dest::done(),
            },
            _ => self.next_dest(card).unwrap_or_else(|| self.first_dest(card)),
        }
    }

    /// The Inbox's paths, as the places they put a card: queued at the start of an agent phase.
    fn inbox_dests(&self, card: &Card) -> Vec<(Dest, Option<String>)> {
        let Some(flow) = self.flow_of(card) else { return vec![(Dest::done(), None)] };
        flow.inbox_paths()
            .into_iter()
            .map(|p| match p.to {
                blueprint::PathTo::Done | blueprint::PathTo::Finished => (Dest::done(), p.when),
                blueprint::PathTo::Phase(at) => (Self::dest_at(flow, at, true), p.when),
            })
            .collect()
    }

    /// What a card entering `to` from the Inbox lacks, when the board must not send it there by
    /// itself: a build past the plan phase with a plan that is not approved, or with neither a plan
    /// nor acceptance criteria to stand for one; checks with nothing built to check.
    pub(crate) fn entry_need(&self, card: &Card, to: &Dest) -> Option<&'static str> {
        if !card.phase.is_inbox() {
            return None;
        }
        let flow = self.flow_of(card)?;
        let at = flow.index_of(to.phase.as_str())?;
        match flow.phases[at].step {
            StepType::Agent if flow.plan_phase().is_some() && !flow.is_plan(at) => {
                let body = self.github.issues.get(&card.id).map(|m| m.body.as_str()).unwrap_or_default();
                match self.plans.get(&card.id).map(|p| p.state) {
                    Some(crate::PlanState::Approved) => None,
                    Some(crate::PlanState::Proposed) => Some("its plan still waits for your approval"),
                    Some(crate::PlanState::Denied) => Some("you sent its plan back"),
                    None if crate::engine::parse_criteria(body).is_empty() => Some("it has no plan and no acceptance criteria"),
                    None => None,
                }
            }
            StepType::Checks if !self.runs.get(&card.id).is_some_and(|r| r.worktree.is_some()) => {
                Some("nothing has been built for the checks to run on")
            }
            _ => None,
        }
    }

    /// Whether the card has been in the phase called `name`, by its timeline.
    fn has_visited(&self, card: &Card, name: &str) -> bool {
        card.phase == name
            || self.timelines.get(&card.id).is_some_and(|t| {
                t.iter().any(|e| matches!(&e.kind, TimelineKind::Moved { from, to, .. } if *from == name || *to == name))
            })
    }

    /// Whether going from the phase at `from` to the one at `at` is going forward. In a plain
    /// line that is file order. In a Blueprint that declares paths, back means a phase the card has
    /// already been in, wherever the file writes it.
    fn is_forward(&self, card: &Card, flow: &Blueprint, from: usize, at: usize) -> bool {
        if flow.declares_paths() {
            !self.has_visited(card, &flow.phases[at].name)
        } else {
            at > from
        }
    }

    /// Whether going from the card's phase to `dest` is coming back: into a phase it has been in
    /// that the file writes no later than the one it leaves. Going on again through later phases
    /// after a return is not, and every loop has at least one move that is.
    fn is_return(&self, card: &Card, dest: &Dest) -> bool {
        let (Some(flow), Some(from)) = (self.flow_of(card), self.index_of(card)) else { return false };
        let Some(at) = flow.index_of(dest.phase.as_str()) else { return false };
        // Starting a waiting card in its own phase moves it nowhere.
        at <= from && !(at == from && card.waiting) && self.has_visited(card, dest.phase.as_str())
    }

    /// Count the card's move to `dest` when it is a return. Call before the card moves.
    pub(crate) fn count_return(&mut self, card: &Card, dest: &Dest) {
        if self.is_return(card, dest) {
            *self.return_counts.entry(card.id).or_default().entry(dest.phase.to_string()).or_default() += 1;
        }
    }

    /// Where a path out of a card's phase puts it: queued when it enters an agent phase going
    /// forward, started when it comes back. A failure's way is always back.
    fn path_dest(&self, card: &Card, flow: &Blueprint, from: usize, path: blueprint::Path) -> Dest {
        match path.to {
            blueprint::PathTo::Done | blueprint::PathTo::Finished => Dest::done(),
            blueprint::PathTo::Phase(at) => {
                Self::dest_at(flow, at, path.kind == blueprint::PathKind::Next && self.is_forward(card, flow, from, at))
            }
        }
    }

    /// The paths out of the card's phase, as the places they put it.
    pub(crate) fn path_dests(&self, card: &Card) -> Vec<(blueprint::PathKind, Dest)> {
        if card.phase.is_inbox() {
            return self.inbox_dests(card).into_iter().map(|(d, _)| (blueprint::PathKind::Next, d)).collect();
        }
        let (Some(flow), Some(at)) = (self.flow_of(card), self.index_of(card)) else { return vec![] };
        flow.paths_from(at).into_iter().map(|p| (p.kind, self.path_dest(card, flow, at, p))).collect()
    }

    fn path_dest_of(&self, card: &Card, kind: blueprint::PathKind) -> Option<Dest> {
        self.path_dests(card).into_iter().find(|(k, _)| *k == kind).map(|(_, d)| d)
    }

    /// Where the card may go forward from its phase, in the order of the file, each with its
    /// condition.
    pub(crate) fn next_paths(&self, card: &Card) -> Vec<(Dest, Option<String>)> {
        if card.phase.is_inbox() {
            return self.inbox_dests(card);
        }
        let (Some(flow), Some(at)) = (self.flow_of(card), self.index_of(card)) else { return vec![] };
        flow.paths_from(at)
            .into_iter()
            .filter(|p| p.kind == blueprint::PathKind::Next)
            .map(|p| {
                let when = p.when.clone();
                (self.path_dest(card, flow, at, p), when)
            })
            .collect()
    }

    /// Whether where the card goes next takes judgment: its phase has several destinations, or a
    /// condition on the only one.
    pub(crate) fn has_choice(&self, card: &Card) -> bool {
        let paths = self.next_paths(card);
        paths.len() > 1 || paths.iter().any(|(_, when)| when.is_some())
    }

    /// The phase after the card's own: Done after the last, and in place of a delivery, which
    /// the board does itself. None when there is a choice to make: the board never makes it.
    pub(crate) fn next_dest(&self, card: &Card) -> Option<Dest> {
        if self.has_choice(card) {
            return None;
        }
        Some(self.path_dest_of(card, blueprint::PathKind::Next).unwrap_or_else(Dest::done))
    }

    /// Whether a path out of the card's phase ends it with nothing delivered.
    pub(crate) fn may_finish(&self, card: &Card) -> bool {
        let Some(flow) = self.flow_of(card) else { return false };
        let paths = if card.phase.is_inbox() {
            flow.inbox_paths()
        } else {
            self.index_of(card).map(|at| flow.paths_from(at)).unwrap_or_default()
        };
        paths.iter().any(|p| p.to == blueprint::PathTo::Finished)
    }

    /// The approval a path out of the card's phase enters, if one does.
    pub(crate) fn review_dest(&self, card: &Card) -> Option<Dest> {
        let flow = self.flow_of(card)?;
        let approval = |d: &Dest| flow.phase(d.phase.as_str()).is_some_and(|p| p.step == StepType::Approval);
        self.next_paths(card).into_iter().map(|(d, _)| d).find(approval)
    }

    /// The destinations in words, with their conditions.
    pub(crate) fn choice_words(&self, card: &Card) -> String {
        let words: Vec<String> = self
            .next_paths(card)
            .into_iter()
            .map(|(d, when)| match when {
                Some(when) => format!("{} (when {when})", d.phase),
                None => d.phase.to_string(),
            })
            .collect();
        words.join(", or ")
    }

    /// Where a failed check sends the card: the phase named in `on_fail`, else the nearest agent
    /// phase before it.
    pub(crate) fn back_dest(&self, card: &Card) -> Option<Dest> {
        self.path_dest_of(card, blueprint::PathKind::Fail)
    }

    /// Where changes requested on a pull request send the card: the way back from the approval it
    /// is in.
    pub(crate) fn rework_dest(&self, card: &Card) -> Option<Dest> {
        self.back_dest(card)
    }

    /// Where a move to the phase called `to` puts the card, or none if the Blueprint has no such
    /// phase. A delivery's own phase is Done: the card never sits in it.
    pub(crate) fn dest_named(&self, card: &Card, to: &Phase) -> Option<Dest> {
        if to.is_inbox() {
            return Some(Dest { phase: Phase::inbox(), waiting: false });
        }
        if to.is_done() {
            return Some(Dest::done());
        }
        let flow = self.flow_of(card)?;
        let at = flow.index_of(to.as_str())?;
        if flow.phases[at].step == StepType::Deliver {
            return Some(Dest::done());
        }
        let forward = self.index_of(card).map_or(!card.phase.is_done(), |from| self.is_forward(card, flow, from, at));
        Some(Self::dest_at(flow, at, forward))
    }

    /// Put a card in the review phase of the default Blueprint, or leave it in the Inbox when the
    /// Blueprint has none. For cards the board makes itself, such as a Retro.
    pub(crate) fn put_in_review(&self, card: &mut Card) {
        let flow = self.blueprints.get(blueprint::DEFAULT_BLUEPRINT_NAME).or_else(|| self.blueprints.values().next());
        let review = flow.and_then(|f| f.phases.iter().find(|p| p.step == StepType::Approval));
        card.phase = review.map(|p| Phase::new(p.name.clone())).unwrap_or_else(Phase::inbox);
        card.waiting = false;
    }

    /// An agent is to work on the card in the phase called `phase`: no earlier review counts
    /// any more, and, when that work has to pass the checks, neither do earlier passes.
    pub(crate) fn note_agent_work(&mut self, card: crate::CardId, phase: &str) {
        let Some(flow) = self.cards.iter().find(|c| c.id == card).and_then(|c| self.flow_of(c)) else { return };
        let Some(at) = flow.index_of(phase).filter(|at| flow.phases[*at].step == StepType::Agent) else { return };
        let (flow, checks) = (flow.clone(), flow.checks_apply_after(at));
        if checks {
            self.unchecked.insert(card);
        }
        self.owe_reviews(card, &flow, phase);
    }

    /// The card's work changed in the agent phase called `phase`: no review of it counts any
    /// more. A review that failed or never ran stays owed, wherever the card has got to.
    fn owe_reviews(&mut self, card: crate::CardId, flow: &Blueprint, phase: &str) {
        let Some(at) = flow.index_of(phase) else { return };
        let (required, some) = flow.reviews_after(at);
        // Once a card has needed a review, later work on it needs one too.
        if !some && required.is_empty() && !self.reviews.contains_key(&card) {
            return;
        }
        let marks = self.reviews.entry(card).or_default();
        marks.retain(|_, cleared| !*cleared);
        marks.extend(required.into_iter().map(|name| (name, false)));
    }

    /// A review in the phase called `phase` cleared the card's work, where the card needs one.
    pub(crate) fn clear_review(&mut self, card: crate::CardId, phase: &str) {
        let reviews = self.cards.iter().find(|c| c.id == card).and_then(|c| self.flow_of(c)?.phase(phase)).is_some_and(|p| p.reviews());
        if let Some(marks) = self.reviews.get_mut(&card).filter(|_| reviews) {
            marks.insert(phase.to_string(), true);
        }
    }

    /// The reviewing phases, any of which the card still has to get through: the first whose
    /// review failed or is owed; else, when nothing has reviewed the work as it is, all of them.
    pub(crate) fn owed_reviews(&self, card: &Card) -> Vec<&str> {
        let (Some(marks), Some(flow)) = (self.reviews.get(&card.id), self.flow_of(card)) else { return vec![] };
        let reviewing: Vec<&str> = flow.phases.iter().filter(|p| p.reviews()).map(|p| p.name.as_str()).collect();
        if let Some(owed) = reviewing.iter().find(|name| marks.get(**name) == Some(&false)) {
            return vec![owed];
        }
        if reviewing.iter().any(|name| marks.get(*name) == Some(&true)) {
            return vec![];
        }
        reviewing
    }

    /// Whether the card sits in a reviewing phase it still has to get through.
    pub(crate) fn owes_review_here(&self, card: &Card) -> bool {
        let failed_here = self.reviews.get(&card.id).and_then(|marks| marks.get(card.phase.as_str())) == Some(&false);
        failed_here || self.owed_reviews(card).contains(&card.phase.as_str())
    }

    /// An agent has run on the card. A run can be resumed while the card sits in a later phase,
    /// and still changes the work there. No earlier Proving run has seen it.
    pub(crate) fn note_agent_run(&mut self, card: crate::CardId) {
        let Some(c) = self.cards.iter().find(|c| c.id == card) else { return };
        let Some(flow) = self.flow_of(c) else { return };
        let here = flow.phase(c.phase.as_str()).filter(|p| p.step == StepType::Agent);
        if let Some(phase) = here.or_else(|| flow.build_phase()).map(|p| p.name.clone()) {
            self.note_agent_work(card, &phase);
        }
        self.supersede_proving(card);
    }

    /// The card is taking on `new` in place of `old` (none: nothing it was held to is kept or
    /// can be trusted, as for a card back in the Inbox). Unless `new` has the same phases in the
    /// same order, checking the same things along the same paths, the checks already passed may
    /// not cover the work an agent has done, so they have to pass again.
    pub(crate) fn hold_to_version(&mut self, card: crate::CardId, old: Option<&Blueprint>, new: &Blueprint) {
        // What decides whether passed checks cover the work: the phases, their order, what the
        // checks phases run and the paths between them. Not wording, such as prompts.
        fn shape(flow: &Blueprint) -> impl PartialEq + '_ {
            let phases: Vec<_> = flow
                .phases
                .iter()
                .map(|p| {
                    let ways: Vec<&str> = p.paths.iter().map(|path| path.to.as_str()).collect();
                    let back = p.on_fail.as_ref().map(|f| f.back_to.as_str());
                    let checks = (p.project_checks, &p.checklist, &p.commands, p.judge_criteria, p.review);
                    (&p.name, p.step, checks, ways, &p.approved, &p.changes, back)
                })
                .collect();
            let inbox: Vec<&str> = flow.inbox.iter().map(|path| path.to.as_str()).collect();
            (phases, inbox)
        }
        let differs = old.is_none_or(|old| shape(old) != shape(new));
        let applies = new.checks_phase().is_some()
            && new.phases.iter().enumerate().any(|(at, p)| p.step == StepType::Agent && new.checks_apply_after(at));
        if !differs || !applies || !self.runs.contains_key(&card) {
            return;
        }
        self.unchecked.insert(card);
        let here = self.cards.iter().find(|c| c.id == card).and_then(|c| new.phase(c.phase.as_str())).filter(|p| p.step == StepType::Agent);
        if let Some(phase) = here.or_else(|| new.build_phase()) {
            self.owe_reviews(card, new, &phase.name);
        }
        self.supersede_proving(card);
    }

    /// No Proving run so far counts for the card's work as it now stands.
    fn supersede_proving(&mut self, card: crate::CardId) {
        *self.work_changes.entry(card).or_default() += 1;
        for run in self.proving.get_mut(&card).into_iter().flat_map(|p| p.runs.iter_mut()) {
            run.superseded = true;
        }
    }

    /// Put the card at `dest`, joining the queue when it waits. Status is the caller's.
    pub(crate) fn put_card(&mut self, card: crate::CardId, dest: &Dest) {
        self.note_agent_work(card, dest.phase.as_str());
        if dest.waiting {
            self.join_waiting(card);
        }
        if let Some(c) = self.cards.iter_mut().find(|c| c.id == card) {
            c.phase = dest.phase.clone();
            c.waiting = dest.waiting;
        }
    }

    /// Put a card at the bottom of the queue of cards waiting to start. Call before the card's
    /// phase changes, so the cards already waiting keep their places above it.
    pub(crate) fn join_waiting(&mut self, card: crate::CardId) {
        self.waiting_order = crate::plans::ordered_waiting(self).iter().map(|c| c.id).collect();
        self.waiting_order.retain(|id| *id != card);
        self.waiting_order.push(card);
    }
}

/// Whether a Blueprint has a plan phase.
fn file_plan(flow: Option<&Blueprint>) -> bool {
    flow.is_some_and(|w| w.plan_phase().is_some())
}

/// One Kanban column: its name and its step type.
pub(crate) struct ColumnDef {
    pub name: String,
    pub step: Option<StepType>,
    pub plan: bool,
    /// A wait phase: what it waits for.
    pub waiting_for: Option<String>,
}

impl Engine {
    /// The default Blueprint's phases, as the board last read them.
    fn default_flow(&self) -> Option<&Blueprint> {
        let state = &self.state;
        state.blueprints.get(blueprint::DEFAULT_BLUEPRINT_NAME).or_else(|| state.blueprints.values().next())
    }

    /// The project's blueprint file as the board reads it now, else the built-in one.
    pub(crate) fn blueprint_file(&self) -> Option<blueprint::BlueprintFile> {
        self.project_blueprints(self.project_folder.as_deref().unwrap_or(""))
            .ok()
            .or_else(|| blueprint::parse(blueprint::DEFAULT_BLUEPRINT).ok())
    }

    /// The name of the Blueprint the Kanban shows when none is chosen.
    pub(crate) fn default_flow_name(&self) -> String {
        self.blueprint_file()
            .map(|f| f.default)
            .or_else(|| self.state.blueprints.keys().next().cloned())
            .unwrap_or_else(|| blueprint::DEFAULT_BLUEPRINT_NAME.to_string())
    }

    /// The Kanban columns of the Blueprint called `name` (the default when there is none of that
    /// name): Inbox, its phases, then Done.
    pub(crate) fn column_defs_for(&self, name: &str) -> Vec<ColumnDef> {
        let file = self.blueprint_file();
        let flow = file
            .as_ref()
            .and_then(|f| f.blueprints.get(name).or_else(|| f.blueprints.get(&f.default)))
            .or_else(|| self.state.blueprints.get(name))
            .or_else(|| self.default_flow());
        let phases = flow.map(|w| w.phases.clone()).unwrap_or_default();
        let plan = file_plan(flow);
        let mut out = vec![ColumnDef { name: Phase::INBOX.into(), step: None, plan: false, waiting_for: None }];
        out.extend(phases.iter().enumerate().map(|(i, p)| ColumnDef {
            name: p.name.clone(),
            step: Some(p.step),
            plan: plan && i == 0,
            waiting_for: (p.step == StepType::Wait).then(|| wait_words(p)),
        }));
        out.push(ColumnDef { name: Phase::DONE.into(), step: None, plan: false, waiting_for: None });
        out
    }

    /// The Blueprint a card follows: where it was placed, else the default.
    pub(crate) fn flow_name_of(&self, card: crate::CardId) -> String {
        self.state.placements.get(&card).map(|p| p.blueprint.clone()).unwrap_or_else(|| self.default_flow_name())
    }

    /// Inbox cards whose labels match more than one Blueprint. They cannot leave the Inbox until
    /// a label is removed, and show on every Blueprint's board so they are not lost.
    pub(crate) fn label_conflicts(&self) -> Vec<crate::LabelConflict> {
        let Some(file) = self.blueprint_file() else { return vec![] };
        self.state
            .cards
            .iter()
            .filter(|c| c.phase.is_inbox())
            .filter_map(|c| {
                let labels = self.state.github.issues.get(&c.id)?.labels.as_slice();
                file.for_labels(labels).err().map(|reason| crate::LabelConflict { card: c.id, reason })
            })
            .collect()
    }

    /// Why this card may not leave the Inbox: its labels match more than one Blueprint.
    pub(crate) fn label_conflict(&self, card: crate::CardId) -> Option<String> {
        self.label_conflicts().into_iter().find(|c| c.card == card).map(|c| c.reason)
    }

    /// The column a card shows in: its phase's, else the first with the same step type, else Inbox.
    pub(crate) fn column_of(&self, defs: &[ColumnDef], card: &Card) -> usize {
        let last = defs.len() - 1;
        if card.phase.is_done() {
            return last;
        }
        if let Some(i) = defs.iter().take(last).position(|d| d.name == card.phase.as_str()) {
            return i;
        }
        let step = self.state.flow_of(card).and_then(|f| f.phase(card.phase.as_str())).map(|p| p.step);
        step.and_then(|s| defs.iter().take(last).position(|d| d.step == Some(s))).unwrap_or(0)
    }

    /// A phase as a person reads it: its name.
    pub(crate) fn phase_label(&self, phase: &Phase) -> String {
        phase.to_string()
    }

    /// The person's task the card waits on, with the phase's instructions; None outside a task phase.
    pub(crate) fn person_task(&self, card: &Card) -> Option<crate::types::PersonTask> {
        if self.state.stage_of(card) != Stage::Task {
            return None;
        }
        let phase = self.state.flow_of(card)?.phase(card.phase.as_str())?;
        Some(crate::types::PersonTask { phase: card.phase.clone(), instructions: phase.prompt.clone().unwrap_or_default() })
    }

    /// The question an approval phase asks the person, if its Blueprint wrote one.
    pub(crate) fn approval_question(&self, card: &Card) -> Option<crate::types::PersonTask> {
        if self.state.stage_of(card) != Stage::Review {
            return None;
        }
        let phase = self.state.flow_of(card)?.phase(card.phase.as_str())?;
        let question = phase.prompt.clone().filter(|p| !p.trim().is_empty())?;
        Some(crate::types::PersonTask { phase: card.phase.clone(), instructions: question })
    }

    /// What the card in a wait phase waits for; None outside one.
    pub(crate) fn waiting_for(&self, card: &Card) -> Option<crate::types::WaitingFor> {
        if self.state.stage_of(card) != Stage::Wait {
            return None;
        }
        let phase = self.state.flow_of(card)?.phase(card.phase.as_str())?;
        Some(crate::types::WaitingFor {
            phase: card.phase.clone(),
            description: wait_words(phase),
            file: phase.file.clone(),
        })
    }

    /// The newer version of a started card's Blueprint, with the phase the card would land in.
    /// None when the card follows the current version, is in the Inbox or Done, or its Blueprint
    /// is no longer in the file.
    pub(crate) fn blueprint_update(&self, card: &Card) -> Option<crate::types::BlueprintUpdate> {
        let state = &self.state;
        let placement = state.placements.get(&card.id)?;
        let pinned = placement.pinned.as_ref()?;
        let current = state.blueprints.get(&placement.blueprint)?;
        let current_skills = state.blueprint_skills.get(&placement.blueprint).cloned().unwrap_or_default();
        let current_instructions = state.blueprint_instructions.get(&placement.blueprint).map(String::as_str).unwrap_or_default();
        let instructions_changed = placement.pinned_instructions.as_deref().is_some_and(|kept| kept != current_instructions);
        if (pinned == current && placement.pinned_skills == current_skills && !instructions_changed) || card.phase.is_inbox() || card.phase.is_done() {
            return None;
        }
        let dest = Self::landing(card, pinned, current);
        let changed_skills = placement
            .pinned_skills
            .keys()
            .chain(current_skills.keys())
            .collect::<std::collections::BTreeSet<_>>()
            .into_iter()
            .filter(|n| placement.pinned_skills.get(*n) != current_skills.get(*n))
            .cloned()
            .collect();
        Some(crate::types::BlueprintUpdate { blueprint: placement.blueprint.clone(), lands_in: dest.phase, changed_skills, instructions_changed })
    }

    /// Where a card in `old` lands in `new`: the phase of the same name, else the one in the same
    /// place of the same step type, else the first of that step type, else the first phase.
    fn landing(card: &Card, old: &Blueprint, new: &Blueprint) -> Dest {
        if new.phases.is_empty() {
            return Dest::done();
        }
        let step = old.phase(card.phase.as_str()).map(|p| p.step);
        let at = new
            .index_of(card.phase.as_str())
            .or_else(|| old.index_of(card.phase.as_str()).filter(|i| new.phases.get(*i).map(|p| p.step) == step))
            .or_else(|| new.phases.iter().position(|p| Some(p.step) == step))
            .unwrap_or(0);
        if new.phases[at].step == StepType::Deliver {
            return Dest::done();
        }
        BoardState::dest_at(new, at, card.waiting)
    }

    /// Why the card is not moved to `dest`: that would bring it back to the phase once more than
    /// its limit, the phase's `max_returns` or else `retries`.
    pub(crate) fn return_limit_refusal(&self, state: &BoardState, card: &Card, dest: &Dest, retries: u32) -> Option<String> {
        if !state.is_return(card, dest) {
            return None;
        }
        let limit = state.flow_of(card).and_then(|f| f.phase(dest.phase.as_str())).and_then(|p| p.max_returns).unwrap_or(retries);
        let count = state.return_counts.get(&card.id).and_then(|c| c.get(dest.phase.as_str())).copied().unwrap_or(0);
        (count >= limit).then(|| {
            format!(
                "Stopped: this card has come back to {to} {count} time(s) and the limit is {limit}, so it was not sent from {from} to {to} again. Fix: decide where it goes and move it there, which starts the count over.",
                to = dest.phase,
                from = card.phase
            )
        })
    }

    /// The project's retry limit, the limit on returns for a phase that states none.
    pub(crate) fn project_retries(&self, state: &BoardState) -> u32 {
        let repo = self.project_folder.as_deref().or(state.orchestrator.repo.as_deref()).unwrap_or("");
        self.project_config(repo).map(|c| c.limits.retries).unwrap_or_else(|_| crate::config::default_retries())
    }

    /// Stop the card for the founder when moving it to `dest` would pass its limit on returns.
    /// Returns the explanation, which is also on its timeline.
    pub(crate) fn stop_at_return_limit(&self, next: &mut BoardState, card: &Card, dest: &Dest) -> Option<String> {
        let retries = self.project_retries(next);
        let reason = self.return_limit_refusal(next, card, dest, retries)?;
        if let Some(c) = next.cards.iter_mut().find(|c| c.id == card.id) {
            c.status = crate::Status::NeedsYou;
        }
        self.record(next, card.id, TimelineKind::Decision, reason.clone());
        Some(reason)
    }

    /// The card's work in its phase is done. With one unconditional destination declared, the
    /// board follows it, where an agent may. With a choice, the Orchestrator makes it; when it is
    /// off, or the phase asks for a person, the card waits for the founder to pick.
    pub(crate) fn leave_finished_phase(&self, next: &mut BoardState, card: crate::CardId) -> Vec<crate::Event> {
        let Some(c) = next.cards.iter().find(|c| c.id == card).cloned() else { return vec![] };
        if self.hold_for_question(next, card) {
            return vec![];
        }
        let stage = next.stage_of(&c);
        if next.has_choice(&c) {
            if next.orchestrator.enabled && !(stage == Stage::Build && next.leaves_waiting(&c)) {
                let news = format!("Card #{card} is done in {} and has a choice of paths: read_card, then take_path, or ask_founder if none fits.", c.phase);
                self.wake_for(next, news, false);
            } else {
                self.wait_for_pick(next, &c);
            }
            return vec![];
        }
        let declared = next.flow_of(&c).and_then(|f| f.phase(c.phase.as_str())).is_some_and(|p| !p.paths.is_empty());
        // Work nothing checks goes straight to the person who judges it. This puts it in front of
        // them and approves nothing: without it the card sits with nothing left to press.
        let hands_over = stage == Stage::Build
            && !next.leaves_waiting(&c)
            && next.flow_of(&c).is_some_and(|f| {
                f.checks_phase().is_none() && next.next_dest(&c).and_then(|to| f.phase(to.phase.as_str())).is_some_and(|p| p.step == StepType::Approval)
            });
        let Some(to) = next.next_dest(&c).filter(|_| (declared || hands_over) && c.status == crate::Status::Idle) else { return vec![] };
        let to_checks = next.flow_of(&c).and_then(|f| f.phase(to.phase.as_str())).is_some_and(|p| p.step == StepType::Checks);
        // A build leaves for its checks by running them (`prepare_follow_up`).
        if (stage == Stage::Build && to_checks) || (!hands_over && self.agent_refusal(next, &c, &to).is_some()) {
            return vec![];
        }
        if self.stop_at_return_limit(next, &c, &to).is_some() {
            return vec![];
        }
        next.count_return(&c, &to);
        next.put_card(card, &to);
        // Back into a phase it has built in: the finished run is not work done there again.
        let again = next.cards.iter().any(|c| c.id == card && next.stage_of(c) == Stage::Build);
        if let Some(run) = next.runs.get_mut(&card).filter(|_| again) {
            run.rework = true;
        }
        let (from, to) = (c.phase.clone(), to.phase);
        self.record(
            next,
            card,
            TimelineKind::Moved { from: from.clone(), to: to.clone(), by: crate::Mover::Agent },
            format!("Moved from {from} to {to}: the only path out of {from}"),
        );
        let news = if again { " It needs new work there: resume_worker." } else { "" };
        self.wake_for(next, format!("Card #{card} moved on to {to}.{news}"), false);
        vec![crate::Event::CardMoved { card, from, to, by: crate::Mover::Agent }]
    }

    /// A card in the Inbox has just become a Ticket: send it on by the Inbox's one unconditional
    /// path. With a choice, or without what the phase needs, it stays for the Orchestrator to
    /// route, or for the founder when that is off. True when it left the Inbox.
    pub(crate) fn enter_from_inbox(&self, next: &mut BoardState, card: crate::CardId) -> bool {
        let Some(c) = next.cards.iter().find(|c| c.id == card).cloned() else { return false };
        if let Some(dest) = next.next_dest(&c).filter(|to| next.entry_need(&c, to).is_none()) {
            self.stand_as_written(next, card, &dest);
            next.put_card(card, &dest);
            return true;
        }
        if next.orchestrator.enabled {
            let news = format!("Card #{card} is a Ticket in the Inbox waiting to be routed: read_card, then take_path, or ask_founder if none fits.");
            self.wake_for(next, news, false);
        } else {
            self.wait_for_pick(next, &c);
        }
        false
    }

    /// A Ticket leaving the Inbox past the plan phase, by a Blueprint that says its Inbox may:
    /// its acceptance criteria stand in for a plan, recorded as such so a Worker can start. Call
    /// before the card moves. Nothing is recorded when it lacks them or already has a plan.
    pub(crate) fn stand_as_written(&self, next: &mut BoardState, card: crate::CardId, to: &Dest) {
        let Some(c) = next.cards.iter().find(|c| c.id == card) else { return };
        let Some(flow) = next.flow_of(c).filter(|f| !f.inbox.is_empty() && f.plan_phase().is_some()) else { return };
        let builds = flow.index_of(to.phase.as_str()).is_some_and(|at| !flow.is_plan(at) && flow.phases[at].step == StepType::Agent);
        if !builds || !c.phase.is_inbox() || c.kind != crate::CardKind::Ticket || next.plans.contains_key(&card) || next.entry_need(c, to).is_some() {
            return;
        }
        next.plans.insert(
            card,
            crate::Plan {
                summary: String::new(),
                // Left to the project's own default, settled when the build starts.
                proof_kinds: vec![],
                criteria: vec![],
                split: vec![],
                pr_group: vec![card],
                state: crate::PlanState::Approved,
                notes: vec![],
                approved_at: Some(self.ports.clock.now_unix()),
            },
        );
        let text = format!("No plan: the Inbox of its Blueprint leads to {}, so the Ticket is built as written.", to.phase);
        self.record(next, card, TimelineKind::Decision, text);
    }

    /// Stop a card with a choice of paths for the founder, saying what the choice is.
    pub(crate) fn wait_for_pick(&self, next: &mut BoardState, card: &Card) {
        let text = format!("{} can lead to {}. Pick where this goes: move it there.", card.phase, next.choice_words(card));
        if let Some(c) = next.cards.iter_mut().find(|c| c.id == card.id) {
            c.status = crate::Status::NeedsYou;
        }
        self.record(next, card.id, TimelineKind::Decision, text);
    }

    /// Apply `UseCurrentBlueprint`: move a started card to the current version of its Blueprint.
    pub(crate) fn use_current_blueprint(
        &self,
        next: &mut BoardState,
        card: crate::CardId,
    ) -> Result<Vec<crate::Event>, crate::EngineError> {
        use crate::{EngineError, Event, Mover, TimelineKind};
        let found = next
            .cards
            .iter()
            .find(|c| c.id == card)
            .cloned()
            .ok_or_else(|| EngineError::Invalid(format!("card #{card} is not on the board. Fix: sync, then open a card from the board.")))?;
        if found.status == crate::Status::Running {
            return Err(EngineError::Invalid(format!(
                "card #{card} has a run going. Fix: wait for it to stop, then move it to the new version."
            )));
        }
        let name = next.placements.get(&card).map(|p| p.blueprint.clone()).unwrap_or_default();
        let kept = next.placements.get(&card).and_then(|p| p.pinned.clone());
        let (Some(pinned), Some(current)) = (kept, next.blueprints.get(&name).cloned()) else {
            return Err(EngineError::Invalid(format!("card #{card} has no newer Blueprint version to move to.")));
        };
        let current_skills = next.blueprint_skills.get(&name).cloned().unwrap_or_default();
        let kept_skills = next.placements.get(&card).map(|p| p.pinned_skills.clone()).unwrap_or_default();
        let current_instructions = next.blueprint_instructions.get(&name).cloned();
        let instructions_changed = next
            .placements
            .get(&card)
            .and_then(|p| p.pinned_instructions.as_deref())
            .is_some_and(|kept| kept != current_instructions.as_deref().unwrap_or_default());
        if (pinned == current && kept_skills == current_skills && !instructions_changed) || found.phase.is_inbox() || found.phase.is_done() {
            return Err(EngineError::Invalid(format!("card #{card} already follows the current version of {name}.")));
        }
        let dest = Self::landing(&found, &pinned, &current);
        next.hold_to_version(card, Some(&pinned), &current);
        if let Some(p) = next.placements.get_mut(&card) {
            p.pinned = Some(current);
            p.pinned_skills = current_skills;
            p.skills_read = next.blueprint_skills.contains_key(&name);
            p.pinned_instructions = current_instructions;
        }
        next.put_card(card, &dest);
        next.return_counts.remove(&card);
        let (from, to) = (found.phase.clone(), dest.phase.clone());
        self.record(
            next,
            card,
            TimelineKind::Moved { from: from.clone(), to: to.clone(), by: Mover::Founder },
            format!("You moved this card to the newer version of {name}: {from} to {to}"),
        );
        Ok(vec![Event::CardMoved { card, from, to, by: Mover::Founder }])
    }

    /// Where a card stands in its Blueprint, once the board has seen it.
    pub fn placement(&self, card: crate::CardId) -> Option<Placement> {
        self.state.placements.get(&card).cloned()
    }

    /// Bring the board up to date before it is saved: read the Blueprints, stamp the version and
    /// give every card its placement. A card takes its Blueprint from its labels while it is still
    /// in the Inbox, then keeps it. Cheap and idempotent, so it runs on load and before every save.
    pub(crate) fn place_cards(&self, state: &mut BoardState) {
        state.version = BOARD_VERSION;
        let file = self.project_blueprints(self.project_folder.as_deref().unwrap_or("")).ok();
        match &file {
            Some(file) if self.project_folder.is_some() || state.blueprints.is_empty() => {
                state.blueprints = file.blueprints.clone();
                // The skills' text is part of each version; read only when the Project is known.
                if let Some(repo) = self.project_folder.as_deref() {
                    state.blueprint_skills = file
                        .blueprints
                        .iter()
                        .map(|(name, w)| {
                            // The rubrics are kept with the skills: part of the version a Card starts with.
                            let mut texts = self.current_skill_texts(repo, w);
                            texts.extend(self.current_rubric_texts(repo));
                            (name.clone(), texts)
                        })
                        .collect();
                    state.blueprint_instructions = file
                        .blueprints
                        .keys()
                        .map(|name| (name.clone(), self.current_instructions(repo, name).unwrap_or_default()))
                        .collect();
                }
            }
            None if state.blueprints.is_empty() => {
                if let Ok(file) = blueprint::parse(blueprint::DEFAULT_BLUEPRINT) {
                    state.blueprints = file.blueprints;
                }
            }
            _ => {}
        }
        let live: std::collections::BTreeSet<_> = state.cards.iter().map(|c| c.id).collect();
        state.placements.retain(|id, _| live.contains(id));
        let mut placed = std::collections::BTreeMap::new();
        // Cards with no version kept that holds: back in the Inbox, or the one kept fails the floor.
        let mut taken_on: Vec<(crate::CardId, Blueprint)> = vec![];
        for card in &state.cards {
            let kept = state.placements.get(&card.id).map(|p| p.blueprint.clone());
            let blueprint = match kept {
                Some(w) if !card.phase.is_inbox() => w,
                _ => {
                    let labels = state.github.issues.get(&card.id).map(|m| m.labels.as_slice()).unwrap_or_default();
                    file.as_ref()
                        .and_then(|f| f.for_labels(labels).ok().map(|(name, _)| name.to_string()))
                        .unwrap_or_else(|| blueprint::DEFAULT_BLUEPRINT_NAME.to_string())
                }
            };
            // A card that has started keeps the version it started with, unless that version no
            // longer holds the safety floor; it then takes the current one.
            let kept = state
                .placements
                .get(&card.id)
                .filter(|p| p.blueprint == blueprint)
                .filter(|p| p.pinned.as_ref().is_some_and(|w| blueprint::holds_floor(&blueprint, w)));
            let (pinned, pinned_skills, skills_read, pinned_instructions) = if card.phase.is_inbox() {
                // Held to the current version already, so a move out is judged by it.
                if let (Some(_), Some(new)) = (state.placements.get(&card.id), state.blueprints.get(&blueprint)) {
                    taken_on.push((card.id, new.clone()));
                }
                (None, Default::default(), false, None)
            } else if let Some(p) = kept {
                (
                    p.pinned.clone(),
                    p.pinned_skills.clone(),
                    p.skills_read,
                    p.pinned_instructions.clone().or_else(|| state.blueprint_instructions.get(&blueprint).cloned()),
                )
            } else {
                // Out of the Inbox: take the current version, skills included.
                if let (Some(_), Some(new)) = (state.placements.get(&card.id), state.blueprints.get(&blueprint)) {
                    taken_on.push((card.id, new.clone()));
                }
                (
                    state.blueprints.get(&blueprint).cloned(),
                    state.blueprint_skills.get(&blueprint).cloned().unwrap_or_default(),
                    state.blueprint_skills.contains_key(&blueprint),
                    state.blueprint_instructions.get(&blueprint).cloned(),
                )
            };
            let step = pinned
                .as_ref()
                .or_else(|| state.blueprints.get(&blueprint))
                .and_then(|w| w.phase(card.phase.as_str()))
                .map(|p| p.step)
                .filter(|_| !card.phase.is_inbox() && !card.phase.is_done());
            placed.insert(
                card.id,
                Placement { blueprint, phase: card.phase.to_string(), step, waiting: card.waiting, pinned, pinned_skills, skills_read, pinned_instructions },
            );
        }
        state.placements = placed;
        for (card, new) in taken_on {
            state.hold_to_version(card, None, &new);
        }
    }

    /// Bring a board saved before version 2 up to date: the fixed phase names become the
    /// Blueprint's own, and a card that was Ready is waiting inside its build phase. A version 1
    /// board knows each card's phase name already, in its placement.
    pub(crate) fn migrate(&self, state: &mut BoardState) {
        if state.version >= BOARD_VERSION {
            return;
        }
        let file = self.project_blueprints(self.project_folder.as_deref().unwrap_or("")).ok();
        let flow_named = |name: &str| {
            file.as_ref().and_then(|f| f.blueprints.get(name).or_else(|| f.blueprints.get(&f.default)))
        };
        let placements = state.placements.clone();
        let mut flows = std::collections::BTreeMap::new();
        for card in state.cards.iter_mut() {
            let name = placements.get(&card.id).map(|p| p.blueprint.clone()).unwrap_or_else(|| blueprint::DEFAULT_BLUEPRINT_NAME.to_string());
            let flow = flow_named(&name);
            flows.insert(card.id, name);
            match placements.get(&card.id) {
                Some(p) if state.version == 1 => {
                    card.phase = Phase::new(p.phase.clone());
                    card.waiting = p.waiting;
                }
                _ => {
                    if let Some((phase, waiting)) = legacy_phase(card.phase.as_str(), flow) {
                        card.phase = Phase::new(phase);
                        card.waiting = waiting;
                    }
                }
            }
        }
        for (id, entries) in state.timelines.iter_mut() {
            let flow = flows.get(id).and_then(|n| flow_named(n));
            let fix = |p: &mut Phase| {
                if let Some((name, _)) = legacy_phase(p.as_str(), flow) {
                    *p = Phase::new(name);
                }
            };
            for e in entries.iter_mut() {
                match &mut e.kind {
                    crate::TimelineKind::Moved { from, to, .. } | crate::TimelineKind::MoveRefused { from, to, .. } => {
                        fix(from);
                        fix(to);
                    }
                    _ => {}
                }
            }
        }
        state.version = BOARD_VERSION;
    }
}

/// What a wait phase waits for, in words: its own description, else the file it names.
pub(crate) fn wait_words(phase: &crate::blueprint::BlueprintPhase) -> String {
    match (phase.prompt.as_deref().filter(|p| !p.trim().is_empty()), phase.file.as_deref()) {
        (Some(p), _) => p.to_string(),
        (None, Some(f)) => format!("The file {f} to appear."),
        (None, None) => String::new(),
    }
}
