//! What Create writes for the Blueprint step when a Template was chosen.

use super::new_factory::FactoryDraft;
use super::Factories;
use crate::EngineError;

pub(super) struct Material {
    pub blueprint: String,
    /// Each skill: its name and its files by path in the skill's folder, `SKILL.md` first.
    pub skills: Vec<(String, Vec<(String, String)>)>,
}

impl Factories {
    pub(super) fn material(&self, draft: &FactoryDraft) -> Result<Material, EngineError> {
        let t = crate::templates::ALL
            .iter()
            .find(|t| Some(t.id) == draft.template.as_deref())
            .ok_or_else(|| EngineError::Invalid("there is no template chosen. Fix: pick one from the list.".into()))?;
        Ok(Material {
            blueprint: t.text.to_string(),
            skills: t.skills.iter().map(|s| (s.name.to_string(), s.files.iter().map(|(f, x)| (f.to_string(), x.to_string())).collect())).collect(),
        })
    }
}
