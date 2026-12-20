//! Rubrics: what the criteria judge, the reviewer and the Retro look for, read from files in the
//! Project (`.claude/rubrics/judge.md`, `reviewer.md`, `retro.md`) instead of from the code. The
//! app ships each default (`rubrics/*.md`); a Project with no file uses it, and the Software
//! Template writes the defaults into the Project so a person can read and change them.
//!
//! A rubric is prose that steers an agent, so it is a rule file like a skill (ADR 0010): an agent
//! cannot change it, a change a person makes reaches a Card only when the Card moves to the newer
//! version (it is kept with the Card's skills, under `rubrics/<kind>`), and nothing that looks like
//! a credential is accepted. Only what is looked for lives here. What the engine acts on stays in
//! the engine: the answer's format, the read-only guard, and the Retro's evidence rules.

use std::collections::BTreeMap;

use crate::skills::{credential_kind, PinnedSkill, SkillTexts};
use crate::{CardId, Engine};

pub const RUBRICS_DIR: &str = ".claude/rubrics";

/// Which agent a rubric steers.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RubricKind {
    Judge,
    Reviewer,
    Retro,
}

impl RubricKind {
    pub const ALL: [RubricKind; 3] = [RubricKind::Judge, RubricKind::Reviewer, RubricKind::Retro];

    fn name(self) -> &'static str {
        match self {
            RubricKind::Judge => "judge",
            RubricKind::Reviewer => "reviewer",
            RubricKind::Retro => "retro",
        }
    }

    /// Where the Project keeps it.
    pub fn path(self) -> String {
        format!("{RUBRICS_DIR}/{}.md", self.name())
    }

    /// The name a Card's kept version of it goes by, beside its skills. A skill name cannot hold a `/`.
    pub(crate) fn key(self) -> String {
        format!("rubrics/{}", self.name())
    }

    /// The text the app ships.
    pub fn default_text(self) -> &'static str {
        match self {
            RubricKind::Judge => include_str!("rubrics/judge.md"),
            RubricKind::Reviewer => include_str!("rubrics/reviewer.md"),
            RubricKind::Retro => include_str!("rubrics/retro.md"),
        }
    }

    fn who(self) -> &'static str {
        match self {
            RubricKind::Judge => "the criteria judge",
            RubricKind::Reviewer => "the reviewer",
            RubricKind::Retro => "the Retro",
        }
    }

    /// The kind a path in the Project holds, when it is one of the three files.
    pub fn of_path(path: &str) -> Option<RubricKind> {
        let name = path.trim_start_matches("./").strip_prefix(RUBRICS_DIR)?.strip_prefix('/')?.strip_suffix(".md")?;
        Self::ALL.into_iter().find(|k| k.name() == name)
    }
}

/// The labels the judge's answer can hold. The engine acts on exactly these.
const JUDGE_LABELS: [&str; 3] = ["shows", "does_not_show", "cannot_tell"];

/// A rubric, read and checked.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Rubric {
    pub kind: RubricKind,
    /// The model it names; unset, the review model of the Codebase file.
    pub model: Option<String>,
    /// The instructions after the front matter.
    pub body: String,
    /// The reviewer's two levels, as the file names them, and the one that sends work back.
    pub severities: Vec<String>,
    pub send_back: Option<String>,
}

impl Rubric {
    /// The shipped default. It always reads: a test holds it to that.
    pub fn default_for(kind: RubricKind) -> Rubric {
        parse(kind, kind.default_text()).expect("the shipped rubric is valid")
    }

    /// The section of the reviewer's file called `title`, empty when it has none.
    fn section(&self, title: &str) -> &str {
        let mut found: Option<(usize, usize)> = None;
        let mut at = 0;
        for line in self.body.split_inclusive('\n') {
            let end = at + line.len();
            if let Some(heading) = line.trim().strip_prefix("## ") {
                if let Some((start, _)) = found {
                    found = Some((start, at));
                    break;
                }
                if heading.trim().eq_ignore_ascii_case(title) {
                    found = Some((end, self.body.len()));
                }
            }
            at = end;
        }
        found.map(|(from, to)| self.body[from..to].trim()).unwrap_or_default()
    }

    /// What sends work back: given to the builder and to the reviewer alike.
    pub fn sends_back_text(&self) -> &str {
        self.section("Sends the work back")
    }

    /// What is only a note.
    pub fn notes_text(&self) -> &str {
        self.section("Notes")
    }

    /// The level that does not send work back.
    pub fn note_level(&self) -> &str {
        self.severities.iter().find(|s| Some(*s) != self.send_back.as_ref()).map(String::as_str).unwrap_or("note")
    }

    pub fn send_back_level(&self) -> &str {
        self.send_back.as_deref().unwrap_or("finding")
    }
}

/// The front matter lines (`key: value`) and the text after them. Text with none has no keys.
fn front_matter(text: &str) -> (BTreeMap<String, String>, String) {
    let text = text.trim_start_matches('\u{feff}');
    let mut lines = text.lines();
    let mut keys = BTreeMap::new();
    if lines.clone().next().map(str::trim) != Some("---") {
        return (keys, text.trim().to_string());
    }
    lines.next();
    let mut closed = false;
    let mut body = vec![];
    for line in lines {
        if !closed {
            if line.trim() == "---" {
                closed = true;
            } else if let Some((k, v)) = line.split_once(':') {
                keys.insert(k.trim().to_ascii_lowercase(), v.trim().to_string());
            }
            continue;
        }
        body.push(line);
    }
    (keys, body.join("\n").trim().to_string())
}

fn words(list: &str) -> Vec<String> {
    list.split(',').map(|w| w.trim().to_string()).filter(|w| !w.is_empty()).collect()
}

/// Read and check a rubric. A refusal names what the board cannot act on and the fix, and never
/// repeats text it found.
pub fn parse(kind: RubricKind, text: &str) -> Result<Rubric, String> {
    let path = kind.path();
    let who = kind.who();
    if text.lines().any(|l| credential_kind(l).is_some()) {
        return Err(format!("{path} looks like it holds a credential. Fix: keep passwords and keys out of the rubric."));
    }
    let (keys, body) = front_matter(text);
    if body.is_empty() {
        return Err(format!("{path} says nothing for {who} to look for. Fix: write what it should look for after the front matter."));
    }
    let known: &[&str] = match kind {
        RubricKind::Judge => &["model", "labels"],
        RubricKind::Reviewer => &["model", "severities", "send_back"],
        RubricKind::Retro => &["model"],
    };
    if let Some(unknown) = keys.keys().find(|k| !known.contains(&k.as_str())) {
        return Err(format!("{path} has a setting \"{unknown}\" that {who} does not read. Fix: use only {}.", known.join(", ")));
    }
    let model = keys.get("model").cloned().filter(|m| !m.is_empty());
    let mut rubric = Rubric { kind, model, body, severities: vec![], send_back: None };
    match kind {
        RubricKind::Judge => {
            let labels = words(keys.get("labels").map(String::as_str).unwrap_or_default());
            let missing: Vec<&str> = JUDGE_LABELS.into_iter().filter(|l| !labels.iter().any(|x| x == l)).collect();
            let strange: Vec<&String> = labels.iter().filter(|l| !JUDGE_LABELS.contains(&l.as_str())).collect();
            if !missing.is_empty() || !strange.is_empty() {
                let said = if strange.is_empty() { String::new() } else { format!(" It lists {}, which the board cannot act on.", strange.iter().map(|s| format!("\"{s}\"")).collect::<Vec<_>>().join(", ")) };
                return Err(format!("{path} must declare the labels shows, does_not_show and cannot_tell.{said} Fix: write labels: shows, does_not_show, cannot_tell in the front matter."));
            }
        }
        RubricKind::Reviewer => {
            let levels = words(keys.get("severities").map(String::as_str).unwrap_or_default());
            let back = keys.get("send_back").cloned().unwrap_or_default();
            let distinct = levels.len() == 2 && levels[0] != levels[1];
            if !distinct || !levels.contains(&back) {
                return Err(format!(
                    "{path} must name two severity levels and say which one sends work back. The board acts on one level that sends the work back and one that only adds a note. Fix: write severities: finding, note and send_back: finding in the front matter."
                ));
            }
            if rubric.section("Sends the work back").is_empty() {
                return Err(format!("{path} does not say what sends the work back. Fix: add a \"## Sends the work back\" section."));
            }
            rubric.severities = levels;
            rubric.send_back = Some(back);
        }
        RubricKind::Retro => {}
    }
    Ok(rubric)
}

/// What is wrong with a rubric file a setup would write, for the draft to show.
pub(crate) fn problems_of(path: &str, text: &str) -> Vec<String> {
    match RubricKind::of_path(path) {
        Some(kind) => parse(kind, text).err().into_iter().collect(),
        None => vec![format!("a setup may not write \"{path}\". Fix: the rubrics are judge.md, reviewer.md and retro.md in {RUBRICS_DIR}.")],
    }
}

impl Engine {
    /// The text of each rubric the Project has, as a Card keeps it with its skills. A rubric the
    /// Project does not have is left out: the Card then follows the shipped default.
    pub(crate) fn current_rubric_texts(&self, repo: &str) -> SkillTexts {
        RubricKind::ALL
            .into_iter()
            .filter_map(|k| {
                let content = self.ports.repo.read(repo, &k.path()).ok().flatten()?;
                Some((k.key(), PinnedSkill { content, files: vec![] }))
            })
            .collect()
    }

    /// The rubric a run of `card` follows: the text its Blueprint version kept when it started, so
    /// editing the file changes nothing for it; the Project's file now for a Card that has not
    /// started or whose board kept none; else the shipped default. A file the board cannot act on
    /// is refused, with the fix.
    pub(crate) fn rubric_for(&self, kind: RubricKind, card: Option<CardId>, repo: &str) -> Result<Rubric, String> {
        let kept = card
            .and_then(|c| self.state.placements.get(&c))
            .filter(|p| p.pinned.is_some() && p.skills_read)
            .map(|p| p.pinned_skills.get(&kind.key()).map(|s| s.content.clone()));
        let text = match kept {
            Some(text) => text,
            None => self.ports.repo.read(repo, &kind.path()).ok().flatten(),
        };
        match text {
            Some(text) => parse(kind, &text),
            None => Ok(Rubric::default_for(kind)),
        }
    }
}
