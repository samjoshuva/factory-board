//! The bundle a Blueprint is shared as: one text file a person can read top to bottom before
//! trusting it. It holds the Blueprint file, the skills its phases name (with their supporting
//! files) and its Orchestrator instructions. Layout:
//!
//! ```text
//! # factory-board blueprint bundle 1
//! === file: blueprint.toml ===
//! ...the Blueprint file...
//! === file: skills/<name>/SKILL.md ===
//! ...
//! === file: skills/<name>/<other file> ===
//! === file: instructions.md ===
//! === file: factory.toml ===
//! ```
//!
//! `factory.toml` is optional: a Bundle that carries a whole Factory holds the Factory's name,
//! description, Codebases (each with the repo it came from and what it owns) and Source. A
//! Bundle without it is a Blueprint, as before. Folders are not shared: they are this machine's.
//!
//! A line starting `=== file: ` begins the next file; everything up to the next such line is
//! that file's text. A plain Blueprint file (no header line) is the older way of sharing and is
//! still read as a bundle of one file.

use std::collections::BTreeMap;

pub const HEADER: &str = "# factory-board blueprint bundle 1";
const MARK: &str = "=== file: ";
const MARK_END: &str = " ===";

/// The first line of a bundle shared when a Blueprint was called a Workflow.
const OLD_HEADER: &str = "# factory-board workflow bundle 1";

/// A skill as the bundle holds it: its `SKILL.md` and supporting files by name.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct BundleSkill {
    pub skill_md: Option<String>,
    pub files: BTreeMap<String, String>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Bundle {
    pub blueprint: String,
    pub skills: BTreeMap<String, BundleSkill>,
    pub instructions: Option<String>,
    /// The Factory section (`factory.toml`), as text. Read with [`parse_factory`].
    pub factory: Option<String>,
}

/// One Codebase as a Bundle shares it: no folder, because a folder belongs to one machine.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub struct BundleCodebase {
    pub name: String,
    /// `owner/name` on GitHub, when it has one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub repo: Option<String>,
    /// One sentence on what it owns.
    #[serde(default)]
    pub owns: String,
}

/// The Factory section of a Bundle.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub struct BundleFactory {
    pub name: String,
    #[serde(default)]
    pub description: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub source: Option<crate::SourceChoice>,
    #[serde(default, rename = "codebase")]
    pub codebases: Vec<BundleCodebase>,
}

/// Read the Factory section's text, saying what is wrong in plain words.
pub fn parse_factory(text: &str) -> Result<BundleFactory, String> {
    let f: BundleFactory = toml::from_str(text).map_err(|e| {
        format!(
            "the bundle's factory.toml cannot be read: {}. Fix: ask whoever shared it for a fresh export.",
            e.message().trim_end_matches('.')
        )
    })?;
    let mut seen = std::collections::BTreeSet::new();
    for c in &f.codebases {
        if c.name.trim().is_empty() || !seen.insert(c.name.trim().to_string()) {
            return Err("the bundle's factory.toml lists a Codebase with no name, or two with the same name. Fix: ask whoever shared it for a fresh export.".into());
        }
    }
    Ok(f)
}

pub fn render_factory(f: &BundleFactory) -> Result<String, String> {
    toml::to_string_pretty(f).map_err(|e| format!("the Factory section could not be written: {e}"))
}

fn simple(name: &str) -> bool {
    !name.is_empty() && name != "." && name != ".." && !name.contains(['/', '\\', '\0']) && !name.starts_with('.')
}

/// Whether the text is a bundle (it starts with the header), as opposed to a plain Blueprint file.
pub fn is_bundle(text: &str) -> bool {
    let text = text.trim_start_matches('\u{feff}').trim_start();
    text.starts_with(HEADER) || text.starts_with(OLD_HEADER)
}

/// The files of a bundle, or why it cannot be read. A plain Blueprint file is a bundle of itself.
pub fn parse(text: &str) -> Result<Bundle, Vec<String>> {
    if !is_bundle(text) {
        return Ok(Bundle { blueprint: crate::old_names::upgrade(text), ..Bundle::default() });
    }
    let mut files: Vec<(String, String)> = vec![];
    for line in text.lines() {
        if let Some(path) = line.strip_prefix(MARK).and_then(|r| r.strip_suffix(MARK_END)) {
            files.push((path.trim().to_string(), String::new()));
        } else if let Some((_, body)) = files.last_mut() {
            body.push_str(line);
            body.push('\n');
        }
    }
    let mut out = Bundle::default();
    let mut have_blueprint = false;
    let mut problems = vec![];
    let mut seen = std::collections::BTreeSet::new();
    for (path, body) in files {
        if !seen.insert(path.clone()) {
            problems.push(format!("the bundle holds \"{path}\" twice. Fix: ask whoever shared it for a fresh export."));
            continue;
        }
        let parts: Vec<&str> = path.split('/').collect();
        match parts.as_slice() {
            ["blueprint.toml" | "workflow.toml"] => {
                out.blueprint = crate::old_names::upgrade(&body);
                have_blueprint = true;
            }
            ["instructions.md"] => out.instructions = Some(body),
            ["factory.toml"] => match parse_factory(&body) {
                Ok(_) => out.factory = Some(body),
                Err(p) => problems.push(p),
            },
            ["skills", name, file] if crate::skills::valid_name(name) && simple(file) => {
                let skill = out.skills.entry((*name).to_string()).or_default();
                if *file == "SKILL.md" {
                    skill.skill_md = Some(body);
                } else {
                    skill.files.insert((*file).to_string(), body);
                }
            }
            _ => problems.push(format!(
                "the bundle holds a file \"{path}\" it may not. Fix: a bundle holds blueprint.toml, instructions.md, factory.toml and skills/<name>/<file>; ask whoever shared it for a fresh export."
            )),
        }
    }
    if !have_blueprint {
        problems.push("the bundle has no blueprint.toml. Fix: ask whoever shared it for a fresh export.".to_string());
    }
    for (name, s) in &out.skills {
        if s.skill_md.is_none() {
            problems.push(format!("the skill \"{name}\" in the bundle has no SKILL.md. Fix: ask whoever shared it for a fresh export."));
        }
    }
    if problems.is_empty() {
        Ok(out)
    } else {
        Err(problems)
    }
}

/// The bundle as text. Refused when a file holds a line that would be read as the start of another.
pub fn write(bundle: &Bundle) -> Result<String, String> {
    let mut out = format!(
        "{HEADER}\n# Read every file below before you import it: the skills and instructions steer an agent.\n# Importing adds nothing until you accept it, and no command runs until you approve it.\n"
    );
    let mut add = |path: String, body: &str| -> Result<(), String> {
        if body.lines().any(|l| l.starts_with(MARK)) {
            return Err(format!("\"{path}\" holds a line starting \"{}\", which a bundle uses to mark a file. Fix: remove that line.", MARK.trim_end()));
        }
        out.push_str(&format!("{MARK}{path}{MARK_END}\n{}", body));
        if !body.ends_with('\n') {
            out.push('\n');
        }
        Ok(())
    };
    add("blueprint.toml".into(), &bundle.blueprint)?;
    for (name, s) in &bundle.skills {
        if let Some(md) = &s.skill_md {
            add(format!("skills/{name}/SKILL.md"), md)?;
        }
        for (file, body) in &s.files {
            add(format!("skills/{name}/{file}"), body)?;
        }
    }
    if let Some(i) = &bundle.instructions {
        add("instructions.md".into(), i)?;
    }
    if let Some(f) = &bundle.factory {
        add("factory.toml".into(), f)?;
    }
    Ok(out)
}
