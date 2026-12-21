//! The blueprint file (`blueprint.toml`): the steps a team's cards go through, in order.
//!
//! A step is written once and says what to do; the board adds the rest. A card waits in Inbox
//! before the first step. After the last step that builds, a Blueprint that delivers by pull
//! request puts it in **Checks** (the project's own checks, the criteria judge and the reviewer).
//! Then comes **Review**, where a person decides, then delivery, then Done. Those four are places
//! the board keeps for every Blueprint, so no step may take their names and no file can leave
//! them out: see [`Blueprint::places`].
//!
//! The safety floor has no settings: unknown keys are refused, so a file cannot name a way to turn
//! off the guard, and delivery always comes after a person's review.

use std::collections::{BTreeMap, BTreeSet};

use serde::{Deserialize, Serialize};

use crate::Phase;

pub const BLUEPRINT_FILE: &str = "blueprint.toml";

/// What a Project without a blueprint file runs. It names no skills, which such a Project lacks.
pub const DEFAULT_BLUEPRINT: &str = include_str!("default_blueprint.toml");
/// The name of the built-in Blueprint in [`DEFAULT_BLUEPRINT`].
pub const DEFAULT_BLUEPRINT_NAME: &str = "software";
/// Where the board checks work before it is reviewed, in a Blueprint that delivers a pull request.
pub const CHECKS: &str = "Checks";
/// Where a person decides, before anything is delivered.
pub const REVIEW: &str = "Review";
/// What the delivery is called where one needs a name: its approved commands and its folder.
pub const DELIVERY: &str = "Delivery";

const VERSION: u32 = 2;
/// What a file in the format before steps is answered with.
pub const OLD_FORMAT: &str = "This file uses the old format. Start from a Template or describe how you work.";

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct BlueprintFile {
    pub version: u32,
    /// The blueprint for a card no label picks another for. May be left out when there is one
    /// blueprint, or one without labels.
    #[serde(default)]
    pub default: String,
    pub blueprints: BTreeMap<String, Blueprint>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Blueprint {
    /// A card carrying one of these labels takes this blueprint.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub labels: Vec<String>,
    /// How approved work leaves the board: `"pull request"`, `"folder"` (a folder you choose), or
    /// `{ commands = [...], secrets = [...] }`. Always after your review. Absent: nothing is
    /// delivered and the card is Done once you approve it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub deliver: Option<Deliver>,
    /// The agent and model of the judge, the reviewer and whoever reads a `check` line. Absent:
    /// the project's `[review]` settings.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub checker: Option<AgentPick>,
    /// What happens to a card, in order.
    #[serde(default)]
    pub steps: Vec<Step>,
}

/// Which agent does a piece of work, and on which model. What is left out is the project's.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct AgentPick {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub provider: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub model: Option<String>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Step {
    pub name: String,
    /// What to do, in plain words, added to the card's own text.
    #[serde(default, rename = "do", skip_serializing_if = "String::is_empty")]
    pub work: String,
    /// Skills of the Project (`.claude/skills/<name>`) whose full text the agent is given.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub skills: Vec<String>,
    /// What must be true when the step is done. A second agent, which can only read, checks each
    /// line; work that falls short goes back.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub check: Vec<String>,
    /// You approve the step's result before the card goes on. On a first step with work after it,
    /// that result is a plan.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub approve: bool,
    /// When a card goes through this step, in plain words. Absent: always. The Orchestrator
    /// judges it; with that off the step is never skipped.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub when: Option<String>,
    /// When the card ends after this step with nothing delivered, in plain words. The
    /// Orchestrator judges it; with that off the card goes on.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub end_when: Option<String>,
    /// Who does it: an agent, or `"you"`.
    #[serde(default, skip_serializing_if = "Who::is_agent")]
    pub who: Who,
    /// Connected tools the agent may use. Reading is allowed; a write still asks.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub tools: Vec<String>,
    /// The agent that does the step, by its id (`claude`). Absent: the project's.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub provider: Option<String>,
    /// The model it uses for the step. Absent: the project's.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub model: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum Who {
    #[default]
    Agent,
    /// A person does it and marks it done. Never an agent.
    You,
}

impl Who {
    fn is_agent(&self) -> bool {
        *self == Who::Agent
    }
}

/// How work leaves the board. Always the board's own act, after a person says so.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, schemars::JsonSchema)]
#[serde(untagged)]
pub enum Deliver {
    Known(DeliverKind),
    Commands(DeliverCommands),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
pub enum DeliverKind {
    /// Open and merge a pull request.
    #[serde(rename = "pull request")]
    PullRequest,
    /// Save the card's files to a folder a person chooses.
    #[serde(rename = "folder")]
    Folder,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct DeliverCommands {
    /// Shell commands, run in order. A person approves the exact text first.
    pub commands: Vec<String>,
    /// Names of secrets the commands need, kept in the keychain and given to them as environment
    /// variables of the same name. Never an agent run, never written to a file.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub secrets: Vec<String>,
}

impl<'de> Deserialize<'de> for Deliver {
    fn deserialize<D: serde::Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        use serde::de::Error;
        let value = serde_json::Value::deserialize(d)?;
        if value.is_object() {
            return serde_json::from_value(value).map(Deliver::Commands).map_err(|e| D::Error::custom(format!("deliver: {e}")));
        }
        serde_json::from_value(value)
            .map(Deliver::Known)
            .map_err(|_| D::Error::custom("deliver is \"pull request\", \"folder\" or { commands = [\"...\"] }"))
    }
}

/// What a card is in while it is at one place of its Blueprint.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum StepType {
    /// A step an agent does.
    Agent,
    /// Checks: the board tries the work.
    Checks,
    /// Review: a person decides.
    Approval,
    /// A step a person does and marks done.
    Task,
}

/// One place a card can be between the Inbox and Done: a step as written, or one of the two the
/// board adds.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Place<'a> {
    pub name: &'a str,
    pub kind: StepType,
    /// The step as written; none for Checks and Review.
    pub step: Option<&'a Step>,
}

impl Place<'_> {
    /// Whether a person must say so before the card leaves.
    pub fn waits(&self) -> bool {
        matches!(self.kind, StepType::Approval | StepType::Task) || self.step.is_some_and(|s| s.approve)
    }
}

impl Step {
    /// What to do, or none when nothing is written.
    pub fn work_text(&self) -> Option<&str> {
        Some(self.work.trim()).filter(|s| !s.is_empty())
    }

    /// What must be true when it is done, one line each, or none.
    pub fn check_text(&self) -> Option<String> {
        (!self.check.is_empty()).then(|| self.check.iter().map(|c| format!("- {}", c.trim())).collect::<Vec<_>>().join("\n"))
    }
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
    match read(text)? {
        (file, problems) if problems.is_empty() => Ok(file),
        (_, problems) => Err(problems),
    }
}

/// The file as far as it reads, with every problem the board has with it. Only text that is not
/// TOML of the right shape gives no file. For the editor, which shows a half-fixed file with its
/// problems beside the steps concerned.
pub fn read(text: &str) -> Result<(BlueprintFile, Vec<String>), Vec<String>> {
    let text = &*crate::schema::without_extensions(text);
    if is_old_format(text) {
        return Err(vec![OLD_FORMAT.into()]);
    }
    let mut file: BlueprintFile = toml::from_str(text).map_err(|e| {
        let line = e.span().map(|s| text[..s.start.min(text.len())].matches('\n').count() + 1);
        let at = line.map(|l| format!("line {l}: ")).unwrap_or_default();
        vec![format!("{at}{}. Fix: compare this entry with the default blueprint.", e.message().trim_end_matches('.'))]
    })?;
    if file.default.is_empty() {
        let mut open = file.blueprints.iter().filter(|(_, b)| b.labels.is_empty() || file.blueprints.len() == 1);
        if let (Some((name, _)), None) = (open.next(), open.next()) {
            file.default = name.clone();
        }
    }
    let problems = problems(&file);
    Ok((file, problems))
}

/// Whether the text was written before steps: version 1, or a Blueprint with phases.
fn is_old_format(text: &str) -> bool {
    let Ok(table) = text.parse::<toml::Table>() else { return false };
    let phases = |t: &toml::Value| t.as_table().is_some_and(|all| all.values().any(|b| b.get("phases").is_some() || b.get("base").is_some()));
    table.get("version").and_then(|v| v.as_integer()) == Some(1) || table.contains_key("workflows") || table.get("blueprints").is_some_and(phases)
}

/// Whether one Blueprint, kept from an earlier read of the file, still holds the safety floor. A
/// kept version that fails is never followed: the card takes the current one instead.
pub fn holds_floor(name: &str, blueprint: &Blueprint) -> bool {
    let blueprints = BTreeMap::from([(name.to_string(), blueprint.clone())]);
    problems(&BlueprintFile { version: VERSION, default: name.to_string(), blueprints }).is_empty()
}

fn problems(file: &BlueprintFile) -> Vec<String> {
    let mut out = vec![];
    if file.version != VERSION {
        out.push(format!("version {} is not known. Fix: set version = {VERSION}.", file.version));
    }
    if file.default.is_empty() {
        out.push("the file does not say which blueprint a card without labels takes. Fix: add default = \"...\" at the top.".into());
    } else if !file.blueprints.contains_key(&file.default) {
        out.push(format!("default names \"{}\", which is not a blueprint in this file.", file.default));
    }
    let mut claimed = BTreeMap::<String, &str>::new();
    for (name, blueprint) in &file.blueprints {
        for label in &blueprint.labels {
            if let Some(other) = claimed.insert(label.to_ascii_lowercase(), name) {
                out.push(format!("blueprints \"{other}\" and \"{name}\" both claim the label \"{label}\". Fix: give it to one."));
            }
        }
        if blueprint.steps.is_empty() {
            out.push(format!("blueprint \"{name}\" has no steps. Fix: add a [[blueprints.{name}.steps]] entry with a name and what to do."));
        }
        let mut seen = BTreeSet::new();
        for (at, step) in blueprint.steps.iter().enumerate() {
            step_problems(name, step, blueprint.is_plan(at), &mut out);
            if !seen.insert(step.name.trim().to_lowercase()) {
                out.push(format!("blueprint \"{name}\" has two steps called \"{}\". Fix: give each its own name.", step.name));
            }
        }
        deliver_problems(name, blueprint, &mut out);
        if let Some(pick) = &blueprint.checker {
            pick_problems(&pick.provider, &pick.model, &mut |what| out.push(format!("blueprint \"{name}\", checker: {what}")));
        }
    }
    out
}

const NO_CREDENTIALS: &str = "this text looks like it holds a password or key. Fix: keep credentials out of this file; name a secret in `secrets` beside the delivery's commands, or leave it in the connection's own settings.";

fn step_problems(blueprint: &str, step: &Step, plan: bool, out: &mut Vec<String>) {
    let at = format!("blueprint \"{blueprint}\", step \"{}\"", step.name);
    let mut no = |what: &str| out.push(format!("{at}: {what}"));
    let name = step.name.trim();
    if name.is_empty() {
        no("the name is empty.");
    }
    if [Phase::INBOX, CHECKS, REVIEW, Phase::DONE].iter().any(|kept| name.eq_ignore_ascii_case(kept)) {
        no("Inbox, Checks, Review and Done are places the board adds to every blueprint. Fix: remove this step if it is one of them, or pick another name.");
    }
    if step.name != name {
        no("the name starts or ends with a space. Fix: remove it.");
    }
    for skill in step.skills.iter().filter(|s| !crate::skills::valid_name(s)) {
        no(&format!("\"{skill}\" is not a usable skill name. Fix: pick one of the Project's skills."));
    }
    for why in step.tools.iter().filter_map(|t| tool_entry_problem(t)) {
        no(&why);
    }
    let texts = step.check.iter().chain(&step.when).chain(&step.end_when).chain([&step.work]);
    if texts.into_iter().any(|t| text_holds_secret(t)) {
        no(NO_CREDENTIALS);
    }
    if step.check.iter().any(|c| c.trim().is_empty()) {
        no("a line in check is empty. Fix: say what must be true, or remove it.");
    }
    for (key, text) in [("when", &step.when), ("end_when", &step.end_when)] {
        if text.as_deref().is_some_and(|t| t.trim().is_empty()) {
            no(&format!("{key} is empty. Fix: say in words when it applies, or remove it."));
        }
    }
    pick_problems(&step.provider, &step.model, &mut no);
    if step.who == Who::You {
        if step.approve || step.end_when.is_some() || step.provider.is_some() || step.model.is_some() || !(step.skills.is_empty() && step.tools.is_empty() && step.check.is_empty()) {
            no("provider, model, skills, tools, check, approve and end_when are for an agent's step. Fix: remove them; you mark your own step done when you are happy with it.");
        }
        return;
    }
    if plan && !step.check.is_empty() {
        no("a plan has no check, because you read and approve it yourself. Fix: move these lines to the step that builds.");
    }
    if step.approve && step.end_when.is_some() {
        no("end_when is not needed where you approve: you decide there. Fix: remove end_when or approve.");
    }
}

/// A provider or model is a name. Which providers the board can run is checked by the engine.
fn pick_problems(provider: &Option<String>, model: &Option<String>, no: &mut impl FnMut(&str)) {
    for (key, value) in [("provider", provider), ("model", model)] {
        let Some(value) = value else { continue };
        if value.is_empty() || value.len() > 100 || value.contains(char::is_whitespace) {
            no(&format!("{key} must be one name without spaces. Fix: pick one, or remove it."));
        } else if text_holds_secret(value) {
            no(NO_CREDENTIALS);
        }
    }
}

fn deliver_problems(blueprint: &str, flow: &Blueprint, out: &mut Vec<String>) {
    let mut no = |what: String| out.push(format!("blueprint \"{blueprint}\", deliver: {what}"));
    if flow.pull_request() && flow.last_build().is_none() && !flow.steps.is_empty() {
        no("a pull request needs a step in which an agent builds something. Fix: add one, or deliver another way.".into());
    }
    let Some(Deliver::Commands(own)) = &flow.deliver else { return };
    if own.commands.is_empty() || own.commands.iter().any(|c| c.trim().is_empty()) {
        no("there is no command to run, or one is empty. Fix: write the commands, or remove deliver.".into());
    }
    if own.commands.iter().any(|c| text_holds_secret(c)) {
        no(NO_CREDENTIALS.into());
    }
    for (i, secret) in own.secrets.iter().enumerate() {
        if !crate::secrets::valid_name(secret) {
            no(format!("the secret name \"{secret}\" must be letters, digits and underscores, not starting with a digit, as it is an environment variable."));
        }
        if own.secrets[..i].contains(secret) {
            no(format!("the secret \"{secret}\" is listed twice."));
        }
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
    pub fn pull_request(&self) -> bool {
        self.deliver == Some(Deliver::Known(DeliverKind::PullRequest))
    }

    pub fn saves_to_folder(&self) -> bool {
        self.deliver == Some(Deliver::Known(DeliverKind::Folder))
    }

    pub fn delivery_commands(&self) -> Option<&DeliverCommands> {
        match &self.deliver {
            Some(Deliver::Commands(own)) => Some(own),
            _ => None,
        }
    }

    /// The step that drafts the plan: the first, when an agent does it, you approve it and an
    /// agent works after it. A blueprint without one starts straight into its first step.
    pub fn plan_step(&self) -> Option<&Step> {
        let builds_after = self.steps.iter().skip(1).any(|s| s.who == Who::Agent);
        self.steps.first().filter(|s| s.who == Who::Agent && s.approve && builds_after)
    }

    /// Whether the step (or place) at `index` is the plan.
    pub fn is_plan(&self, index: usize) -> bool {
        index == 0 && self.plan_step().is_some()
    }

    fn builds(&self, index: usize) -> bool {
        self.steps.get(index).is_some_and(|s| s.who == Who::Agent) && !self.is_plan(index)
    }

    /// The first step in which an agent builds.
    pub fn build_step(&self) -> Option<&Step> {
        (0..self.steps.len()).find(|i| self.builds(*i)).map(|i| &self.steps[i])
    }

    /// The last step in which an agent builds.
    pub fn last_build(&self) -> Option<&Step> {
        (0..self.steps.len()).rev().find(|i| self.builds(*i)).map(|i| &self.steps[i])
    }

    /// Whether the board tries the work itself before a person reviews it: always for a pull
    /// request, and only there.
    pub fn has_checks(&self) -> bool {
        self.pull_request() && self.last_build().is_some()
    }

    /// Every place between the Inbox and Done, in order: the steps, Checks after the last step
    /// that builds, and Review at the end.
    pub fn places(&self) -> Vec<Place<'_>> {
        let checked = self.last_build().filter(|_| self.has_checks()).map(|s| s.name.as_str());
        let mut out = Vec::with_capacity(self.steps.len() + 2);
        for step in &self.steps {
            let kind = if step.who == Who::You { StepType::Task } else { StepType::Agent };
            out.push(Place { name: &step.name, kind, step: Some(step) });
            if checked == Some(step.name.as_str()) {
                out.push(Place { name: CHECKS, kind: StepType::Checks, step: None });
            }
        }
        out.push(Place { name: REVIEW, kind: StepType::Approval, step: None });
        out
    }

    pub fn place(&self, name: &str) -> Option<Place<'_>> {
        self.places().into_iter().find(|p| p.name == name)
    }

    /// What the card is in while it is at the place called `name`.
    pub fn kind_of(&self, name: &str) -> Option<StepType> {
        self.place(name).map(|p| p.kind)
    }

    /// The step called `name`, as written.
    pub fn step(&self, name: &str) -> Option<&Step> {
        self.steps.iter().find(|s| s.name == name)
    }

    /// The position of the place called `name`.
    pub fn index_of(&self, name: &str) -> Option<usize> {
        self.places().iter().position(|p| p.name == name)
    }

    /// Where a card can go forward from the place at `from` (none: from the Inbox), in the order
    /// to try them: ending here where the step says it may, then each step after it up to and
    /// including the first without a `when`. Checks and Review have none, so no condition ever
    /// skips them.
    pub fn onward(&self, from: Option<usize>) -> Vec<Path> {
        let places = self.places();
        let mut out = vec![];
        let ends = from.and_then(|at| places.get(at)?.step?.end_when.clone());
        if let Some(when) = ends {
            out.push(Path { to: PathTo::Finished, when: Some(when) });
        }
        for (at, place) in places.iter().enumerate().skip(from.map_or(0, |at| at + 1)) {
            let when = place.step.and_then(|s| s.when.clone());
            let last = when.is_none();
            out.push(Path { to: PathTo::Place(at), when });
            if last {
                return out;
            }
        }
        out.push(Path { to: PathTo::Done, when: None });
        out
    }
}

/// Where a path ends.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PathTo {
    /// The place at this position in the Blueprint.
    Place(usize),
    /// Done, through the delivery when there is one.
    Done,
    /// Done with nothing delivered: the step's `end_when` holds.
    Finished,
}

/// A way forward from one place.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Path {
    pub to: PathTo,
    /// When a card takes it, in plain words. `None`: whenever nothing before it fits.
    pub when: Option<String>,
}
