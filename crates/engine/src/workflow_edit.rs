//! Changing one setting of one phase in `workflow.toml` text, so the editor and the text view
//! share one file. Only the lines concerned are rewritten: comments and the rest stay.

use crate::workflow::{self, StepType, WorkflowFile};
use crate::{PhaseChange, PhaseEdit, PhaseField, ShapeChange, ShapeEdit};

/// What a phase of this Step type uses.
pub fn fields_for(step: StepType) -> &'static [PhaseField] {
    use PhaseField::*;
    match step {
        StepType::Agent => &[Name, Skill, Skills, Goal, DoneWhen, Wait],
        StepType::Checks => &[Name, ReturnTo, Retries],
        StepType::Task => &[Name, Prompt],
        StepType::Wait => &[Name, Prompt, File],
        StepType::Approval => &[Name, Prompt],
        StepType::Deliver => &[Name],
    }
}

fn field_of(change: &PhaseChange) -> PhaseField {
    match change {
        PhaseChange::Name(_) => PhaseField::Name,
        PhaseChange::Skill(_) => PhaseField::Skill,
        PhaseChange::Skills(_) => PhaseField::Skills,
        PhaseChange::Prompt(_) => PhaseField::Prompt,
        PhaseChange::Goal(_) => PhaseField::Goal,
        PhaseChange::DoneWhen(_) => PhaseField::DoneWhen,
        PhaseChange::File(_) => PhaseField::File,
        PhaseChange::Wait(_) => PhaseField::Wait,
        PhaseChange::ReturnTo(_) => PhaseField::ReturnTo,
        PhaseChange::Retries(_) => PhaseField::Retries,
    }
}

const AS_TEXT: &str = "Fix: edit it in the text view.";

pub fn edit(text: &str, e: &PhaseEdit) -> Result<String, String> {
    let file: WorkflowFile = toml::from_str(text)
        .map_err(|_| "the file is not valid TOML, so fields cannot change it. Fix: correct it in the text view first.".to_string())?;
    let wf = file.workflows.get(&e.workflow).ok_or_else(|| format!("there is no workflow \"{}\" in this file.", e.workflow))?;
    if let Some(base) = &wf.base {
        return Err(format!(
            "workflow \"{}\" takes its phases from \"{base}\". Fix: edit \"{base}\", or change this one with an override in the text view.",
            e.workflow
        ));
    }
    let phase = wf.phases.get(e.phase).ok_or_else(|| format!("workflow \"{}\" has no phase {}.", e.workflow, e.phase + 1))?;
    if !fields_for(phase.step).contains(&field_of(&e.change)) {
        return Err(format!("phase \"{}\" does not use that setting: its step type does not.", phase.name));
    }
    let mut doc = Doc::new(text);
    if doc.block(&e.workflow, e.phase).is_none() {
        return Err(format!("cannot find phase {} in the text. {AS_TEXT}", e.phase + 1));
    }
    let route_line = |back: &str, retries: Option<u32>| {
        let tries = retries.map(|r| format!(", retries = {r}")).unwrap_or_default();
        format!("on_fail = {{ back_to = {}{tries} }}", quote(back))
    };
    match &e.change {
        PhaseChange::Name(new) => {
            let new = new.trim();
            let old = phase.name.clone();
            doc.set(&e.workflow, e.phase, "name", Some(format!("name = {}", quote(new))))?;
            for (i, p) in wf.phases.iter().enumerate() {
                if let Some(f) = p.on_fail.as_ref().filter(|f| f.back_to == old) {
                    doc.set(&e.workflow, i, "on_fail", Some(route_line(new, f.retries)))?;
                }
                doc.rename_destination(&e.workflow, i, &old, new);
            }
        }
        PhaseChange::Skill(v) => doc.set(&e.workflow, e.phase, "skill", text_line("skill", v))?,
        PhaseChange::Skills(v) => {
            let names: Vec<String> = v.iter().map(|s| s.trim()).filter(|s| !s.is_empty()).map(quote).collect();
            doc.set(&e.workflow, e.phase, "skills", (!names.is_empty()).then(|| format!("skills = [{}]", names.join(", "))))?
        }
        PhaseChange::Prompt(v) => doc.set(&e.workflow, e.phase, "prompt", text_line("prompt", v))?,
        PhaseChange::Goal(v) => {
            // The goal replaces the older prompt: saving one drops the other.
            doc.set(&e.workflow, e.phase, "prompt", None)?;
            doc.set(&e.workflow, e.phase, "goal", text_line("goal", v))?
        }
        PhaseChange::DoneWhen(v) => doc.set(&e.workflow, e.phase, "done_when", text_line("done_when", v))?,
        PhaseChange::File(v) => doc.set(&e.workflow, e.phase, "file", text_line("file", v))?,
        PhaseChange::Wait(on) => doc.set(&e.workflow, e.phase, "wait", on.then(|| "wait = true".to_string()))?,
        PhaseChange::ReturnTo(back) => {
            let line = back
                .as_deref()
                .filter(|b| !b.is_empty())
                .map(|b| route_line(b, phase.on_fail.as_ref().and_then(|f| f.retries)));
            doc.set(&e.workflow, e.phase, "on_fail", line)?;
        }
        PhaseChange::Retries(n) => {
            let Some(route) = &phase.on_fail else {
                return Err("a retry limit needs a phase to go back to. Fix: pick the return phase first.".into());
            };
            doc.set(&e.workflow, e.phase, "on_fail", Some(route_line(&route.back_to, *n)))?;
        }
    }
    let out = doc.text();
    workflow::read(&out).map(|_| out).map_err(|_| "that change would leave the file unreadable, so it was not made.".to_string())
}

/// Add, remove or move whole phases. Each phase is the lines from its header (and the comment
/// lines right above it) to the next header, sub-tables included, so it travels as one piece.
pub fn reshape(text: &str, e: &ShapeEdit) -> Result<String, String> {
    let file: WorkflowFile = toml::from_str(text)
        .map_err(|_| "the file is not valid TOML, so phases cannot change. Fix: correct it in the text view first.".to_string())?;
    let wf = file.workflows.get(&e.workflow).ok_or_else(|| format!("there is no workflow \"{}\" in this file.", e.workflow))?;
    if let Some(base) = &wf.base {
        return Err(format!(
            "workflow \"{}\" takes its phases from \"{base}\". Fix: edit \"{base}\", or change this one with an override in the text view.",
            e.workflow
        ));
    }
    let count = wf.phases.len();
    let mut doc = Doc::new(text);
    let extents = doc.extents(&e.workflow);
    if extents.len() != count {
        return Err(format!("cannot find every phase in the text. {AS_TEXT}"));
    }
    if extents.windows(2).any(|w| doc.lines[w[0].1..w[1].0].iter().any(|l| !l.trim().is_empty())) {
        return Err(format!("the phases of this workflow are not together in the file. {AS_TEXT}"));
    }
    let mut blocks: Vec<Vec<String>> = extents.iter().map(|&(a, b)| doc.lines[a..b].to_vec()).collect();
    let out_of_range = |n: usize| format!("workflow \"{}\" has no phase {}.", e.workflow, n + 1);
    match &e.change {
        ShapeChange::Add { step, at } => {
            let at = at.unwrap_or_else(|| if wf.phases.last().is_some_and(|p| p.step == StepType::Deliver) { count - 1 } else { count });
            if at > count {
                return Err(format!("workflow \"{}\" has no position {}.", e.workflow, at + 1));
            }
            let taken: Vec<&str> = wf.phases.iter().map(|p| p.name.as_str()).collect();
            let label = match step {
                StepType::Agent => "New agent phase",
                StepType::Checks => "New checks phase",
                StepType::Approval => "New approval phase",
                StepType::Task => "New task phase",
                StepType::Wait => "New wait phase",
                StepType::Deliver => "New delivery phase",
            };
            let name = (1..).map(|n| if n == 1 { label.to_string() } else { format!("{label} {n}") }).find(|n| !taken.contains(&n.as_str())).unwrap();
            let step_name = toml::Value::try_from(step).map(|v| v.as_str().unwrap_or("agent").to_string()).unwrap_or_default();
            let mut block = vec![format!("[[workflows.{}.phases]]", key(&e.workflow)), format!("name = {}", quote(&name)), format!("step = {}", quote(&step_name))];
            match step {
                StepType::Checks => block.push("project_checks = true".into()),
                StepType::Deliver => block.push("pull_request = true".into()),
                _ => {}
            }
            if count == 0 {
                let mut lines = doc.lines.clone();
                if lines.last().is_some_and(|l| !l.trim().is_empty()) {
                    lines.push(String::new());
                }
                lines.extend(block);
                doc.lines = lines;
                return check(doc.text());
            }
            blocks.insert(at, block);
        }
        ShapeChange::Remove { phase } => {
            if *phase >= count {
                return Err(out_of_range(*phase));
            }
            blocks.remove(*phase);
        }
        ShapeChange::Move { from, to } => {
            if *from >= count {
                return Err(out_of_range(*from));
            }
            if *to >= count {
                return Err(out_of_range(*to));
            }
            let b = blocks.remove(*from);
            blocks.insert(*to, b);
        }
    }
    let (first, last) = (extents[0].0, extents[count - 1].1);
    let mut lines: Vec<String> = doc.lines[..first].to_vec();
    for (i, b) in blocks.into_iter().enumerate() {
        if i > 0 {
            lines.push(String::new());
        }
        lines.extend(b);
    }
    let rest = &doc.lines[last..];
    if !rest.is_empty() && !rest[0].trim().is_empty() {
        lines.push(String::new());
    }
    lines.extend(rest.iter().cloned());
    doc.lines = lines;
    check(doc.text())
}

fn check(out: String) -> Result<String, String> {
    workflow::read(&out).map(|_| out).map_err(|_| "that change would leave the file unreadable, so it was not made.".to_string())
}

fn key(workflow: &str) -> String {
    if workflow.chars().all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-') { workflow.to_string() } else { quote(workflow) }
}

fn text_line(key: &str, v: &Option<String>) -> Option<String> {
    v.as_deref().map(str::trim).filter(|s| !s.is_empty()).map(|s| format!("{key} = {}", quote(s)))
}

fn quote(s: &str) -> String {
    toml::Value::String(s.to_string()).to_string()
}

struct Doc {
    lines: Vec<String>,
    trailing_newline: bool,
}

impl Doc {
    fn new(text: &str) -> Self {
        Doc { lines: text.lines().map(str::to_string).collect(), trailing_newline: text.ends_with('\n') }
    }

    fn text(&self) -> String {
        let mut s = self.lines.join("\n");
        if self.trailing_newline {
            s.push('\n');
        }
        s
    }

    /// For each line: whether it starts a statement (not inside a multi-line string).
    fn starts(&self) -> Vec<bool> {
        let mut open: Option<&str> = None;
        self.lines
            .iter()
            .map(|l| {
                let starts = open.is_none();
                for delim in ["\"\"\"", "'''"] {
                    let odd = l.matches(delim).count() % 2 == 1;
                    match open {
                        Some(d) if d == delim && odd => open = None,
                        None if odd && !l.trim_start().starts_with('#') => open = Some(delim),
                        _ => {}
                    }
                }
                starts
            })
            .collect()
    }

    /// The line range of every phase of a workflow: from its header (and the comment lines right
    /// above) to the next header that is not a sub-table of it, trailing blank lines left out.
    fn extents(&self, workflow: &str) -> Vec<(usize, usize)> {
        let starts = self.starts();
        let is_sub = |t: &str| t.starts_with("[workflows.") && t.contains(".phases.") && !t.starts_with("[[");
        // Every header that ends the phase before it, with where its own comments begin.
        let mut cuts: Vec<(usize, usize, bool)> = vec![];
        for i in 0..self.lines.len() {
            let t = self.lines[i].trim();
            if !starts[i] || !t.starts_with('[') || is_sub(t) {
                continue;
            }
            let mut a = i;
            while a > 0 && self.lines[a - 1].trim_start().starts_with('#') {
                a -= 1;
            }
            cuts.push((i, a, is_phase_header(t, workflow)));
        }
        let mut out = vec![];
        for (n, &(header, from, mine)) in cuts.iter().enumerate() {
            if !mine {
                continue;
            }
            let mut end = cuts.get(n + 1).map_or(self.lines.len(), |c| c.1.max(header + 1));
            while end > header + 1 && self.lines[end - 1].trim().is_empty() {
                end -= 1;
            }
            out.push((from.max(out.last().map_or(0, |&(_, e): &(usize, usize)| e)), end));
        }
        out
    }

    /// The line range (header included, end excluded) of the `index`th phase of a workflow.
    fn block(&self, workflow: &str, index: usize) -> Option<(usize, usize)> {
        let starts = self.starts();
        let mut seen = 0;
        let mut found = None;
        for (i, l) in self.lines.iter().enumerate() {
            if !starts[i] {
                continue;
            }
            let t = l.trim();
            if let Some(start) = found {
                if t.starts_with('[') {
                    return Some((start, i));
                }
            } else if is_phase_header(t, workflow) {
                if seen == index {
                    found = Some(i);
                }
                seen += 1;
            }
        }
        found.map(|s| (s, self.lines.len()))
    }

    /// Point the phase's `paths`, `approved` and `changes` that name `old` at `new`. Edited in
    /// place, so a list written over several lines keeps its shape.
    fn rename_destination(&mut self, workflow: &str, index: usize, old: &str, new: &str) {
        let Some((start, end)) = self.block(workflow, index) else { return };
        let starts = self.starts();
        for i in start + 1..end {
            if !starts[i] {
                continue;
            }
            for key in ["to", "approved", "changes"] {
                for (space, mark) in [(" ", '"'), ("", '"'), (" ", '\''), ("", '\'')] {
                    let from = format!("{key}{space}={space}{mark}{old}{mark}");
                    let to = format!("{key}{space}={space}{}", quote(new));
                    self.lines[i] = self.lines[i].replace(&from, &to);
                }
            }
        }
    }

    /// Replace, add or (with `None`) remove one `key = value` setting of a phase.
    fn set(&mut self, workflow: &str, index: usize, key: &str, line: Option<String>) -> Result<(), String> {
        let (start, end) = self.block(workflow, index).ok_or("cannot find the phase in the text.")?;
        let starts = self.starts();
        let mut hit = None;
        for i in start + 1..end {
            let l = &self.lines[i];
            if starts[i] && l.contains('=') && l.split('=').next().is_some_and(|k| k.trim() == key) {
                // The statement runs to the line before the next one that starts a statement,
                // plus the line that closes a multi-line string.
                let mut last = i;
                while last + 1 < end && !starts[last + 1] {
                    last += 1;
                }
                hit = Some((i, last));
                break;
            }
        }
        if hit.is_none() && key == "on_fail" && line.is_some() {
            let sub = self.lines[start + 1..end].iter().any(|l| l.trim().starts_with("[workflows."));
            if sub {
                return Err(format!("this phase's on_fail is written as its own table. {AS_TEXT}"));
            }
        }
        match (hit, line) {
            (Some((a, b)), Some(new)) => {
                let tail = if a == b { self.lines[a].find(" #").map(|n| self.lines[a][n..].to_string()).unwrap_or_default() } else { String::new() };
                self.lines.splice(a..=b, [format!("{new}{tail}")]);
            }
            (Some((a, b)), None) => {
                self.lines.drain(a..=b);
            }
            (None, Some(new)) => {
                let mut at = end;
                while at > start + 1 && self.lines[at - 1].trim().is_empty() {
                    at -= 1;
                }
                self.lines.insert(at, new);
            }
            (None, None) => {}
        }
        Ok(())
    }
}

fn is_phase_header(trimmed: &str, workflow: &str) -> bool {
    let Some(rest) = trimmed.strip_prefix("[[workflows.").and_then(|r| r.split('#').next()) else { return false };
    let Some(key) = rest.trim_end().strip_suffix(".phases]]") else { return false };
    key.trim_matches(|c| c == '"' || c == '\'') == workflow
}
