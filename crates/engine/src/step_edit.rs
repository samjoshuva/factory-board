//! One step of a Blueprint as a form: add it, or change it. Only the settings that differ are
//! rewritten: comments and everything the form does not hold stay as written. A step of a Blueprint
//! with a base is changed through its `override`; steps are added and renamed only where the
//! Blueprint lists its own.

use serde::{Deserialize, Serialize};
use toml_edit::{value, Array, DocumentMut, InlineTable, Item, Table, TableLike, Value};

use crate::blueprint::{self, PhasePath, PhaseQuestion, StepType, BlueprintPhase};

/// What the form holds for one step. Empty text and an empty list mean the setting is not written.
#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct StepEdit {
    #[serde(alias = "workflow")]
    pub blueprint: String,
    /// The step being changed, by its name now; `None` adds one.
    #[serde(default)]
    pub original: Option<String>,
    /// For a new step, the one it follows; `None` puts it first.
    #[serde(default)]
    pub after: Option<String>,
    pub name: String,
    pub step: StepType,
    /// Agent only.
    #[serde(default)]
    pub goal: String,
    #[serde(default)]
    pub done_when: String,
    #[serde(default)]
    pub skills: Vec<String>,
    #[serde(default)]
    pub tools: Vec<String>,
    /// Task, wait and approval: what the person is to do or is asked.
    #[serde(default)]
    pub prompt: String,
    /// Whether a person must say so before the card leaves. Approval and deliver always do.
    #[serde(default)]
    pub wait: bool,
    /// Agent and checks.
    #[serde(default)]
    pub question: Option<PhaseQuestion>,
    #[serde(default)]
    pub paths: Vec<PhasePath>,
    /// Checks only.
    #[serde(default)]
    pub project_checks: bool,
    #[serde(default)]
    pub judge_criteria: bool,
    #[serde(default)]
    pub review: bool,
    #[serde(default)]
    pub checklist: String,
    /// Checks: the step it goes back to when it fails; `None` stops and asks.
    #[serde(default)]
    pub back_to: Option<String>,
    #[serde(default)]
    pub retries: Option<u32>,
    /// Checks and deliver.
    #[serde(default)]
    pub commands: Vec<String>,
    /// Wait only.
    #[serde(default)]
    pub file: String,
    /// Deliver only.
    #[serde(default)]
    pub pull_request: bool,
    #[serde(default)]
    pub save_to_folder: bool,
}

/// The file before and after, to read before anything is written. `before` is `None` when the
/// project has no file yet.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct StepChange {
    pub before: Option<String>,
    pub after: String,
}

const UNREADABLE: &str = "the file cannot be read, so the form cannot change it. Fix: correct it in the File view first.";

pub(crate) fn apply(text: &str, edit: &StepEdit) -> Result<String, String> {
    let (file, _) = blueprint::read(text).map_err(|_| UNREADABLE.to_string())?;
    let flow = file.blueprints.get(&edit.blueprint).ok_or_else(|| format!("there is no blueprint \"{}\".", edit.blueprint))?;
    let mut doc = text.parse::<DocumentMut>().map_err(|_| UNREADABLE.to_string())?;
    let name = edit.name.trim();
    if name.is_empty() {
        return Err("give the step a name.".into());
    }
    let taken = flow.phases.iter().any(|p| p.name == name && edit.original.as_deref() != Some(name));
    if taken {
        return Err(format!("there is already a step called \"{name}\". Fix: pick another name."));
    }
    let table = doc
        .get_mut("blueprints")
        .and_then(Item::as_table_like_mut)
        .and_then(|w| w.get_mut(&edit.blueprint))
        .and_then(Item::as_table_like_mut)
        .ok_or(UNREADABLE)?;
    match &edit.original {
        Some(original) => {
            let was = flow.phase(original).ok_or_else(|| format!("there is no step \"{original}\". Fix: reload, then edit again."))?;
            if flow.base.is_some() {
                if original != name {
                    return Err("this Blueprint takes its steps from another, so a step cannot be renamed here. Fix: rename it there.".into());
                }
                let over = child(child(table, "override", true)?, original, false)?;
                write(over, was, edit, true);
            } else {
                let phases = table.get_mut("phases").and_then(Item::as_array_of_tables_mut).ok_or(UNREADABLE)?;
                let phase = phases.iter_mut().find(|p| p.get("name").and_then(Item::as_str) == Some(original)).ok_or(UNREADABLE)?;
                write(phase, was, edit, false);
                if original != name {
                    set(phase, "name", value(name));
                    rename(table, original, name);
                }
            }
        }
        None => {
            if flow.base.is_some() {
                return Err("this Blueprint takes its steps from another, so steps are added there.".into());
            }
            let at = match &edit.after {
                None => 0,
                Some(after) => 1 + flow.phases.iter().position(|p| &p.name == after).ok_or_else(|| format!("there is no step \"{after}\"."))?,
            };
            let phases = table.get_mut("phases").and_then(Item::as_array_of_tables_mut).ok_or(UNREADABLE)?;
            let mut phase = Table::new();
            phase.insert("name", value(name));
            phase.insert("step", value(kind(edit.step)));
            write(&mut phase, &blank(name, edit.step), edit, false);
            phases.insert(at, phase);
        }
    }
    Ok(doc.to_string())
}

/// What can be done to a step in the list apart from changing its settings.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum StepMove {
    Up,
    Down,
    Remove,
}

/// Move a step one place, or take it out. A step something else points at cannot be taken out,
/// and a Blueprint that takes its steps from another cannot be reshaped here.
pub(crate) fn reshape(text: &str, blueprint: &str, step: &str, how: StepMove) -> Result<String, String> {
    let (file, _) = blueprint::read(text).map_err(|_| UNREADABLE.to_string())?;
    let flow = file.blueprints.get(blueprint).ok_or_else(|| format!("there is no blueprint \"{blueprint}\"."))?;
    if flow.base.is_some() {
        return Err("this Blueprint takes its steps from another, so steps are moved and removed there.".into());
    }
    let at = flow.phases.iter().position(|p| p.name == step).ok_or_else(|| format!("there is no step \"{step}\". Fix: reload, then try again."))?;
    let last = flow.phases.len() - 1;
    match how {
        StepMove::Up if at == 0 => return Err(format!("\"{step}\" is already the first step.")),
        StepMove::Down if at == last => return Err(format!("\"{step}\" is already the last step.")),
        StepMove::Up | StepMove::Down => {
            let mut order: Vec<&str> = flow.phases.iter().map(|p| p.name.as_str()).collect();
            order.swap(at, if how == StepMove::Up { at - 1 } else { at + 1 });
            let place = |n: &str| order.iter().position(|x| *x == n);
            if let Some(p) = flow.phases.iter().find(|p| p.on_fail.as_ref().is_some_and(|f| place(&f.back_to) >= place(&p.name))) {
                let back = &p.on_fail.as_ref().map(|f| f.back_to.as_str()).unwrap_or_default();
                return Err(format!("{} goes back to {back} when it fails, so {back} has to stay before it. Fix: change that first.", p.name));
            }
        }
        StepMove::Remove => {
            if flow.phases.len() < 2 {
                return Err("a Blueprint needs at least one step.".into());
            }
            let pointed: Vec<&str> = flow
                .phases
                .iter()
                .filter(|p| {
                    p.name != step
                        && (p.paths.iter().any(|x| x.to == step)
                            || p.on_fail.as_ref().is_some_and(|f| f.back_to == step)
                            || p.approved.as_deref() == Some(step)
                            || p.changes.as_deref() == Some(step))
                })
                .map(|p| p.name.as_str())
                .collect();
            if !pointed.is_empty() || flow.inbox.iter().any(|x| x.to == step) {
                let who = if pointed.is_empty() { "the start of the Blueprint".to_string() } else { pointed.join(", ") };
                return Err(format!("{who} sends cards to \"{step}\", so it cannot be removed. Fix: change where they go first."));
            }
            if file.blueprints.values().any(|w| w.base.as_deref() == Some(blueprint)) {
                return Err("another Blueprint takes its steps from this one, so a step cannot be removed here. Fix: change that Blueprint first.".into());
            }
        }
    }
    let mut doc = text.parse::<DocumentMut>().map_err(|_| UNREADABLE.to_string())?;
    let table = doc
        .get_mut("blueprints")
        .and_then(Item::as_table_like_mut)
        .and_then(|w| w.get_mut(blueprint))
        .and_then(Item::as_table_like_mut)
        .ok_or(UNREADABLE)?;
    let phases = table.get_mut("phases").and_then(Item::as_array_of_tables_mut).ok_or(UNREADABLE)?;
    match how {
        StepMove::Remove => {
            phases.remove(at);
        }
        StepMove::Up | StepMove::Down => {
            let to = if how == StepMove::Up { at - 1 } else { at + 1 };
            // A table is written where its position says, so the two swap positions as well.
            let (a, b) = (phases.get(at).and_then(Table::position), phases.get(to).and_then(Table::position));
            let moved = phases.remove(at);
            phases.insert(to, moved);
            if let (Some(a), Some(b)) = (a, b) {
                phases.get_mut(at).map(|t| t.set_position(Some(a)));
                phases.get_mut(to).map(|t| t.set_position(Some(b)));
            }
        }
    }
    Ok(doc.to_string())
}

/// A step with nothing but its name and type, to compare a new one against.
fn blank(name: &str, step: StepType) -> BlueprintPhase {
    toml::from_str(&format!("name = {}\nstep = \"{}\"", Value::from(name), kind(step))).expect("a name and a step are a whole phase")
}

fn kind(step: StepType) -> &'static str {
    match step {
        StepType::Agent => "agent",
        StepType::Checks => "checks",
        StepType::Approval => "approval",
        StepType::Task => "task",
        StepType::Wait => "wait",
        StepType::Deliver => "deliver",
    }
}

fn child<'a>(table: &'a mut dyn TableLike, key: &str, implicit: bool) -> Result<&'a mut dyn TableLike, String> {
    if !table.contains_key(key) {
        let mut new = Table::new();
        new.set_implicit(implicit);
        table.insert(key, Item::Table(new));
    }
    table.get_mut(key).and_then(Item::as_table_like_mut).ok_or_else(|| UNREADABLE.to_string())
}

/// Set a key, keeping the comment beside the value it replaces.
fn set(table: &mut dyn TableLike, key: &str, mut item: Item) {
    if let (Some(old), Some(new)) = (table.get(key).and_then(Item::as_value), item.as_value_mut()) {
        *new.decor_mut() = old.decor().clone();
    }
    table.insert(key, item);
}

fn strings(values: &[String]) -> Item {
    value(values.iter().map(String::as_str).collect::<Array>())
}

fn clean(values: &[String]) -> Vec<String> {
    values.iter().map(|v| v.trim().to_string()).filter(|v| !v.is_empty()).collect()
}

/// Write what differs from `was`. In an override a setting cannot be taken out (leaving it out
/// means the base's), so it is written empty or false instead.
fn write(table: &mut dyn TableLike, was: &BlueprintPhase, edit: &StepEdit, over: bool) {
    let text = |table: &mut dyn TableLike, key: &str, old: Option<&str>, new: &str| {
        let new = new.trim();
        if old.unwrap_or_default().trim() == new {
            return;
        }
        if new.is_empty() && !over {
            table.remove(key);
        } else {
            set(table, key, value(new));
        }
    };
    let flag = |table: &mut dyn TableLike, key: &str, old: bool, new: bool| {
        if old == new {
            return;
        }
        if !new && !over {
            table.remove(key);
        } else {
            set(table, key, value(new));
        }
    };
    let list = |table: &mut dyn TableLike, key: &str, old: &[String], new: &[String]| {
        let new = clean(new);
        if old == new.as_slice() {
            return;
        }
        if new.is_empty() && !over {
            table.remove(key);
        } else {
            set(table, key, strings(&new));
        }
    };

    let agent = edit.step == StepType::Agent;
    let checks = edit.step == StepType::Checks;
    let deliver = edit.step == StepType::Deliver;
    if agent {
        // `prompt` is the older name of an agent's goal: saving the goal replaces it.
        let old = was.goal.as_deref().or(was.prompt.as_deref());
        if old.unwrap_or_default().trim() != edit.goal.trim() {
            table.remove("prompt");
            text(table, "goal", old, &edit.goal);
        }
        text(table, "done_when", was.done_when.as_deref(), &edit.done_when);
        list(table, "skills", &was.skills, &edit.skills);
        list(table, "tools", &was.tools, &edit.tools);
    }
    if matches!(edit.step, StepType::Task | StepType::Wait | StepType::Approval) {
        text(table, "prompt", was.prompt.as_deref(), &edit.prompt);
    }
    if !matches!(edit.step, StepType::Approval | StepType::Deliver) {
        flag(table, "wait", was.waits(), edit.wait);
    }
    if agent || checks {
        let question = edit.question.as_ref().filter(|q| !q.ask.trim().is_empty());
        if was.question.as_ref() != question {
            match question {
                Some(q) => {
                    let mut t = InlineTable::new();
                    t.insert("ask", q.ask.trim().into());
                    if let Some(when) = q.when.as_deref().map(str::trim).filter(|w| !w.is_empty()) {
                        t.insert("when", when.into());
                    }
                    set(table, "question", value(t));
                }
                None => {
                    table.remove("question");
                }
            }
        }
    }
    if !matches!(edit.step, StepType::Approval | StepType::Deliver) && was.paths != edit.paths {
        if edit.paths.is_empty() && !over {
            table.remove("paths");
        } else {
            let mut all = Array::new();
            for path in &edit.paths {
                let mut t = InlineTable::new();
                t.insert("to", path.to.as_str().into());
                if let Some(when) = path.when.as_deref().map(str::trim).filter(|w| !w.is_empty()) {
                    t.insert("when", when.into());
                }
                all.push(t);
            }
            set(table, "paths", value(all));
        }
    }
    if checks {
        flag(table, "project_checks", was.project_checks, edit.project_checks);
        flag(table, "judge_criteria", was.judge_criteria, edit.judge_criteria);
        flag(table, "review", was.review, edit.review);
        text(table, "checklist", was.checklist.as_deref(), &edit.checklist);
        let old = was.on_fail.as_ref().map(|f| (f.back_to.as_str(), f.retries));
        let new = edit.back_to.as_deref().filter(|b| !b.is_empty()).map(|b| (b, edit.retries));
        if old != new {
            match new {
                Some((back_to, retries)) => {
                    let mut t = InlineTable::new();
                    t.insert("back_to", back_to.into());
                    if let Some(n) = retries {
                        t.insert("retries", i64::from(n).into());
                    }
                    set(table, "on_fail", value(t));
                }
                None => {
                    table.remove("on_fail");
                }
            }
        }
    }
    if checks || deliver {
        list(table, "commands", &was.commands, &edit.commands);
    }
    if edit.step == StepType::Wait {
        text(table, "file", was.file.as_deref(), &edit.file);
    }
    if deliver {
        flag(table, "pull_request", was.pull_request, edit.pull_request);
        flag(table, "save_to_folder", was.save_to_folder, edit.save_to_folder);
    }
}

/// Point everything in the Blueprint that names a step at its new name.
fn rename(blueprint: &mut dyn TableLike, from: &str, to: &str) {
    fn value_of(v: &mut Value, from: &str, to: &str) {
        if v.as_str() == Some(from) {
            let decor = v.decor().clone();
            *v = Value::from(to);
            *v.decor_mut() = decor;
        }
    }
    fn destinations(item: Option<&mut Item>, from: &str, to: &str) {
        match item {
            Some(Item::Value(Value::Array(all))) => {
                for t in all.iter_mut().filter_map(Value::as_inline_table_mut) {
                    if let Some(v) = t.get_mut("to") {
                        value_of(v, from, to);
                    }
                }
            }
            Some(Item::ArrayOfTables(all)) => {
                for t in all.iter_mut() {
                    if let Some(Item::Value(v)) = t.get_mut("to") {
                        value_of(v, from, to);
                    }
                }
            }
            _ => {}
        }
    }
    destinations(blueprint.get_mut("inbox"), from, to);
    let Some(phases) = blueprint.get_mut("phases").and_then(Item::as_array_of_tables_mut) else { return };
    for phase in phases.iter_mut() {
        destinations(phase.get_mut("paths"), from, to);
        for key in ["approved", "changes"] {
            if let Some(Item::Value(v)) = phase.get_mut(key) {
                value_of(v, from, to);
            }
        }
        if let Some(back) = phase.get_mut("on_fail").and_then(Item::as_table_like_mut) {
            if let Some(Item::Value(v)) = back.get_mut("back_to") {
                value_of(v, from, to);
            }
        }
    }
}
