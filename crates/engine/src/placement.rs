//! Where a card stands in its Blueprint, and where it goes next. A card's `phase` is the name of
//! one of its Blueprint's places (a step, Checks or Review), or Inbox or Done; `waiting` says it is
//! queued at the start of an agent's step. What the board does with a card follows from the kind
//! of place and the order of the steps, read from `BoardState::blueprints`, never from a name.

use serde::{Deserialize, Serialize};

use crate::blueprint::{self, Blueprint, Path, PathTo, StepType};
use crate::{BoardState, Card, Engine, Phase, TimelineKind};

/// The version of the saved board. 0 (no field) is a board saved before placements existed; 1
/// kept the phase in a fixed list of seven; 2 held the name of a phase; 3 has Blueprints of steps.
pub const BOARD_VERSION: u32 = 3;

/// A card's Blueprint and phase in it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Placement {
    /// The Blueprint the card follows.
    #[serde(alias = "workflow")]
    pub blueprint: String,
    /// The phase's name in that Blueprint; "Inbox" before the first phase, "Done" after the last.
    pub phase: String,
    /// What the card is in there; none for Inbox and Done.
    #[serde(default, deserialize_with = "or_none")]
    pub step: Option<StepType>,
    /// The card is queued at the start of this phase, not yet started.
    #[serde(default)]
    pub waiting: bool,
    /// The version of the Blueprint the card started with, kept so editing the file does not
    /// disturb it. None while the card is in the Inbox, which takes the current version.
    #[serde(default, deserialize_with = "or_none", skip_serializing_if = "Option::is_none")]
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

/// A value a board saved before steps may hold in a shape no longer known: none, not an error.
fn or_none<'de, D: serde::Deserializer<'de>, T: serde::de::DeserializeOwned>(d: D) -> Result<Option<T>, D::Error> {
    Ok(serde_json::from_value(serde_json::Value::deserialize(d)?).ok())
}

/// The Blueprints of a saved board, without those written before steps.
pub(crate) fn known_blueprints<'de, D: serde::Deserializer<'de>>(d: D) -> Result<std::collections::BTreeMap<String, Blueprint>, D::Error> {
    let all = std::collections::BTreeMap::<String, serde_json::Value>::deserialize(d)?;
    Ok(all.into_iter().filter_map(|(name, b)| Some((name, serde_json::from_value(b).ok()?))).collect())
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

/// What a card is doing, by the kind of place it is at. These are the roles the board's behaviour
/// hangs on; which steps have which role is up to the Blueprint.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Stage {
    /// Before the first phase.
    Inbox,
    /// The step that drafts a plan, which a person approves before the card moves on.
    Plan,
    /// Queued at the start of an agent's step.
    Queued,
    /// In an agent's step, started.
    Build,
    /// In Checks.
    Prove,
    /// In Review.
    Review,
    /// In a step a person does.
    Task,
    /// Delivered, or ended.
    Done,
    /// At a place its Blueprint no longer has.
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

    /// What the card is doing, by the kind of place it is at.
    pub(crate) fn stage_of(&self, card: &Card) -> Stage {
        if card.phase.is_inbox() {
            return Stage::Inbox;
        }
        if card.phase.is_done() {
            return Stage::Done;
        }
        let Some(flow) = self.flow_of(card) else { return Stage::Lost };
        let Some(at) = flow.index_of(card.phase.as_str()) else { return Stage::Lost };
        match flow.places()[at].kind {
            StepType::Agent if flow.is_plan(at) => Stage::Plan,
            StepType::Agent if card.waiting => Stage::Queued,
            StepType::Agent => Stage::Build,
            StepType::Checks => Stage::Prove,
            StepType::Approval => Stage::Review,
            StepType::Task => Stage::Task,
        }
    }

    /// The kind of the place called `name` in the card's Blueprint.
    pub(crate) fn kind_of(&self, card: &Card, name: &Phase) -> Option<StepType> {
        self.flow_of(card)?.kind_of(name.as_str())
    }

    /// Whether the card sits in the plan phase.
    pub(crate) fn is_planning(&self, card: &Card) -> bool {
        self.stage_of(card) == Stage::Plan
    }

    /// Whether the card is in an agent phase, queued or started.
    pub(crate) fn is_building(&self, card: &Card) -> bool {
        matches!(self.stage_of(card), Stage::Queued | Stage::Build)
    }

    /// Whether the place the card is at asks for a person before the card leaves it.
    pub(crate) fn leaves_waiting(&self, card: &Card) -> bool {
        self.flow_of(card).and_then(|f| f.place(card.phase.as_str())).is_some_and(|p| p.waits())
    }

    /// Where a move to the place at `at` of `flow` puts a card: queued when it enters an agent's
    /// step from before it, started when it comes back.
    fn dest_at(flow: &Blueprint, at: usize, forward: bool) -> Dest {
        let place = flow.places()[at];
        let waiting = forward && place.kind == StepType::Agent && !flow.is_plan(at);
        Dest { phase: Phase::new(place.name), waiting }
    }

    /// The first place of the card's Blueprint.
    pub(crate) fn first_dest(&self, card: &Card) -> Dest {
        self.flow_of(card).map_or_else(Dest::done, |flow| Self::dest_at(flow, 0, true))
    }

    /// Where a card goes once its plan is approved or skipped: past the plan step, or where the
    /// Inbox leads when the Blueprint has none. While the Orchestrator has a choice to make there
    /// the card waits in the plan step, planned.
    pub(crate) fn after_plan_dest(&self, card: &Card) -> Dest {
        let plan = self.flow_of(card).filter(|f| f.plan_step().is_some());
        match plan {
            Some(flow) => self.pick(flow, Some(0)).unwrap_or_else(|| Self::dest_at(flow, 0, true)),
            None => self.next_dest(card).unwrap_or_else(|| self.first_dest(card)),
        }
    }

    /// What a card entering `to` lacks, when the board must not send it there by itself: a build
    /// past the plan step with a plan that is not approved, or with neither a plan nor acceptance
    /// criteria to stand for one; Checks with nothing built to check.
    pub(crate) fn entry_need(&self, card: &Card, to: &Dest) -> Option<&'static str> {
        let flow = self.flow_of(card)?;
        let at = flow.index_of(to.phase.as_str())?;
        match flow.places()[at].kind {
            StepType::Checks if !self.runs.get(&card.id).is_some_and(|r| r.worktree.is_some()) => {
                Some("nothing has been built for the checks to run on")
            }
            StepType::Agent if card.phase.is_inbox() && flow.plan_step().is_some() && !flow.is_plan(at) => {
                let body = self.github.issues.get(&card.id).map(|m| m.body.as_str()).unwrap_or_default();
                match self.plans.get(&card.id).map(|p| p.state) {
                    Some(crate::PlanState::Approved) => None,
                    Some(crate::PlanState::Proposed) => Some("its plan still waits for your approval"),
                    Some(crate::PlanState::Denied) => Some("you sent its plan back"),
                    None if crate::engine::parse_criteria(body).is_empty() => Some("it has no plan and no acceptance criteria"),
                    None => None,
                }
            }
            _ => None,
        }
    }

    /// Whether the card has been at the place called `name`, by its timeline.
    pub(crate) fn has_visited(&self, card: &Card, name: &str) -> bool {
        card.phase == name
            || self.timelines.get(&card.id).is_some_and(|t| {
                t.iter().any(|e| matches!(&e.kind, TimelineKind::Moved { from, to, .. } if *from == name || *to == name))
            })
    }

    /// Whether going from the card's place to `dest` is coming back: to a place it has been at that
    /// is no later than the one it leaves. Going on again after a return is not, and every loop
    /// has at least one move that is.
    fn is_return(&self, card: &Card, dest: &Dest) -> bool {
        let (Some(flow), Some(from)) = (self.flow_of(card), self.index_of(card)) else { return false };
        let Some(at) = flow.index_of(dest.phase.as_str()) else { return false };
        // Starting a waiting card in its own step moves it nowhere.
        at <= from && !(at == from && card.waiting) && self.has_visited(card, dest.phase.as_str())
    }

    /// Count the card's move to `dest` when it is a return. Call before the card moves.
    pub(crate) fn count_return(&mut self, card: &Card, dest: &Dest) {
        if self.is_return(card, dest) {
            *self.return_counts.entry(card.id).or_default().entry(dest.phase.to_string()).or_default() += 1;
        }
    }

    /// Where the card is, for [`Blueprint::onward`]: none in the Inbox, and no answer at all for a
    /// card at a place its Blueprint no longer has.
    fn standing(&self, card: &Card) -> Option<(&Blueprint, Option<usize>)> {
        let flow = self.flow_of(card)?;
        if card.phase.is_inbox() {
            return Some((flow, None));
        }
        Some((flow, Some(flow.index_of(card.phase.as_str())?)))
    }

    fn path_dest(flow: &Blueprint, path: &Path) -> Dest {
        match path.to {
            PathTo::Done | PathTo::Finished => Dest::done(),
            PathTo::Place(at) => Self::dest_at(flow, at, true),
        }
    }

    /// Where the card may go forward from where it is, in the order to try them, each with its
    /// condition.
    pub(crate) fn next_paths(&self, card: &Card) -> Vec<(Dest, Option<String>)> {
        let Some((flow, from)) = self.standing(card) else { return vec![] };
        flow.onward(from).into_iter().map(|p| (Self::path_dest(flow, &p), p.when)).collect()
    }

    /// The one way forward from `from`. None when the Orchestrator has a condition to judge: the
    /// board never judges it. With the Orchestrator off no step is skipped and no card ends early.
    fn pick(&self, flow: &Blueprint, from: Option<usize>) -> Option<Dest> {
        let paths = flow.onward(from);
        if self.orchestrator.enabled && paths.len() > 1 {
            return None;
        }
        paths.iter().find(|p| p.to != PathTo::Finished).map(|p| Self::path_dest(flow, p))
    }

    /// Whether where the card goes next is the Orchestrator's to judge.
    pub(crate) fn has_choice(&self, card: &Card) -> bool {
        self.orchestrator.enabled && self.next_paths(card).len() > 1
    }

    /// The place after the card's own. None when there is a choice to make.
    pub(crate) fn next_dest(&self, card: &Card) -> Option<Dest> {
        match self.standing(card) {
            Some((flow, from)) => self.pick(flow, from),
            None => Some(Dest::done()),
        }
    }

    /// When the step the card is in ends it with nothing delivered, in words.
    pub(crate) fn end_when(&self, card: &Card) -> Option<String> {
        self.flow_of(card)?.step(card.phase.as_str())?.end_when.clone()
    }

    /// Review, when it is among the places the card can go to next.
    pub(crate) fn review_dest(&self, card: &Card) -> Option<Dest> {
        self.next_paths(card).into_iter().map(|(d, _)| d).find(|d| d.phase == blueprint::REVIEW)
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

    /// Where failed checks, or changes asked for in Review, send the card: back to the nearest
    /// step that built it, passing over one that was skipped.
    pub(crate) fn back_dest(&self, card: &Card) -> Option<Dest> {
        if !matches!(self.stage_of(card), Stage::Prove | Stage::Review) {
            return None;
        }
        let (flow, from) = self.standing(card)?;
        let places = flow.places();
        let built = |i: &usize| places[*i].kind == StepType::Agent && !flow.is_plan(*i);
        let ran = |i: &usize| places[*i].step.is_some_and(|s| s.when.is_none()) || self.has_visited(card, places[*i].name);
        let before = 0..from?;
        let at = before.clone().rev().filter(built).find(ran).or_else(|| before.rev().find(built))?;
        Some(Self::dest_at(flow, at, false))
    }

    /// An earlier step by name, for sending the card back to it: one an agent works in.
    pub(crate) fn earlier_dest(&self, card: &Card, to: &str) -> Option<Dest> {
        let (flow, from) = self.standing(card)?;
        let at = flow.index_of(to).filter(|at| Some(*at) < from)?;
        (flow.places()[at].kind == StepType::Agent).then(|| Self::dest_at(flow, at, false))
    }

    /// Every earlier step [`BoardState::earlier_dest`] gives.
    pub(crate) fn earlier_dests(&self, card: &Card) -> Vec<Dest> {
        let steps = self.flow_of(card).map(|f| f.steps.as_slice()).unwrap_or_default();
        steps.iter().filter_map(|s| self.earlier_dest(card, &s.name)).collect()
    }

    /// Where a move to the place called `to` puts the card, or none if the Blueprint has no such
    /// place.
    pub(crate) fn dest_named(&self, card: &Card, to: &Phase) -> Option<Dest> {
        if to.is_inbox() {
            return Some(Dest { phase: Phase::inbox(), waiting: false });
        }
        if to.is_done() {
            return Some(Dest::done());
        }
        let flow = self.flow_of(card)?;
        let at = flow.index_of(to.as_str())?;
        let forward = self.index_of(card).map_or(!card.phase.is_done(), |from| at > from);
        Some(Self::dest_at(flow, at, forward))
    }

    /// Put a card in Review. For cards the board makes itself, such as a Retro.
    pub(crate) fn put_in_review(&self, card: &mut Card) {
        card.phase = Phase::new(blueprint::REVIEW);
        card.waiting = false;
    }

    /// An agent is to work on the card in the step called `step`: where work has to pass Checks,
    /// no earlier pass counts any more.
    pub(crate) fn note_agent_work(&mut self, card: crate::CardId, step: &str) {
        let Some(flow) = self.cards.iter().find(|c| c.id == card).and_then(|c| self.flow_of(c)) else { return };
        if flow.has_checks() && flow.kind_of(step) == Some(StepType::Agent) {
            self.unchecked.insert(card);
        }
    }

    /// An agent has run on the card. A run can be resumed while the card sits in a later phase,
    /// and still changes the work there. No earlier Proving run has seen it.
    pub(crate) fn note_agent_run(&mut self, card: crate::CardId) {
        let Some(c) = self.cards.iter().find(|c| c.id == card) else { return };
        let Some(flow) = self.flow_of(c) else { return };
        let here = Some(c.phase.as_str()).filter(|p| flow.kind_of(p) == Some(StepType::Agent));
        if let Some(step) = here.or_else(|| flow.build_step().map(|s| s.name.as_str())).map(String::from) {
            self.note_agent_work(card, &step);
        }
        self.supersede_proving(card);
    }

    /// The card is taking on `new` in place of `old` (none: nothing it was held to is kept or
    /// can be trusted, as for a card back in the Inbox). Unless `new` has the same steps in the
    /// same order, checking the same things, the checks already passed may not cover the work an
    /// agent has done, so they have to pass again.
    pub(crate) fn hold_to_version(&mut self, card: crate::CardId, old: Option<&Blueprint>, new: &Blueprint) {
        // Not wording, such as what a step says to do.
        fn shape(flow: &Blueprint) -> impl PartialEq + '_ {
            let steps: Vec<_> = flow.steps.iter().map(|s| (&s.name, s.who, s.approve, &s.check)).collect();
            (steps, flow.pull_request())
        }
        let differs = old.is_none_or(|old| shape(old) != shape(new));
        if !differs || !new.has_checks() || !self.runs.contains_key(&card) {
            return;
        }
        self.unchecked.insert(card);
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

/// One Kanban column: its name and the kind of place it is.
pub(crate) struct ColumnDef {
    pub name: String,
    pub step: Option<StepType>,
    pub plan: bool,
}

impl Engine {
    /// The default Blueprint, as the board last read it.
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
    /// name): Inbox, its places, then Done.
    pub(crate) fn column_defs_for(&self, name: &str) -> Vec<ColumnDef> {
        let file = self.blueprint_file();
        let flow = file
            .as_ref()
            .and_then(|f| f.blueprints.get(name).or_else(|| f.blueprints.get(&f.default)))
            .or_else(|| self.state.blueprints.get(name))
            .or_else(|| self.default_flow());
        let end = |name: &str| ColumnDef { name: name.into(), step: None, plan: false };
        let mut out = vec![end(Phase::INBOX)];
        for (i, place) in flow.map(|f| f.places()).unwrap_or_default().iter().enumerate() {
            out.push(ColumnDef { name: place.name.into(), step: Some(place.kind), plan: flow.is_some_and(|f| f.is_plan(i)) });
        }
        out.push(end(Phase::DONE));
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

    /// The column a card shows in: its own place's, else the first of the same kind, else Inbox.
    pub(crate) fn column_of(&self, defs: &[ColumnDef], card: &Card) -> usize {
        let last = defs.len() - 1;
        if card.phase.is_done() {
            return last;
        }
        if let Some(i) = defs.iter().take(last).position(|d| d.name == card.phase.as_str()) {
            return i;
        }
        let step = self.state.kind_of(card, &card.phase);
        step.and_then(|s| defs.iter().take(last).position(|d| d.step == Some(s))).unwrap_or(0)
    }

    /// A phase as a person reads it: its name.
    pub(crate) fn phase_label(&self, phase: &Phase) -> String {
        phase.to_string()
    }

    /// The step a person is to do on the card, with what it says; none anywhere else.
    pub(crate) fn person_task(&self, card: &Card) -> Option<crate::types::PersonTask> {
        if self.state.stage_of(card) != Stage::Task {
            return None;
        }
        let step = self.state.flow_of(card)?.step(card.phase.as_str())?;
        Some(crate::types::PersonTask { phase: card.phase.clone(), instructions: step.work.clone() })
    }

    /// The newer version of a started card's Blueprint, with the place the card would land at.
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

    /// Where a card in `old` lands in `new`: the place of the same name, else the one in the same
    /// position of the same kind, else the first of that kind, else the first.
    fn landing(card: &Card, old: &Blueprint, new: &Blueprint) -> Dest {
        let kind = old.kind_of(card.phase.as_str());
        let places = new.places();
        let at = new
            .index_of(card.phase.as_str())
            .or_else(|| old.index_of(card.phase.as_str()).filter(|i| places.get(*i).map(|p| p.kind) == kind))
            .or_else(|| places.iter().position(|p| Some(p.kind) == kind))
            .unwrap_or(0);
        BoardState::dest_at(new, at, card.waiting)
    }

    /// Why the card is not moved to `dest`: that would bring it back there more often than the
    /// project's `retries`.
    pub(crate) fn return_limit_refusal(&self, state: &BoardState, card: &Card, dest: &Dest, retries: u32) -> Option<String> {
        if !state.is_return(card, dest) {
            return None;
        }
        let count = state.return_counts.get(&card.id).and_then(|c| c.get(dest.phase.as_str())).copied().unwrap_or(0);
        (count >= retries).then(|| {
            format!(
                "Stopped: this card has come back to {to} {count} time(s) and the limit is {retries}, so it was not sent from {from} to {to} again. Fix: decide where it goes and move it there, which starts the count over.",
                to = dest.phase,
                from = card.phase
            )
        })
    }

    /// The project's retry limit, which is also the limit on returns to a step.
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

    /// The card's work where it is, is done: the board moves it on, where an agent may. What the
    /// Orchestrator has to judge first (a later step's `when`, or this one's `end_when`) waits
    /// for it, and a step you approve waits for you.
    pub(crate) fn leave_finished_phase(&self, next: &mut BoardState, card: crate::CardId) -> Vec<crate::Event> {
        let Some(c) = next.cards.iter().find(|c| c.id == card).cloned() else { return vec![] };
        let stage = next.stage_of(&c);
        let for_you = stage == Stage::Build && next.leaves_waiting(&c);
        if for_you {
            self.wait_for_approval(next, &c);
            return vec![];
        }
        if next.has_choice(&c) {
            let news = format!("Card #{card} is done in {} and where it goes next depends: read_card, then take_path, or ask_founder if nothing fits.", c.phase);
            self.wake_for(next, news, false);
            return vec![];
        }
        if let Some(when) = next.end_when(&c).filter(|_| !next.orchestrator.enabled) {
            let text = format!("{} can end a card when {when}. The Orchestrator, which judges that, is off, so the card goes on. Move it to Done yourself if it should stop here.", c.phase);
            self.record(next, card, TimelineKind::Decision, text);
        }
        let Some(to) = next.next_dest(&c).filter(|_| c.status == crate::Status::Idle) else { return vec![] };
        // Work that nothing checks goes straight to the person who judges it. This puts it in
        // front of them and approves nothing.
        let hands_over = to.phase == blueprint::REVIEW && matches!(stage, Stage::Build) && !next.flow_of(&c).is_some_and(|f| f.has_checks());
        // A build leaves for its checks by running them (`prepare_follow_up`).
        let to_checks = next.kind_of(&c, &to.phase) == Some(StepType::Checks);
        if (stage == Stage::Build && to_checks) || (!hands_over && self.agent_refusal(next, &c, &to).is_some()) {
            return vec![];
        }
        if self.stop_at_return_limit(next, &c, &to).is_some() {
            return vec![];
        }
        next.count_return(&c, &to);
        next.put_card(card, &to);
        let (from, to) = (c.phase.clone(), to.phase);
        self.record(
            next,
            card,
            TimelineKind::Moved { from: from.clone(), to: to.clone(), by: crate::Mover::Agent },
            format!("Moved from {from} to {to}: the work in {from} is done"),
        );
        self.wake_for(next, format!("Card #{card} moved on to {to}."), false);
        vec![crate::Event::CardMoved { card, from, to, by: crate::Mover::Agent }]
    }

    /// A card in the Inbox has just become a Ticket: send it into its first step. When that step
    /// has a `when` for the Orchestrator to judge it stays to be routed. True when it left.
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

    /// A Ticket leaving the Inbox past a plan step that has a `when`: its acceptance criteria stand
    /// in for a plan, recorded as such so a Worker can start. Call before the card moves. Nothing
    /// is recorded when it lacks them or already has a plan.
    pub(crate) fn stand_as_written(&self, next: &mut BoardState, card: crate::CardId, to: &Dest) {
        let Some(c) = next.cards.iter().find(|c| c.id == card) else { return };
        let Some(flow) = next.flow_of(c).filter(|f| f.plan_step().is_some_and(|p| p.when.is_some())) else { return };
        let builds = flow.index_of(to.phase.as_str()).is_some_and(|at| !flow.is_plan(at) && flow.places()[at].kind == StepType::Agent);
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
        let text = format!("No plan: this goes straight to {}, so the Ticket is built as written.", to.phase);
        self.record(next, card, TimelineKind::Decision, text);
    }

    /// Stop a card for the founder, saying where it can go.
    pub(crate) fn wait_for_pick(&self, next: &mut BoardState, card: &Card) {
        let text = format!("{} can lead to {}. Pick where this goes: move it there.", card.phase, next.choice_words(card));
        self.stop_for_founder(next, card, text);
    }

    /// The work in a step you approve is done: the card stops there for you.
    fn wait_for_approval(&self, next: &mut BoardState, card: &Card) {
        let text = format!("The work in {} is done and waits for your approval. Move the card on to approve it.", card.phase);
        self.stop_for_founder(next, card, text);
    }

    fn stop_for_founder(&self, next: &mut BoardState, card: &Card, text: String) {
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
                .and_then(|w| w.kind_of(card.phase.as_str()))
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

    /// Bring a board saved before Blueprints had steps up to date. Its Blueprints and phases are
    /// gone, so work under way goes back to the Inbox with its branch, runs and history; what was
    /// waiting for a person's approval stays in Review, where the checks still have to pass.
    pub(crate) fn migrate(&self, state: &mut BoardState) {
        if state.version >= BOARD_VERSION {
            return;
        }
        // Boards before version 2 wrote the two ends in small letters.
        let ends = |p: &mut Phase| match p.as_str() {
            "inbox" => *p = Phase::inbox(),
            "shipped" => *p = Phase::done(),
            _ => {}
        };
        let mut sent_back = vec![];
        for card in state.cards.iter_mut() {
            ends(&mut card.phase);
            if card.phase.is_inbox() || card.phase.is_done() {
                continue;
            }
            let approval = state.placements.get(&card.id).is_some_and(|p| p.step == Some(StepType::Approval));
            let from = card.phase.clone();
            card.waiting = false;
            if approval || from.as_str().eq_ignore_ascii_case(blueprint::REVIEW) {
                card.phase = Phase::new(blueprint::REVIEW);
            } else {
                card.phase = Phase::inbox();
                card.status = crate::Status::Idle;
                sent_back.push((card.id, from));
            }
        }
        for (id, from) in sent_back {
            state.waiting_order.retain(|w| *w != id);
            for q in state.orchestrator.questions.iter_mut().filter(|q| q.card == id && q.open()) {
                q.withdrawn = true;
            }
            state.usage.held.remove(&id);
            if let Some(p) = state.proving.get_mut(&id) {
                p.feedback = None;
                p.stopped = None;
            }
            let text = format!("Blueprints now have steps, so this card came back to the Inbox from {from}. Its branch, runs and history are kept.");
            self.record(state, id, TimelineKind::Moved { from, to: Phase::inbox(), by: crate::Mover::Board }, text);
        }
        for e in state.timelines.values_mut().flatten() {
            if let TimelineKind::Moved { from, to, .. } | TimelineKind::MoveRefused { from, to, .. } = &mut e.kind {
                ends(from);
                ends(to);
            }
        }
        state.version = BOARD_VERSION;
    }
}
