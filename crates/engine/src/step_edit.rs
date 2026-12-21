//! One step of a Blueprint, edited from the app: add it, change it, move it or take it out. Only
//! the settings that differ are rewritten, so comments and everything else stay as written.

use serde::{Deserialize, Serialize};
use toml_edit::{Array, ArrayOfTables, DocumentMut, InlineTable, Item, Table, Value};

use crate::blueprint::{self, AgentPick, Blueprint, Step, Who};

#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct StepEdit {
    pub blueprint: String,
    /// The step being changed, by its name now; `None` adds one.
    #[serde(default)]
    pub original: Option<String>,
    /// For a new step, the one it follows; `None` puts it first.
    #[serde(default)]
    pub after: Option<String>,
    /// The step as it is to be, whole.
    pub step: Step,
}

/// The file before and after, to read before anything is written. `before` is `None` when the
/// project has no file yet.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct StepChange {
    pub before: Option<String>,
    pub after: String,
}

/// What can be done to a step in the list apart from changing its settings.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum StepMove {
    Up,
    Down,
    Remove,
}

const UNREADABLE: &str = "the file cannot be read, so it cannot be changed here. Fix: correct it in the File view first.";

/// The Blueprint called `name` as the board reads it, and the file to edit it in.
fn open(text: &str, name: &str) -> Result<(Blueprint, DocumentMut), String> {
    let (mut file, _) = blueprint::read(text).map_err(|p| if p == [blueprint::OLD_FORMAT] { p[0].clone() } else { UNREADABLE.to_string() })?;
    let flow = file.blueprints.remove(name).ok_or_else(|| format!("there is no blueprint \"{name}\"."))?;
    Ok((flow, text.parse::<DocumentMut>().map_err(|_| UNREADABLE)?))
}

fn table_of<'a>(doc: &'a mut DocumentMut, name: &str) -> Result<&'a mut Table, String> {
    let table = doc.get_mut("blueprints").and_then(|b| b.get_mut(name)).and_then(Item::as_table_mut);
    table.ok_or_else(|| UNREADABLE.to_string())
}

fn steps_of<'a>(doc: &'a mut DocumentMut, name: &str) -> Result<&'a mut ArrayOfTables, String> {
    let steps = table_of(doc, name)?.entry("steps").or_insert_with(|| Item::ArrayOfTables(ArrayOfTables::new()));
    steps.as_array_of_tables_mut().ok_or_else(|| UNREADABLE.to_string())
}

fn at(flow: &Blueprint, step: &str) -> Result<usize, String> {
    flow.steps.iter().position(|s| s.name == step).ok_or_else(|| format!("there is no step \"{step}\". Fix: reload, then try again."))
}

pub(crate) fn apply(text: &str, edit: &StepEdit) -> Result<String, String> {
    let (flow, mut doc) = open(text, &edit.blueprint)?;
    let clean = |lines: &[String]| lines.iter().map(|l| l.trim().to_string()).filter(|l| !l.is_empty()).collect::<Vec<_>>();
    let some = |text: &Option<String>| text.as_deref().map(str::trim).filter(|t| !t.is_empty()).map(String::from);
    let step = Step {
        name: edit.step.name.trim().into(),
        work: edit.step.work.trim().into(),
        skills: clean(&edit.step.skills),
        check: clean(&edit.step.check),
        tools: clean(&edit.step.tools),
        provider: some(&edit.step.provider),
        model: some(&edit.step.model),
        when: some(&edit.step.when),
        end_when: some(&edit.step.end_when),
        ..edit.step.clone()
    };
    if step.name.is_empty() {
        return Err("give the step a name.".into());
    }
    let steps = steps_of(&mut doc, &edit.blueprint)?;
    match &edit.original {
        Some(original) => {
            let i = at(&flow, original)?;
            write(steps.get_mut(i).ok_or(UNREADABLE)?, &flow.steps[i], &step);
        }
        None => {
            let i = match &edit.after {
                None => 0,
                Some(after) => 1 + at(&flow, after)?,
            };
            let mut table = Table::new();
            write(&mut table, &Step::default(), &step);
            let rest: Vec<Table> = std::mem::take(steps).into_iter().collect();
            refill(steps, rest, |all| all.insert(i, table));
        }
    }
    Ok(doc.to_string())
}

/// Say which agent and model check a Blueprint's work; an empty pick goes back to the project's.
pub(crate) fn checks(text: &str, blueprint: &str, pick: &AgentPick) -> Result<String, String> {
    let (_, mut doc) = open(text, blueprint)?;
    let table = table_of(&mut doc, blueprint)?;
    let mut out = InlineTable::new();
    for (key, value) in [("provider", &pick.provider), ("model", &pick.model)] {
        if let Some(v) = value.as_deref().map(str::trim).filter(|v| !v.is_empty()) {
            out.insert(key, v.into());
        }
    }
    if out.is_empty() {
        table.remove("checker");
    } else {
        table.insert("checker", Item::Value(Value::InlineTable(out)));
    }
    Ok(doc.to_string())
}

/// Move a step one place, or take it out.
pub(crate) fn reshape(text: &str, blueprint: &str, step: &str, how: StepMove) -> Result<String, String> {
    let (flow, mut doc) = open(text, blueprint)?;
    let i = at(&flow, step)?;
    match how {
        StepMove::Up if i == 0 => return Err(format!("\"{step}\" is already the first step.")),
        StepMove::Down if i + 1 == flow.steps.len() => return Err(format!("\"{step}\" is already the last step.")),
        StepMove::Remove if flow.steps.len() < 2 => return Err("a Blueprint needs at least one step.".into()),
        _ => {}
    }
    let steps = steps_of(&mut doc, blueprint)?;
    let rest: Vec<Table> = std::mem::take(steps).into_iter().collect();
    refill(steps, rest, |all| match how {
        StepMove::Up => all.swap(i - 1, i),
        StepMove::Down => all.swap(i, i + 1),
        StepMove::Remove => {
            all.remove(i);
        }
    });
    Ok(doc.to_string())
}

/// Change the list and put it back where it was. A table is written where its position in the
/// file says, so the positions stay with the places, not with the steps that move between them.
fn refill(steps: &mut ArrayOfTables, mut all: Vec<Table>, change: impl FnOnce(&mut Vec<Table>)) {
    let mut places: Vec<Option<isize>> = all.iter().map(Table::position).collect();
    change(&mut all);
    // A new step shares the place of the one before it, and is written after it.
    let last = places.iter().rev().find_map(|p| *p);
    places.resize(all.len(), last);
    for (mut table, place) in all.into_iter().zip(places) {
        if place.is_some() {
            table.set_position(place);
        }
        steps.push(table);
    }
}

fn list(lines: &[String]) -> Value {
    let mut out: Array = lines.iter().map(String::as_str).collect();
    // Sentences read better one to a line.
    if lines.iter().map(String::len).sum::<usize>() > 80 {
        for v in out.iter_mut() {
            v.decor_mut().set_prefix("\n  ");
        }
        out.set_trailing("\n");
        out.set_trailing_comma(true);
    }
    out.into()
}

/// Write what differs from `was`, keeping the comment beside a value it replaces. What says
/// nothing (empty, false, the default) is not written.
fn write(table: &mut Table, was: &Step, now: &Step) {
    let mut set = |key: &str, differs: bool, new: Option<Value>| {
        if !differs {
            return;
        }
        let Some(mut new) = new else {
            table.remove(key);
            return;
        };
        if let Some(old) = table.get(key).and_then(Item::as_value) {
            *new.decor_mut() = old.decor().clone();
        }
        table.insert(key, Item::Value(new));
    };
    let words = |t: &str| (!t.is_empty()).then(|| Value::from(t));
    let lines = |l: &[String]| (!l.is_empty()).then(|| list(l));
    set("name", was.name != now.name, words(&now.name));
    set("when", was.when != now.when, now.when.as_deref().and_then(words));
    set("do", was.work != now.work, words(&now.work));
    set("skills", was.skills != now.skills, lines(&now.skills));
    set("check", was.check != now.check, lines(&now.check));
    set("approve", was.approve != now.approve, now.approve.then(|| true.into()));
    set("end_when", was.end_when != now.end_when, now.end_when.as_deref().and_then(words));
    set("who", was.who != now.who, (now.who == Who::You).then(|| "you".into()));
    set("tools", was.tools != now.tools, lines(&now.tools));
    set("provider", was.provider != now.provider, now.provider.as_deref().and_then(words));
    set("model", was.model != now.model, now.model.as_deref().and_then(words));
}
