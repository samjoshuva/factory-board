//! The blueprint file (`blueprint.toml`): the phases a team's cards pass through, built from four
//! step types. See `docs/adr/0002-workflow-is-a-data-file.md`.
//!
//! A card waits in Inbox before the first phase and is Done after the last, so neither is declared
//! (and no phase may take either name). A file may describe any phases; the board runs what
//! [`not_runnable`] accepts, and says so rather than ignoring the rest.
//!
//! The safety floor has no settings: unknown keys are refused, so a file cannot name a way to turn
//! off the guard, and a delivery that does not wait for a person is refused.

use std::collections::{BTreeMap, BTreeSet};

use serde::{Deserialize, Serialize};

use crate::Phase;

pub const BLUEPRINT_FILE: &str = "blueprint.toml";

/// The software blueprint the board ships with.
pub const DEFAULT_BLUEPRINT: &str = include_str!("default_blueprint.toml");
/// The name of the built-in Blueprint in [`DEFAULT_BLUEPRINT`].
pub const DEFAULT_BLUEPRINT_NAME: &str = "software";

const VERSION: u32 = 1;
const MAX_RETRIES: u32 = 10;

/// A setting the board no longer has. It is still read, so an older file gets a fix in words and a
/// saved board whose Cards carry it still loads. It is never acted on and never written.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Retired;

impl<'de> Deserialize<'de> for Retired {
    fn deserialize<D: serde::Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        serde::de::IgnoredAny::deserialize(d).map(|_| Retired)
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct BlueprintFile {
    pub version: u32,
    /// The blueprint for a card no label picks another for.
    pub default: String,
    #[serde(alias = "workflows")]
    pub blueprints: BTreeMap<String, Blueprint>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Blueprint {
    /// The status a Source's item is given while its card is here (`backlog`, `todo`,
    /// `in_progress`, `review`, `done`), or `off` to write none.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub task_status: Option<String>,
    /// A Spec under this Blueprint has each child reviewed and delivered on its own, not one
    /// review for the whole.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub review_children: bool,
    #[serde(default)]
    pub agent: BlueprintAgent,
    /// A card carrying one of these labels takes this blueprint.
    #[serde(default)]
    pub labels: Vec<String>,
    /// Another Blueprint this one is like. It takes that Blueprint's phases (labels are not
    /// inherited) and changes only what `override` names. Kept after the file is read, so the app
    /// can say what differs.
    pub base: Option<String>,
    /// Where a Card can enter from the Inbox, in order, each with an optional condition; only the
    /// last may have none. Absent: the first phase. A Blueprint with a base takes the base's
    /// unless it lists its own.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub inbox: Vec<PhasePath>,
    /// Gone: a Blueprint no longer creates Cards on a date.
    #[serde(default, skip_serializing)]
    #[schemars(skip)]
    pub schedule: Option<Retired>,
    /// Per phase of the base, the settings that differ. Only read from the file; once read, the
    /// phases below already hold the result and this is empty.
    #[serde(default, rename = "override", skip_serializing_if = "BTreeMap::is_empty")]
    pub overrides: BTreeMap<String, PhaseOverride>,
    /// Absent when `base` is set; always filled once the file is read.
    #[serde(default)]
    pub phases: Vec<BlueprintPhase>,
}

/// The settings a Blueprint with a base may change in one phase. Anything left out is the base's.
/// The phase's name is the key and cannot change; adding or removing phases means not using a base.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct PhaseOverride {
    pub task_status: Option<String>,
    pub step: Option<StepType>,
    /// Gone; see [`BlueprintPhase::skill`].
    #[serde(default, skip_serializing)]
    #[schemars(skip)]
    pub skill: Option<Retired>,
    pub skills: Option<Vec<String>>,
    pub prompt: Option<String>,
    pub goal: Option<String>,
    pub done_when: Option<String>,
    pub file: Option<String>,
    pub commands: Option<Vec<String>>,
    pub secrets: Option<Vec<String>>,
    pub checklist: Option<String>,
    pub project_checks: Option<bool>,
    pub judge_criteria: Option<bool>,
    pub review: Option<bool>,
    pub pull_request: Option<bool>,
    pub save_to_folder: Option<bool>,
    pub tools: Option<Vec<String>>,
    pub proof: Option<Vec<String>>,
    pub wait: Option<bool>,
    pub on_fail: Option<OnFail>,
    pub max_returns: Option<u32>,
    pub paths: Option<Vec<PhasePath>>,
    pub approved: Option<String>,
    pub changes: Option<String>,
    pub question: Option<PhaseQuestion>,
}

impl PhaseOverride {
    fn apply(&self, phase: &mut BlueprintPhase) {
        fn set<T: Clone>(to: &mut T, from: &Option<T>) {
            if let Some(v) = from {
                *to = v.clone();
            }
        }
        set(&mut phase.step, &self.step);
        set(&mut phase.skills, &self.skills);
        set(&mut phase.commands, &self.commands);
        set(&mut phase.secrets, &self.secrets);
        set(&mut phase.project_checks, &self.project_checks);
        set(&mut phase.judge_criteria, &self.judge_criteria);
        set(&mut phase.review, &self.review);
        set(&mut phase.pull_request, &self.pull_request);
        set(&mut phase.save_to_folder, &self.save_to_folder);
        set(&mut phase.tools, &self.tools);
        set(&mut phase.proof, &self.proof);
        set(&mut phase.paths, &self.paths);
        for (to, from) in [(&mut phase.prompt, &self.prompt), (&mut phase.goal, &self.goal), (&mut phase.done_when, &self.done_when), (&mut phase.file, &self.file), (&mut phase.checklist, &self.checklist)] {
            if from.is_some() {
                *to = from.clone();
            }
        }
        if self.skill.is_some() {
            phase.skill = self.skill;
        }
        if self.wait.is_some() {
            phase.wait = self.wait;
        }
        if self.on_fail.is_some() {
            phase.on_fail = self.on_fail.clone();
        }
        if self.max_returns.is_some() {
            phase.max_returns = self.max_returns;
        }
        if self.approved.is_some() {
            phase.approved = self.approved.clone();
        }
        if self.changes.is_some() {
            phase.changes = self.changes.clone();
        }
        if self.question.is_some() {
            phase.question = self.question.clone();
        }
        if self.task_status.is_some() {
            phase.task_status = self.task_status.clone();
        }
    }
}

impl BlueprintPhase {
    /// The settings in which this phase differs from `base`, by their names in the file.
    pub fn differences(&self, base: &BlueprintPhase) -> Vec<String> {
        let mut out = vec![];
        let mut check = |name: &str, differs: bool| {
            if differs {
                out.push(name.to_string());
            }
        };
        check("step", self.step != base.step);
        check("skills", self.skills != base.skills);
        check("prompt", self.prompt != base.prompt);
        check("goal", self.goal != base.goal);
        check("done_when", self.done_when != base.done_when);
        check("file", self.file != base.file);
        check("commands", self.commands != base.commands);
        check("secrets", self.secrets != base.secrets);
        check("checklist", self.checklist != base.checklist);
        check("project_checks", self.project_checks != base.project_checks);
        check("judge_criteria", self.judge_criteria != base.judge_criteria);
        check("review", self.review != base.review);
        check("pull_request", self.pull_request != base.pull_request);
        check("save_to_folder", self.save_to_folder != base.save_to_folder);
        check("tools", self.tools != base.tools);
        check("proof", self.proof != base.proof);
        check("wait", self.wait != base.wait);
        check("on_fail", self.on_fail != base.on_fail);
        check("max_returns", self.max_returns != base.max_returns);
        check("paths", self.paths != base.paths);
        check("approved", self.approved != base.approved);
        check("changes", self.changes != base.changes);
        check("question", self.question != base.question);
        check("task_status", self.task_status != base.task_status);
        out
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum BlueprintAgent {
    #[default]
    Claude,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum StepType {
    /// An agent does the work.
    Agent,
    /// Commands, a written checklist or the project's own checks judge the work.
    Checks,
    /// A person decides.
    Approval,
    /// A person does the work and marks it done. Never an agent, never Autopilot.
    Task,
    /// Waits for something from outside: a person marks it done, or the named `file` appears in
    /// the Card's folder. No run starts, and Autopilot never ends the wait.
    Wait,
    /// Work leaves the board. Always the board's own act, after a person says so.
    Deliver,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct BlueprintPhase {
    /// The status a Source's item is given while its card is here (`backlog`, `todo`,
    /// `in_progress`, `review`, `done`), or `off` to write none.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub task_status: Option<String>,
    pub name: String,
    pub step: StepType,
    /// Gone: one line naming a skill installed on the machine. `skills` names the Project's own.
    #[serde(default, skip_serializing)]
    #[schemars(skip)]
    pub skill: Option<Retired>,
    /// Agent: skills of the Project (`.claude/skills/<name>`) whose full text the run is given.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub skills: Vec<String>,
    /// Agent: the older name for the goal, still read and shown as the goal; the file is only
    /// rewritten when the goal is saved. Task, wait, approval: what the person is to do or asked.
    pub prompt: Option<String>,
    /// Agent: what this phase is for, added to the card's own text. Replaces `prompt`.
    #[serde(default)]
    pub goal: Option<String>,
    /// Agent: how to tell the phase is done. Given to the Worker and used by the Orchestrator to
    /// judge the result. It is never a Check: it passes nothing and changes no approval.
    #[serde(default)]
    pub done_when: Option<String>,
    /// Wait: a file whose appearance in the Card's folder ends the wait. Absent: only a person ends it.
    pub file: Option<String>,
    /// Checks or deliver: shell commands, run in order.
    #[serde(default)]
    pub commands: Vec<String>,
    /// Deliver: names of secrets the commands need, kept in the keychain and given to them as
    /// environment variables of the same name. Never an agent run, never written to a file.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub secrets: Vec<String>,
    /// Checks: a written checklist a second agent scores the work against.
    pub checklist: Option<String>,
    /// Checks: also run the checks and proof in the project's `factory.toml`.
    #[serde(default)]
    pub project_checks: bool,
    /// Checks: after Checks and Proof pass, a fresh read-only agent judges whether the evidence
    /// claimed for each acceptance criterion shows it. False when absent.
    #[serde(default)]
    pub judge_criteria: bool,
    /// Checks: after Checks, Proof and the criteria judge pass, a fresh read-only agent reads the
    /// diff against what was asked. False when absent.
    #[serde(default)]
    pub review: bool,
    /// Deliver: open and merge a pull request.
    #[serde(default)]
    pub pull_request: bool,
    /// Deliver: save the Card's files to a folder a person chooses. No account, no password.
    #[serde(default)]
    pub save_to_folder: bool,
    /// Agent: connected tools it may use. Reading is allowed; a write still asks.
    #[serde(default)]
    pub tools: Vec<String>,
    /// Files this phase leaves behind, shown to the person who approves.
    #[serde(default)]
    pub proof: Vec<String>,
    /// Whether a person must say so before the card leaves. Approval and deliver always do.
    pub wait: Option<bool>,
    pub on_fail: Option<OnFail>,
    /// How often a card may come back into this phase (a failed check, or a path back to a phase
    /// it has been in) before it waits for the founder. Absent: the project's `[limits] retries`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub max_returns: Option<u32>,
    /// Agent, checks, task or wait: where a card may go next, in order, each with an optional
    /// condition in plain words. Only the last may have none. Absent: the next phase. A checks
    /// phase's destinations apply after a pass; `on_fail` is still its way back.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub paths: Vec<PhasePath>,
    /// Approval: the phase (or `Done`) a card goes to when approved. Absent: the next phase.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub approved: Option<String>,
    /// Approval: the phase a card goes to when changes are requested. Absent: the nearest agent
    /// phase before.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub changes: Option<String>,
    /// Agent or checks: a question for the founder when the phase's work is done. The card stays
    /// in the phase until it is answered. It only ever adds a stop: it is not an approval.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub question: Option<PhaseQuestion>,
}

/// A phase's question, as written in the file.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct PhaseQuestion {
    /// What the founder is asked.
    pub ask: String,
    /// When to ask, in plain words. Absent: always.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub when: Option<String>,
}

/// One destination in a phase's `paths`, as written in the file.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct PhasePath {
    /// A phase of the Blueprint, or `Done`.
    pub to: String,
    /// When this destination is the one, in plain words. Absent: always (so only the last may).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub when: Option<String>,
}

impl Blueprint {
    pub fn phase(&self, name: &str) -> Option<&BlueprintPhase> {
        self.phases.iter().find(|p| p.name == name)
    }
}

impl BlueprintPhase {
    /// Whether a reviewer reads the work in this phase.
    pub(crate) fn reviews(&self) -> bool {
        self.step == StepType::Checks && self.review
    }

    /// An agent phase's goal: `goal`, or the older `prompt` when there is no goal. Blank is none.
    pub fn goal_text(&self) -> Option<&str> {
        self.goal.as_deref().or(self.prompt.as_deref()).map(str::trim).filter(|s| !s.is_empty())
    }

    /// An agent phase's done-when. Blank is none.
    pub fn done_when_text(&self) -> Option<&str> {
        self.done_when.as_deref().map(str::trim).filter(|s| !s.is_empty())
    }

    pub fn waits(&self) -> bool {
        matches!(self.step, StepType::Approval | StepType::Deliver | StepType::Task | StepType::Wait) || self.wait.unwrap_or(false)
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct OnFail {
    /// An earlier phase the card goes back to.
    pub back_to: String,
    /// How often, before it stops and asks. Absent: the project's `[limits] retries`.
    pub retries: Option<u32>,
}

impl BlueprintFile {
    /// The blueprint for a card with these labels: the one that claims a label, else the default.
    /// Labels claimed by two blueprints are an error, so the choice is never made silently.
    pub fn for_labels(&self, labels: &[String]) -> Result<(&str, &Blueprint), String> {
        let claiming: Vec<(&String, &Blueprint)> = self
            .blueprints
            .iter()
            .filter(|(_, w)| w.labels.iter().any(|l| labels.iter().any(|x| x.eq_ignore_ascii_case(l))))
            .collect();
        match claiming[..] {
            [] => Ok(self
                .blueprints
                .get_key_value(&self.default)
                .map(|(name, w)| (name.as_str(), w))
                .expect("a parsed file has its default blueprint")),
            [(name, w)] => Ok((name.as_str(), w)),
            _ => {
                let names: Vec<String> = claiming.iter().map(|(name, _)| format!("\"{name}\"")).collect();
                Err(format!(
                    "this card's labels match more than one blueprint ({}). Fix: remove one of those labels from the issue.",
                    names.join(" and ")
                ))
            }
        }
    }
}

/// Parse and check the file text. Every problem found is returned, not just the first.
pub fn parse(text: &str) -> Result<BlueprintFile, Vec<String>> {
    let mut file = read_toml(text)?;
    resolve_bases(&mut file)?;
    let problems = problems(&file);
    if problems.is_empty() {
        Ok(file)
    } else {
        Err(problems)
    }
}

fn read_toml(text: &str) -> Result<BlueprintFile, Vec<String>> {
    let text = &*crate::schema::without_extensions(text);
    toml::from_str(text).map_err(|e| {
        let line = e.span().map(|s| text[..s.start.min(text.len())].matches('\n').count() + 1);
        let at = line.map(|l| format!("line {l}: ")).unwrap_or_default();
        vec![format!("{at}{}. Fix: compare this entry with the default blueprint.", e.message().trim_end_matches('.'))]
    })
}

/// The file as far as it reads, with every problem the board has with it (invalid, or valid but
/// not runnable). Only text that is not TOML of the right shape gives no file. For the editor,
/// which shows a half-fixed file with its problems beside the phases concerned.
pub fn read(text: &str) -> Result<(BlueprintFile, Vec<String>), Vec<String>> {
    let mut file = read_toml(text)?;
    resolve_bases(&mut file)?;
    let mut all = problems(&file);
    all.extend(not_runnable(&file));
    Ok((file, all))
}

/// Give every Blueprint with a base the phases of that base with its overrides applied. A missing
/// base, a loop of bases and an override for a phase the base lacks are refused with the reason.
fn resolve_bases(file: &mut BlueprintFile) -> Result<(), Vec<String>> {
    let mut out = vec![];
    let mut open: BTreeSet<String> = BTreeSet::new();
    for (name, w) in &file.blueprints {
        let Some(base) = &w.base else {
            if !w.overrides.is_empty() {
                out.push(format!("blueprint \"{name}\" has overrides but no base. Fix: add base = \"...\" or list its phases."));
            }
            continue;
        };
        if !w.phases.is_empty() {
            out.push(format!(
                "blueprint \"{name}\" has a base (\"{base}\") and its own phases. Fix: it takes the base's phases; change one with an override, or drop base to list them all."
            ));
        } else if !file.blueprints.contains_key(base) {
            out.push(format!("blueprint \"{name}\" is based on \"{base}\", which is not a blueprint in this file."));
        } else {
            open.insert(name.clone());
        }
    }
    // A base resolves first; what cannot be placed is in a loop (or hangs off one).
    loop {
        let ready: Vec<String> = open
            .iter()
            .filter(|n| file.blueprints[*n].base.as_ref().is_some_and(|b| !open.contains(b)))
            .cloned()
            .collect();
        if ready.is_empty() {
            break;
        }
        for name in ready {
            open.remove(&name);
            let base_name = file.blueprints[&name].base.clone().unwrap_or_default();
            let mut phases = file.blueprints[&base_name].phases.clone();
            let inbox = file.blueprints[&base_name].inbox.clone();
            let w = file.blueprints.get_mut(&name).expect("listed above");
            if w.inbox.is_empty() {
                w.inbox = inbox;
            }
            for (phase_name, over) in std::mem::take(&mut w.overrides) {
                match phases.iter_mut().find(|p| p.name == phase_name) {
                    Some(phase) => over.apply(phase),
                    None => out.push(format!(
                        "blueprint \"{name}\" overrides phase \"{phase_name}\", which its base \"{base_name}\" does not have."
                    )),
                }
            }
            w.phases = phases;
        }
    }
    if !open.is_empty() {
        let names: Vec<String> = open.iter().map(|n| format!("\"{n}\"")).collect();
        out.push(format!("these blueprints are based on each other in a loop: {}. Fix: give one of them its own phases.", names.join(", ")));
    }
    if out.is_empty() {
        Ok(())
    } else {
        Err(out)
    }
}

fn problems(file: &BlueprintFile) -> Vec<String> {
    let mut out = vec![];
    if file.version != VERSION {
        out.push(format!("version {} is not known. Fix: set version = {VERSION}.", file.version));
    }
    if !file.blueprints.contains_key(&file.default) {
        out.push(format!("default names \"{}\", which is not a blueprint in this file.", file.default));
    }
    let mut claimed = BTreeMap::<String, &str>::new();
    for (name, blueprint) in &file.blueprints {
        for label in &blueprint.labels {
            if let Some(other) = claimed.insert(label.to_ascii_lowercase(), name) {
                out.push(format!("blueprints \"{other}\" and \"{name}\" both claim the label \"{label}\". Fix: give it to one."));
            }
        }
        if blueprint.schedule.is_some() {
            out.push(format!("blueprint \"{name}\" has a schedule, which the board no longer has. Fix: remove the [blueprints.{name}.schedule] table."));
        }
        if blueprint.phases.is_empty() {
            out.push(format!("blueprint \"{name}\" has no phases."));
        }
        let mut earlier = BTreeSet::new();
        for phase in &blueprint.phases {
            phase_problems(name, phase, &earlier, &mut out);
            if !earlier.insert(phase.name.as_str()) {
                out.push(format!("blueprint \"{name}\" has two phases called \"{}\".", phase.name));
            }
        }
        path_problems(name, blueprint, &mut out);
        let phases = blueprint.phases.iter().map(|p| (format!(", phase \"{}\"", p.name), &p.task_status));
        for (at, status) in std::iter::once((String::new(), &blueprint.task_status)).chain(phases) {
            if let Some(status) = status {
                if status != "off" && crate::source::WorkStatus::parse(status).is_none() {
                    let known = crate::source::WorkStatus::ALL.map(|s| s.key()).join(", ");
                    out.push(format!("blueprint \"{name}\"{at}: task_status \"{status}\" is not a status. Fix: use one of {known}, or off."));
                }
            }
        }
    }
    out
}

/// What is wrong with the paths in a Blueprint: a destination that does not exist, a condition
/// out of place, a phase nothing leads to, phases with no way to Done.
fn path_problems(name: &str, blueprint: &Blueprint, out: &mut Vec<String>) {
    for phase in &blueprint.phases {
        let at = format!("blueprint \"{name}\", phase \"{}\"", phase.name);
        let mut no = |what: String| out.push(format!("{at}: {what}"));
        let approval = phase.step == StepType::Approval;
        if !phase.paths.is_empty() && approval {
            no("an approval declares approved and changes, not paths. Fix: use approved = \"...\" and changes = \"...\".".into());
        }
        if !phase.paths.is_empty() && phase.step == StepType::Deliver {
            no("a delivery has no paths: the card is done once it is delivered.".into());
        }
        if (phase.approved.is_some() || phase.changes.is_some()) && !approval {
            no("approved and changes belong to an approval step.".into());
        }
        let exists = |to: &str| to == Phase::DONE || blueprint.index_of(to).is_some();
        let named = phase.paths.iter().map(|p| p.to.as_str()).chain(phase.approved.as_deref()).chain(phase.changes.as_deref());
        for to in named {
            if !exists(to) {
                no(format!("the destination \"{to}\" is not a phase of this blueprint. Fix: name one of its phases, or Done."));
            }
            if to == phase.name {
                no(format!("the path to \"{to}\" leads back to the phase itself. Fix: name another phase."));
            }
        }
        list_problems(&phase.paths, &mut no);
    }
    let at = format!("blueprint \"{name}\", the Inbox");
    let mut no = |what: String| out.push(format!("{at}: {what}"));
    for declared in &blueprint.inbox {
        if declared.to != Phase::DONE && blueprint.index_of(&declared.to).is_none() {
            no(format!("the destination \"{}\" is not a phase of this blueprint. Fix: name one of its phases, or Done.", declared.to));
        }
    }
    list_problems(&blueprint.inbox, &mut no);
    if blueprint.phases.is_empty() {
        return;
    }
    let count = blueprint.phases.len();
    let edges: Vec<Vec<PathTo>> = (0..count).map(|i| blueprint.paths_from(i).into_iter().map(|p| p.to).collect()).collect();
    let mut seen = vec![false; count];
    let mut todo: Vec<usize> = blueprint.inbox_paths().into_iter().filter_map(|p| match p.to {
        PathTo::Phase(i) => Some(i),
        PathTo::Done | PathTo::Finished => None,
    }).collect();
    while let Some(i) = todo.pop() {
        if std::mem::replace(&mut seen[i], true) {
            continue;
        }
        todo.extend(edges[i].iter().filter_map(|to| if let PathTo::Phase(j) = to { Some(*j) } else { None }));
    }
    // Phases after a delivery are already refused for being there.
    let line = blueprint.phases.iter().position(|p| p.step == StepType::Deliver).unwrap_or(count);
    for (i, phase) in blueprint.phases.iter().enumerate().take(line) {
        if !seen[i] {
            out.push(format!(
                "blueprint \"{name}\", phase \"{}\": nothing leads to it. Fix: add it to another phase's paths, or remove it.",
                phase.name
            ));
        }
    }
    let stuck: Vec<String> = stuck_phases(blueprint).into_iter().map(|i| format!("\"{}\"", blueprint.phases[i].name)).collect();
    if !stuck.is_empty() {
        out.push(format!(
            "blueprint \"{name}\": {} {} no way to Done. Fix: give one of them a path that leads on.",
            stuck.join(", "),
            if stuck.len() == 1 { "has" } else { "have" }
        ));
    }
}

/// What is wrong with one list of destinations: a condition that is empty, out of place or holds a
/// secret, and a destination listed twice.
fn list_problems(list: &[PhasePath], no: &mut impl FnMut(String)) {
    for (i, declared) in list.iter().enumerate() {
        if declared.when.as_deref().is_some_and(|w| w.trim().is_empty()) {
            no(format!("the condition on the path to \"{}\" is empty. Fix: say in words when it applies, or leave it out.", declared.to));
        }
        if declared.when.as_deref().is_some_and(text_holds_secret) {
            no(format!("the condition on the path to \"{}\" looks like it holds a password or key. Fix: keep credentials out of this file.", declared.to));
        }
        if declared.when.is_none() && i + 1 < list.len() {
            no(format!("only the last destination may have no condition, but the path to \"{}\" comes before others. Fix: add when = \"...\" to it, or move it last.", declared.to));
        }
        if list[..i].iter().any(|p| p.to == declared.to) {
            no(format!("the destination \"{}\" is listed twice.", declared.to));
        }
    }
}

/// The positions of the phases with no way to Done: every path from them only leads round.
pub(crate) fn stuck_phases(blueprint: &Blueprint) -> Vec<usize> {
    let count = blueprint.phases.len();
    let edges: Vec<Vec<PathTo>> = (0..count).map(|i| blueprint.paths_from(i).into_iter().map(|p| p.to).collect()).collect();
    let mut done = vec![false; count];
    loop {
        let before = done.iter().filter(|d| **d).count();
        for i in 0..count {
            done[i] = done[i] || edges[i].iter().any(|to| match to {
                PathTo::Done | PathTo::Finished => true,
                PathTo::Phase(j) => done[*j],
            });
        }
        if done.iter().filter(|d| **d).count() == before {
            break;
        }
    }
    // Phases after a delivery are already refused for being there.
    let line = blueprint.phases.iter().position(|p| p.step == StepType::Deliver).unwrap_or(count);
    (0..line).filter(|i| !done[*i]).collect()
}

/// Why a proof file name cannot be named, when it cannot: it must stay inside the Card's folder.
pub fn proof_path_problem(file: &str) -> Option<String> {
    let bad = file.trim().is_empty()
        || file.starts_with(['/', '\\', '~'])
        || file.chars().nth(1) == Some(':')
        || file.split(['/', '\\']).any(|part| part == "..");
    bad.then(|| {
        format!("proof file \"{file}\" is outside the Card's own folder. Fix: name a path inside it, such as report.md or notes/sources.md.")
    })
}

fn phase_problems(blueprint: &str, phase: &BlueprintPhase, earlier: &BTreeSet<&str>, out: &mut Vec<String>) {
    let at = format!("blueprint \"{blueprint}\", phase \"{}\"", phase.name);
    let mut no = |what: &str| out.push(format!("{at}: {what}"));
    if phase.name.trim().is_empty() {
        no("the name is empty.");
    }
    if phase.name == Phase::INBOX || phase.name == Phase::DONE {
        no("Inbox and Done are reserved: the board keeps them for every blueprint. Fix: pick another name.");
    }

    for file in &phase.proof {
        if let Some(why) = proof_path_problem(file) {
            no(&why);
        }
    }
    let agent = phase.step == StepType::Agent;
    let checks = phase.step == StepType::Checks;
    let deliver = phase.step == StepType::Deliver;
    for tool in &phase.tools {
        if let Some(why) = tool_entry_problem(tool) {
            no(&why);
        }
    }
    if phase.skill.is_some() {
        no("skill = \"...\" is no longer a setting. Fix: write or copy the skill in on the Skills page, then name it in skills = [\"...\"].");
    }
    for skill in &phase.skills {
        if !crate::skills::valid_name(skill) {
            no(&format!("\"{skill}\" is not a usable skill name. Fix: pick one of the Project's skills."));
        }
    }
    if let Some(question) = &phase.question {
        if !matches!(phase.step, StepType::Agent | StepType::Checks) {
            no("question belongs to an agent or checks step. The other steps already stop for a person: put it in prompt, or move the question to the phase before.");
        }
        if question.ask.trim().is_empty() {
            no("the question is empty. Fix: write what to ask in ask, or remove question.");
        }
        if question.when.as_deref().is_some_and(|w| w.trim().is_empty()) {
            no("the condition on the question is empty. Fix: say in words when to ask, or leave when out.");
        }
        if text_holds_secret(&question.ask) || question.when.as_deref().is_some_and(text_holds_secret) {
            no("the question looks like it holds a password or key. Fix: keep credentials out of this file.");
        }
    }
    let texts = phase.prompt.iter().chain(phase.goal.iter()).chain(phase.done_when.iter()).chain(phase.checklist.iter()).chain(phase.commands.iter());
    if texts.into_iter().any(|t| text_holds_secret(t)) {
        no("this text looks like it holds a password or key. Fix: keep credentials out of this file; name a secret in `secrets` on a deliver step, or leave it in the connection's own settings.");
    }
    if !agent && (phase.goal.is_some() || phase.done_when.is_some() || !phase.skills.is_empty() || !phase.tools.is_empty() || (phase.prompt.is_some() && !matches!(phase.step, StepType::Task | StepType::Wait | StepType::Approval))) {
        no("skills, goal, done_when, prompt and tools belong to an agent step (a task, wait or approval step takes a prompt as its instructions or question).");
    }
    if phase.step != StepType::Wait && phase.file.is_some() {
        no("file belongs to a wait step.");
    }
    if let Some(file) = &phase.file {
        let bad = file.trim().is_empty() || file.starts_with('/') || file.starts_with('\\') || file.split(['/', '\\']).any(|part| part == "..") || file.contains(':');
        if bad {
            no("file must be a name inside the Card's folder, such as statement.pdf. Fix: remove any drive, leading slash or \"..\".");
        }
    }
    if !checks && (phase.checklist.is_some() || phase.project_checks || phase.judge_criteria || phase.review) {
        no("checklist, project_checks, judge_criteria and review belong to a checks step.");
    }
    if !checks && !deliver && !phase.commands.is_empty() {
        no("commands belong to a checks or deliver step.");
    }
    if !phase.secrets.is_empty() && !(deliver && !phase.commands.is_empty()) {
        no("secrets belong to a deliver step with commands.");
    }
    for (i, secret) in phase.secrets.iter().enumerate() {
        if !crate::secrets::valid_name(secret) {
            no(&format!("the secret name \"{secret}\" must be letters, digits and underscores, not starting with a digit, as it is an environment variable."));
        }
        if phase.secrets[..i].contains(secret) {
            no(&format!("the secret \"{secret}\" is listed twice."));
        }
    }
    if !deliver && phase.pull_request {
        no("pull_request belongs to a deliver step.");
    }
    if checks && phase.commands.is_empty() && phase.checklist.is_none() && !phase.project_checks {
        no("there is nothing to check. Fix: add commands, a checklist or project_checks = true.");
    }
    if !deliver && phase.save_to_folder {
        no("save_to_folder belongs to a deliver step.");
    }
    if deliver && [phase.pull_request, !phase.commands.is_empty(), phase.save_to_folder].iter().filter(|x| **x).count() != 1 {
        no("a delivery is one of pull_request = true, commands or save_to_folder = true.");
    }
    if phase.wait == Some(false) && matches!(phase.step, StepType::Approval | StepType::Deliver | StepType::Task | StepType::Wait) {
        no("this step always waits for a person. Fix: remove wait = false.");
    }
    if let Some(on_fail) = &phase.on_fail {
        if !earlier.contains(on_fail.back_to.as_str()) {
            no("on_fail.back_to must name an earlier phase.");
        }
        if on_fail.retries.is_some_and(|r| !(1..=MAX_RETRIES).contains(&r)) {
            no("on_fail.retries must be between 1 and 10.");
        }
    }
    if phase.max_returns.is_some() && deliver {
        no("max_returns does not belong to a deliver step: no card returns to a delivery.");
    }
    if phase.max_returns.is_some_and(|r| !(1..=MAX_RETRIES).contains(&r)) {
        no("max_returns must be between 1 and 10.");
    }
}

/// Whether free text (a prompt, a command, a checklist) holds something shaped like a credential:
/// a known token prefix followed by a long run of key characters, or a private-key header.
/// Deliberately narrow, so ordinary words and the shipped Templates never trip it.
fn text_holds_secret(text: &str) -> bool {
    if text.contains("-----BEGIN") && text.contains("PRIVATE KEY") {
        return true;
    }
    const PREFIXES: [&str; 6] = ["sk-", "ghp_", "gho_", "github_pat_", "xoxb-", "xoxp-"];
    text.split(|c: char| !(c.is_ascii_alphanumeric() || matches!(c, '_' | '-'))).any(|word| {
        let long = word.len() >= 20;
        (long && PREFIXES.iter().any(|p| word.starts_with(p))) || (word.len() == 20 && word.starts_with("AKIA") && word.chars().all(|c| c.is_ascii_uppercase() || c.is_ascii_digit()))
    })
}

/// A tool entry is a name: a connected tool's server (`analytics`) or one tool (`mcp__analytics__list_events`).
/// Anything shaped like a credential is refused, and the message never repeats it.
fn tool_entry_problem(entry: &str) -> Option<String> {
    let plain = !entry.is_empty()
        && entry.len() <= 80
        && entry.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '-' | '.'));
    let lower = entry.to_ascii_lowercase();
    let token = ["sk-", "ghp_", "gho_", "github_pat_", "xox", "akia", "bearer"].iter().any(|p| lower.starts_with(p));
    if !plain || token {
        Some("a tools entry must be a plain tool or server name; this one looks like it holds a password or key. Fix: keep credentials out of this file (they stay in the connection's own settings).".into())
    } else {
        None
    }
}

impl Blueprint {
    /// The agent phase that drafts the plan: the first phase, when it is an agent step that waits
    /// for a person. A blueprint without one starts straight into its first phase.
    pub fn plan_phase(&self) -> Option<&BlueprintPhase> {
        self.phases.first().filter(|p| p.step == StepType::Agent && p.waits())
    }

    /// Whether the phase at `index` is the plan phase.
    pub fn is_plan(&self, index: usize) -> bool {
        index == 0 && self.plan_phase().is_some()
    }

    /// The first agent phase that builds, after the plan phase when there is one.
    pub fn build_phase(&self) -> Option<&BlueprintPhase> {
        self.phases.iter().enumerate().find(|(i, p)| p.step == StepType::Agent && !self.is_plan(*i)).map(|(_, p)| p)
    }

    /// Where a Card can enter from the Inbox: the declared destinations in the order of the file,
    /// else the first phase.
    pub fn inbox_paths(&self) -> Vec<Path> {
        let path = |to, when| Path { kind: PathKind::Next, to, when };
        let out: Vec<Path> = self.inbox.iter().filter_map(|p| Some(path(self.destination_of(&p.to)?, p.when.clone()))).collect();
        if !out.is_empty() {
            return out;
        }
        vec![path(if self.phases.is_empty() { PathTo::Done } else { PathTo::Phase(0) }, None)]
    }

    /// Whether the file says where a card goes (`inbox`, `paths`, `approved` or `changes`), rather than
    /// leaving the Blueprint as one line in file order.
    pub fn declares_paths(&self) -> bool {
        !self.inbox.is_empty() || self.phases.iter().any(|p| !p.paths.is_empty() || p.approved.is_some() || p.changes.is_some())
    }

    /// Whether an agent's work in the phase at `at` has to pass the checks before delivery. It
    /// does in every Blueprint that declares a path. In a plain line, an agent phase placed after
    /// the last checks phase keeps its meaning: its work goes to the person who approves.
    pub fn checks_apply_after(&self, at: usize) -> bool {
        let checks = |p: &BlueprintPhase| p.step == StepType::Checks;
        if self.declares_paths() {
            self.phases.iter().any(checks)
        } else {
            self.phases.iter().skip(at + 1).any(checks)
        }
    }

    /// What delivery asks of the reviewing checks phases after an agent's work in the phase at
    /// `from`: those every route to it goes through, and whether every route goes through one of
    /// them, though none may be on all. Routes are followed from `from` and from the Inbox, so
    /// that moving a card past a review does not excuse it.
    pub(crate) fn reviews_after(&self, from: usize) -> (BTreeSet<String>, bool) {
        let ways = |paths: Vec<Path>| paths.into_iter().filter(|p| p.kind == PathKind::Next).map(|p| p.to).collect::<Vec<_>>();
        // Whether any of these starts gets to the end of the Blueprint without entering a phase
        // that `wall` names.
        let delivers = |start: &[PathTo], wall: &dyn Fn(usize) -> bool| {
            let (mut seen, mut todo) = (BTreeSet::new(), start.to_vec());
            while let Some(to) = todo.pop() {
                match to {
                    PathTo::Done => return true,
                    PathTo::Phase(at) if !wall(at) && seen.insert(at) => todo.extend(ways(self.paths_from(at))),
                    _ => {}
                }
            }
            false
        };
        let reviewing: Vec<usize> = (0..self.phases.len()).filter(|i| self.phases[*i].reviews()).collect();
        let mut required = BTreeSet::new();
        let mut some = false;
        for start in [ways(self.paths_from(from)), ways(self.inbox_paths())] {
            if !delivers(&start, &|_| false) {
                continue;
            }
            required.extend(reviewing.iter().filter(|i| !delivers(&start, &|at| at == **i)).map(|i| self.phases[*i].name.clone()));
            some |= !delivers(&start, &|at| self.phases[at].reviews());
        }
        (required, some)
    }

    /// The first checks phase.
    pub fn checks_phase(&self) -> Option<&BlueprintPhase> {
        self.phases.iter().find(|p| p.step == StepType::Checks)
    }

    /// The position of the phase called `name`.
    pub fn index_of(&self, name: &str) -> Option<usize> {
        self.phases.iter().position(|p| p.name == name)
    }

    /// Where a destination in `paths` or `inbox` ends. Writing Done there finishes the card with
    /// nothing delivered; naming the delivery phase goes through the delivery.
    fn destination_of(&self, name: &str) -> Option<PathTo> {
        if name == Phase::DONE {
            Some(PathTo::Finished)
        } else {
            self.target_of(name)
        }
    }

    /// Where the path an approval names ends: `Done`, or the phase called that (a delivery phase
    /// is Done, because the board does the delivery itself).
    pub fn target_of(&self, name: &str) -> Option<PathTo> {
        if name == Phase::DONE {
            return Some(PathTo::Done);
        }
        let at = self.index_of(name)?;
        Some(if self.phases[at].step == StepType::Deliver { PathTo::Done } else { PathTo::Phase(at) })
    }

    /// The paths out of the phase at `at`: where a card there may go on its own. Declared in the
    /// file (`paths`, or `approved` and `changes` on an approval), else the next phase (Done after
    /// the last, and in place of a delivery, which the board does itself), then the way back: the
    /// phase `on_fail` or `changes` names, else the nearest agent phase before. Moves, holds,
    /// placement and agent moves all work from this list. Several `Next` paths are in the order of
    /// the file; the last has no condition.
    pub fn paths_from(&self, at: usize) -> Vec<Path> {
        let Some(phase) = self.phases.get(at) else { return vec![] };
        let next = match self.phases.get(at + 1) {
            Some(p) if p.step != StepType::Deliver => PathTo::Phase(at + 1),
            _ => PathTo::Done,
        };
        let approval = phase.step == StepType::Approval;
        let mut out: Vec<Path> = vec![];
        if approval {
            let to = phase.approved.as_deref().and_then(|n| self.target_of(n)).unwrap_or(next);
            out.push(Path { kind: PathKind::Next, to, when: None });
        } else {
            for declared in &phase.paths {
                if let Some(to) = self.destination_of(&declared.to) {
                    out.push(Path { kind: PathKind::Next, to, when: declared.when.clone() });
                }
            }
        }
        if out.is_empty() {
            out.push(Path { kind: PathKind::Next, to: next, when: None });
        }
        let named = if approval { phase.changes.as_deref().and_then(|n| self.target_of(n)) } else { phase.on_fail.as_ref().and_then(|f| self.index_of(&f.back_to)).map(PathTo::Phase) };
        let back = named.or_else(|| (0..at).rev().find(|i| self.phases[*i].step == StepType::Agent && !self.is_plan(*i)).map(PathTo::Phase));
        // Only checks that can fail and an approval that can ask for changes send a card back.
        if let Some(to) = back.filter(|_| matches!(phase.step, StepType::Checks | StepType::Approval)) {
            out.push(Path { kind: PathKind::Fail, to, when: None });
        }
        out
    }

    /// The name the file gives the end of the `kind` path from the phase at `at` that reaches Done:
    /// as written, else the delivery phase next in line.
    fn written_to_done(&self, at: usize, kind: PathKind) -> String {
        let Some(phase) = self.phases.get(at) else { return Phase::DONE.into() };
        let written = match (kind, phase.step == StepType::Approval) {
            (PathKind::Next, true) => phase.approved.as_deref(),
            (PathKind::Next, false) => phase.paths.iter().map(|p| p.to.as_str()).find(|to| self.destination_of(to) == Some(PathTo::Done)),
            (PathKind::Fail, true) => phase.changes.as_deref(),
            (PathKind::Fail, false) => None,
        };
        written.or_else(|| self.phases.get(at + 1).map(|p| p.name.as_str())).unwrap_or(Phase::DONE).to_string()
    }

    /// The path of `kind` out of the phase at `at`, if it has one.
    pub fn path_of(&self, at: usize, kind: PathKind) -> Option<Path> {
        self.paths_from(at).into_iter().find(|p| p.kind == kind)
    }
}

/// Why a card may take a path.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum PathKind {
    /// On to the next phase, or Done.
    Next,
    /// Back, after a failed check or changes asked for: to the phase `on_fail` names, else the
    /// nearest agent phase before.
    Fail,
}

/// Where a path ends.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PathTo {
    /// The phase at this position in the Blueprint.
    Phase(usize),
    /// The end of the Blueprint, through its delivery when it has one.
    Done,
    /// The end of the Blueprint with nothing delivered: Done written in `paths` or `inbox`.
    Finished,
}

/// A way from one phase to another (or to Done).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Path {
    pub kind: PathKind,
    pub to: PathTo,
    /// When a card takes this path, in plain words. `None`: whenever nothing before it fits.
    pub when: Option<String>,
}

/// Whether one Blueprint, kept from an earlier read of the file, still holds the safety floor and
/// is something the board can run. A kept version that fails is never followed: the card takes the
/// current one instead, so an old version cannot loosen the floor.
pub fn holds_floor(name: &str, blueprint: &Blueprint) -> bool {
    let file = BlueprintFile {
        version: VERSION,
        default: name.to_string(),
        blueprints: BTreeMap::from([(name.to_string(), blueprint.clone())]),
    };
    problems(&file).is_empty() && not_runnable(&file).is_empty()
}

/// What in a valid file the board cannot do yet; empty when it can run all of it. Any list of
/// phases runs: added, removed, renamed and reordered. What is refused is what the board has no way
/// to do and a
/// delivery that would skip a person. Phases are told apart by their step type, never their name.
pub fn not_runnable(file: &BlueprintFile) -> Vec<String> {
    let mut out = vec![];
    for (name, blueprint) in &file.blueprints {
        let last = blueprint.phases.len().saturating_sub(1);
        for (i, phase) in blueprint.phases.iter().enumerate() {
            let mut no = |what: &str| {
                out.push(format!("blueprint \"{name}\", phase \"{}\": the board cannot {what} yet.", phase.name))
            };
            match phase.step {
                StepType::Checks if !phase.project_checks && phase.checklist.is_none() && phase.commands.is_empty() => no("skip the project's checks"),
                StepType::Checks if phase.wait == Some(true) => no("wait for a person after the checks"),
                _ => {}
            }
            if phase.on_fail.is_some() && phase.step != StepType::Checks {
                no("go back from anywhere but a checks phase");
            }
            if let Some(back) = phase.on_fail.as_ref().and_then(|f| blueprint.index_of(&f.back_to)) {
                if blueprint.is_plan(back) {
                    no("go back to the phase that plans");
                }
            }
            if phase.step == StepType::Deliver {
                let mut fault = |what: &str| {
                    out.push(format!("blueprint \"{name}\", phase \"{}\": {what}", phase.name))
                };
                if i != last {
                    fault("a delivery must be the last phase, because the card is done once it is delivered.");
                }
                let approved = i > 0 && blueprint.phases[i - 1].step == StepType::Approval;
                if !approved {
                    fault("a delivery would skip a person. Fix: put an approval phase right before it, so a person says so first.");
                }
            }
            let to_plan = phase.paths.iter().map(|p| p.to.as_str()).chain(phase.approved.as_deref()).chain(phase.changes.as_deref());
            if to_plan.into_iter().any(|to| blueprint.index_of(to).is_some_and(|at| at != i && blueprint.is_plan(at))) {
                out.push(format!("blueprint \"{name}\", phase \"{}\": the board cannot go back to the phase that plans yet.", phase.name));
            }
        }
        delivery_problems(name, blueprint, &mut out);
    }
    out
}

/// The safety floor for paths, when the Blueprint delivers: no route reaches delivery without an
/// approval after the last agent phase on it, nor, when the Blueprint has a checks phase and
/// declares paths, without the checks passing after it. Every route is followed, loops included, by keeping for each phase
/// every combination of "approved" and "checked" a card can arrive with.
fn delivery_problems(name: &str, blueprint: &Blueprint, out: &mut Vec<String>) {
    if !blueprint.phases.iter().any(|p| p.step == StepType::Deliver) {
        return;
    }
    let has_checks = blueprint.declares_paths() && blueprint.checks_phase().is_some();
    let mut seen = BTreeSet::new();
    let mut unapproved = BTreeMap::new();
    let mut unchecked = BTreeMap::new();
    let mut todo = vec![];
    for path in blueprint.inbox_paths() {
        match path.to {
            PathTo::Phase(to) => todo.push((to, false, false)),
            PathTo::Finished => {}
            // Straight from the Inbox into the delivery: nothing has approved or checked it.
            PathTo::Done => {
                let named = blueprint.inbox.iter().find(|p| blueprint.destination_of(&p.to) == Some(PathTo::Done)).map_or(Phase::DONE, |p| p.to.as_str());
                out.push(format!(
                    "blueprint \"{name}\", the Inbox: its path to delivery can be taken without an approval after the last agent phase (the path to \"{named}\"). Fix: send it through an approval first."
                ));
            }
        }
    }
    while let Some((at, approved, checked)) = todo.pop() {
        let Some(phase) = blueprint.phases.get(at) else { continue };
        if !seen.insert((at, approved, checked)) {
            continue;
        }
        for path in blueprint.paths_from(at) {
            let passed = path.kind == PathKind::Next;
            let approved = approved || (passed && phase.step == StepType::Approval);
            let checked = checked || (passed && phase.step == StepType::Checks);
            match path.to {
                PathTo::Done => {
                    let named = || blueprint.written_to_done(at, path.kind);
                    if !approved {
                        unapproved.entry(at).or_insert_with(named);
                    }
                    if has_checks && !checked {
                        unchecked.entry(at).or_insert_with(named);
                    }
                }
                PathTo::Finished => {}
                PathTo::Phase(to) => {
                    let agent = blueprint.phases[to].step == StepType::Agent;
                    todo.push((to, approved && !agent, checked && !agent));
                }
            }
        }
    }
    for (found, missing) in [(unapproved, "an approval"), (unchecked, "the checks")] {
        for (at, to) in found {
            out.push(format!(
                "blueprint \"{name}\", phase \"{}\": its path to delivery can be taken without {missing} after the last agent phase (the path to \"{to}\"). Fix: send it through {missing} first.",
                blueprint.phases[at].name
            ));
        }
    }
}
