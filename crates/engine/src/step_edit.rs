//! The skills one step of a Blueprint names, changed for a Retro: everything else in the file,
//! comments included, stays as written.

use toml_edit::{Array, DocumentMut, Item};

/// The Blueprint file with `skills` as what the step names; none takes the line out.
pub(crate) fn set_skills(text: &str, blueprint: &str, step: &str, skills: &[String]) -> Option<String> {
    let mut doc: DocumentMut = text.parse().ok()?;
    let steps = doc.get_mut("blueprints")?.get_mut(blueprint)?.get_mut("steps")?.as_array_of_tables_mut()?;
    let table = steps.iter_mut().find(|t| t.get("name").and_then(Item::as_str).is_some_and(|n| n.trim() == step))?;
    if skills.is_empty() {
        table.remove("skills");
    } else {
        table["skills"] = Item::Value(skills.iter().map(String::as_str).collect::<Array>().into());
    }
    Some(doc.to_string())
}
