//! `factory.toml` as a form: what the text says, and changing one setting of it. Only the lines
//! concerned are rewritten: comments and every other setting stay as written.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};
use toml_edit::{Array, ArrayOfTables, DocumentMut, Item, Table, TableLike, Value};

use crate::config::{self, Check, MergeMethod, ProjectConfig};

/// The file's text as form fields.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct ConfigOutline {
    /// Every setting with defaults filled in; `None` when the text cannot be read as settings.
    pub values: Option<ProjectConfig>,
    /// The settings written in the text, as `section.key`; the rest show a default.
    pub set: Vec<String>,
    pub problems: Vec<OutlineProblem>,
}

/// One problem, with the section it sits in so the form can show it there.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct OutlineProblem {
    pub section: Option<String>,
    pub message: String,
}

/// A new value for one setting. `None` takes the line out, so the default applies.
/// For the list of checks the section is `checks` and the key is empty.
#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct ConfigChange {
    pub section: String,
    pub key: String,
    pub value: Option<ConfigValue>,
}

#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(untagged)]
pub enum ConfigValue {
    Bool(bool),
    Int(i64),
    Float(f64),
    Text(String),
    List(Vec<String>),
    Checks(Vec<Check>),
    Methods(BTreeMap<String, MergeMethod>),
}

pub fn outline(text: &str) -> ConfigOutline {
    let mut set = Vec::new();
    if let Ok(doc) = text.parse::<DocumentMut>() {
        for (section, item) in doc.iter() {
            match item.as_table_like() {
                Some(table) => set.extend(table.iter().map(|(key, _)| format!("{section}.{key}"))),
                None => set.push(section.to_string()),
            }
        }
    }
    let problems = config::parse(text)
        .err()
        .unwrap_or_default()
        .iter()
        .map(|p| OutlineProblem { section: p.line.and_then(|n| section_of(text, n)), message: p.to_string() })
        .collect();
    ConfigOutline { values: toml::from_str(text).ok(), set, problems }
}

/// The top-level table a line belongs to: the nearest header at or above it.
fn section_of(text: &str, line: usize) -> Option<String> {
    let lines: Vec<&str> = text.lines().take(line).collect();
    lines.iter().rev().find_map(|l| {
        let header = l.trim().strip_prefix('[')?.trim_start_matches('[');
        let name = header.split([']', '.']).next()?.trim();
        (!name.is_empty()).then(|| name.to_string())
    })
}

pub fn edit(text: &str, change: &ConfigChange) -> Result<String, String> {
    const UNREADABLE: &str = "the file cannot be read as settings, so fields cannot change it. Fix: correct it in the text view first.";
    toml::from_str::<ProjectConfig>(&crate::schema::without_extensions(text)).map_err(|_| UNREADABLE.to_string())?;
    let mut doc = text.parse::<DocumentMut>().map_err(|_| UNREADABLE.to_string())?;
    if change.section == "checks" {
        set_checks(&mut doc, change.value.as_ref())?;
    } else {
        set_key(&mut doc, change)?;
    }
    let out = doc.to_string();
    toml::from_str::<ProjectConfig>(&crate::schema::without_extensions(&out)).map_err(|_| "that value is not allowed for this setting.".to_string())?;
    Ok(out)
}

fn set_key(doc: &mut DocumentMut, change: &ConfigChange) -> Result<(), String> {
    let ConfigChange { section, key, value } = change;
    if value.is_none() && !doc.contains_key(section) {
        return Ok(());
    }
    let fresh = !doc.contains_key(section);
    let entry = doc.entry(section).or_insert(Item::Table(Table::new()));
    if let Some(table) = entry.as_table_mut().filter(|_| fresh) {
        table.decor_mut().set_prefix("\n");
    }
    let table = entry.as_table_like_mut().ok_or_else(|| format!("[{section}] is not a table in this file."))?;
    match value {
        None => {
            table.remove(key);
        }
        Some(ConfigValue::Methods(methods)) => {
            if methods.is_empty() && !table.contains_key(key) {
                return Ok(());
            }
            let item = table.entry(key).or_insert(Item::Table(Table::new()));
            let methods_table = item.as_table_like_mut().ok_or_else(|| format!("{key} is not a table in this file."))?;
            let gone: Vec<String> = methods_table.iter().map(|(k, _)| k.to_string()).filter(|k| !methods.contains_key(k)).collect();
            for k in gone {
                methods_table.remove(&k);
            }
            for (branch, method) in methods {
                put(methods_table, branch, Value::from(method.as_str()));
            }
        }
        Some(v) => {
            let new = match v {
                ConfigValue::Bool(b) => Value::from(*b),
                ConfigValue::Int(n) => Value::from(*n),
                ConfigValue::Float(n) => Value::from(*n),
                ConfigValue::Text(s) => Value::from(s.as_str()),
                ConfigValue::List(items) => {
                    // An empty list for a line that is not there adds nothing.
                    if items.is_empty() && !table.contains_key(key) {
                        return Ok(());
                    }
                    Value::Array(items.iter().map(String::as_str).collect::<Array>())
                }
                ConfigValue::Checks(_) | ConfigValue::Methods(_) => return Err("that value does not fit this setting.".into()),
            };
            put(table, key, new);
        }
    }
    Ok(())
}

/// Write a value, keeping the comment and spacing around the one it replaces.
fn put(table: &mut dyn TableLike, key: &str, mut value: Value) {
    match table.get_mut(key).and_then(Item::as_value_mut) {
        Some(old) => {
            *value.decor_mut() = old.decor().clone();
            *old = value;
        }
        None => {
            table.insert(key, Item::Value(value));
        }
    }
}

/// Replace the `[[checks]]` list. A check that keeps its name keeps its table, so its comments
/// travel with it; the tables keep their places in the file, in the new order.
fn set_checks(doc: &mut DocumentMut, value: Option<&ConfigValue>) -> Result<(), String> {
    let checks: &[Check] = match value {
        None => &[],
        Some(ConfigValue::Checks(c)) => c,
        Some(ConfigValue::List(l)) if l.is_empty() => &[],
        Some(_) => return Err("that value does not fit the checks.".into()),
    };
    if checks.is_empty() {
        doc.remove("checks");
        return Ok(());
    }
    let mut old: Vec<Option<Table>> = match doc.get("checks") {
        Some(Item::ArrayOfTables(a)) => a.iter().cloned().map(Some).collect(),
        None => Vec::new(),
        Some(_) => return Err("the checks are not written as [[checks]] in this file. Fix: edit them in the text view.".into()),
    };
    let mut places: Vec<Option<isize>> = old.iter().flatten().map(Table::position).collect();
    places.sort();
    let name_of = |t: &Table| t.get("name").and_then(Item::as_str).map(str::to_string);
    // By name first, then a renamed check takes the table at its own index.
    let mut matched: Vec<Option<Table>> = checks
        .iter()
        .map(|c| old.iter_mut().find(|t| t.as_ref().and_then(name_of).as_deref() == Some(&c.name)).and_then(Option::take))
        .collect();
    for (i, slot) in matched.iter_mut().enumerate() {
        if slot.is_none() {
            *slot = old.get_mut(i).and_then(Option::take);
        }
    }
    let mut next = ArrayOfTables::new();
    for (i, (check, slot)) in checks.iter().zip(matched).enumerate() {
        let new = slot.is_none();
        let mut table = slot.unwrap_or_default();
        put(&mut table, "name", Value::from(check.name.as_str()));
        put(&mut table, "command", Value::from(check.command.as_str()));
        if new {
            table.decor_mut().set_prefix("\n");
        }
        // A check beyond the old count follows the last one.
        table.set_position(places.get(i).or(places.last()).copied().flatten());
        next.push(table);
    }
    doc.insert("checks", Item::ArrayOfTables(next));
    Ok(())
}
