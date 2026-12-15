//! The bundle a Workflow is shared as: one text file a person can read top to bottom before
//! trusting it. It holds the Workflow file, the skills its phases name (with their supporting
//! files) and its Orchestrator instructions. Layout:
//!
//! ```text
//! # factory-board workflow bundle 1
//! === file: workflow.toml ===
//! ...the Workflow file...
//! === file: skills/<name>/SKILL.md ===
//! ...
//! === file: skills/<name>/<other file> ===
//! === file: instructions.md ===
//! ```
//!
//! A line starting `=== file: ` begins the next file; everything up to the next such line is
//! that file's text. A plain Workflow file (no header line) is the older way of sharing and is
//! still read as a bundle of one file.

use std::collections::BTreeMap;

pub const HEADER: &str = "# factory-board workflow bundle 1";
const MARK: &str = "=== file: ";
const MARK_END: &str = " ===";

/// A skill as the bundle holds it: its `SKILL.md` and supporting files by name.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct BundleSkill {
    pub skill_md: Option<String>,
    pub files: BTreeMap<String, String>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Bundle {
    pub workflow: String,
    pub skills: BTreeMap<String, BundleSkill>,
    pub instructions: Option<String>,
}

fn simple(name: &str) -> bool {
    !name.is_empty() && name != "." && name != ".." && !name.contains(['/', '\\', '\0']) && !name.starts_with('.')
}

/// Whether the text is a bundle (it starts with the header), as opposed to a plain Workflow file.
pub fn is_bundle(text: &str) -> bool {
    text.trim_start_matches('\u{feff}').trim_start().starts_with(HEADER)
}

/// The files of a bundle, or why it cannot be read. A plain Workflow file is a bundle of itself.
pub fn parse(text: &str) -> Result<Bundle, Vec<String>> {
    if !is_bundle(text) {
        return Ok(Bundle { workflow: text.to_string(), ..Bundle::default() });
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
    let mut have_workflow = false;
    let mut problems = vec![];
    let mut seen = std::collections::BTreeSet::new();
    for (path, body) in files {
        if !seen.insert(path.clone()) {
            problems.push(format!("the bundle holds \"{path}\" twice. Fix: ask whoever shared it for a fresh export."));
            continue;
        }
        let parts: Vec<&str> = path.split('/').collect();
        match parts.as_slice() {
            ["workflow.toml"] => {
                out.workflow = body;
                have_workflow = true;
            }
            ["instructions.md"] => out.instructions = Some(body),
            ["skills", name, file] if crate::skills::valid_name(name) && simple(file) => {
                let skill = out.skills.entry((*name).to_string()).or_default();
                if *file == "SKILL.md" {
                    skill.skill_md = Some(body);
                } else {
                    skill.files.insert((*file).to_string(), body);
                }
            }
            _ => problems.push(format!(
                "the bundle holds a file \"{path}\" it may not. Fix: a bundle holds workflow.toml, instructions.md and skills/<name>/<file>; ask whoever shared it for a fresh export."
            )),
        }
    }
    if !have_workflow {
        problems.push("the bundle has no workflow.toml. Fix: ask whoever shared it for a fresh export.".to_string());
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
    add("workflow.toml".into(), &bundle.workflow)?;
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
    Ok(out)
}
