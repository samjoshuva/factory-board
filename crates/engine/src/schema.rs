//! JSON Schemas for the three files people edit by hand, and the rule for `x-` keys.
//!
//! The schemas are generated from the engine's own types, so they cannot drift from what the
//! engine reads; `tests/file_schemas.rs` also checks the copies in `schemas/` are current.
//! Every other unknown key is still refused. A key starting `x-` is for a setting a later
//! runtime adds: the engine leaves it out before reading, and the schemas allow it.

use std::borrow::Cow;

use serde_json::{json, Value};

/// The Blueprints file, `blueprint.toml`.
pub fn blueprint_schema() -> Value {
    finish(schemars::schema_for!(crate::blueprint::BlueprintFile), "blueprint.toml", "How a Project's work moves: its Blueprints and their phases.")
}

/// The Codebase file, `project.toml` (`factory.toml` in older Codebases).
pub fn project_schema() -> Value {
    finish(schemars::schema_for!(crate::config::ProjectConfig), "project.toml", "How the board builds, proves and ships one Codebase.")
}

/// The Factory file, `.factory/factory.toml`.
pub fn factory_schema() -> Value {
    finish(schemars::schema_for!(crate::factory_file::FactoryFile), ".factory/factory.toml", "One Factory: its Codebases, Source and Orchestrator permissions.")
}

fn finish(schema: schemars::Schema, file: &str, about: &str) -> Value {
    let mut value = serde_json::to_value(schema).expect("a schema is JSON");
    allow_extensions(&mut value);
    if let Value::Object(map) = &mut value {
        map.insert("title".into(), json!(file));
        map.insert("description".into(), json!(about));
    }
    value
}

/// Where an object refuses unknown keys, let `x-` keys through.
fn allow_extensions(value: &mut Value) {
    match value {
        Value::Object(map) => {
            if map.get("additionalProperties") == Some(&Value::Bool(false)) {
                map.insert("patternProperties".into(), json!({ "^x-": {} }));
            }
            map.values_mut().for_each(allow_extensions);
        }
        Value::Array(items) => items.iter_mut().for_each(allow_extensions),
        _ => {}
    }
}

/// The text without its `x-` keys, for reading. Text with none comes back as it is, so errors
/// keep their line numbers; text that is not TOML also comes back as it is, for the usual error.
pub(crate) fn without_extensions(text: &str) -> Cow<'_, str> {
    if !text.contains("x-") {
        return Cow::Borrowed(text);
    }
    let Ok(mut table) = text.parse::<toml::Table>() else { return Cow::Borrowed(text) };
    if !strip(&mut table) {
        return Cow::Borrowed(text);
    }
    match toml::to_string(&table) {
        Ok(out) => Cow::Owned(out),
        Err(_) => Cow::Borrowed(text),
    }
}

/// Remove `x-` keys at every depth; whether any was found.
fn strip(table: &mut toml::Table) -> bool {
    let before = table.len();
    table.retain(|key, _| !key.starts_with("x-"));
    let mut found = table.len() != before;
    for (_, value) in table.iter_mut() {
        found |= strip_value(value);
    }
    found
}

fn strip_value(value: &mut toml::Value) -> bool {
    match value {
        toml::Value::Table(t) => strip(t),
        toml::Value::Array(items) => items.iter_mut().fold(false, |found, v| strip_value(v) | found),
        _ => false,
    }
}
