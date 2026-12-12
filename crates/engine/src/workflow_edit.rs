//! Changing one setting of one phase in `workflow.toml` text, so the editor and the text view
//! share one file. Only the lines concerned are rewritten: comments and the rest stay.

use std::ops::Range;

use toml_edit::{Array, Document, Item, Table, TableLike};

use crate::workflow::{self, PhasePath, PhaseQuestion, StepType, WorkflowFile};
use crate::{PhaseChange, PhaseEdit, PhaseField, ShapeChange, ShapeEdit};

/// What a phase of this Step type uses.
pub fn fields_for(step: StepType) -> &'static [PhaseField] {
    use PhaseField::*;
    match step {
        StepType::Agent => &[Name, Skill, Skills, Goal, DoneWhen, Wait, Paths, Question],
        StepType::Checks => &[Name, Review, ReturnTo, Retries, Paths, Question],
        StepType::Task => &[Name, Prompt, Paths],
        StepType::Wait => &[Name, Prompt, File, Paths],
        StepType::Approval => &[Name, Prompt, Approved, Changes],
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
        PhaseChange::Paths(_) => PhaseField::Paths,
        PhaseChange::Approved(_) => PhaseField::Approved,
        PhaseChange::Changes(_) => PhaseField::Changes,
        PhaseChange::Question(_) => PhaseField::Question,
        PhaseChange::Review(_) => PhaseField::Review,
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
            doc.rename_phase(&file, &e.workflow, &old, new)?;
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
        PhaseChange::Review(on) => doc.set(&e.workflow, e.phase, "review", on.then(|| "review = true".to_string()))?,
        PhaseChange::ReturnTo(back) => {
            let line = back
                .as_deref()
                .filter(|b| !b.is_empty())
                .map(|b| route_line(b, phase.on_fail.as_ref().and_then(|f| f.retries)));
            doc.set(&e.workflow, e.phase, "on_fail", line)?;
        }
        PhaseChange::Paths(paths) => doc.set_paths(&e.workflow, e.phase, paths)?,
        PhaseChange::Approved(to) => doc.set(&e.workflow, e.phase, "approved", text_line("approved", to))?,
        PhaseChange::Changes(to) => doc.set(&e.workflow, e.phase, "changes", text_line("changes", to))?,
        PhaseChange::Question(q) => doc.set_question(&e.workflow, e.phase, q.as_ref())?,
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

/// One destination of a `paths` list, with the comments that go with it.
#[derive(Clone)]
struct Entry {
    /// The `{ ... }` as written.
    text: String,
    /// Comment lines above it.
    above: Vec<String>,
    /// The comment on its own line.
    after: Option<String>,
    to: Option<String>,
    when: Option<String>,
}

impl Entry {
    fn new(text: String) -> Self {
        Entry { text, above: vec![], after: None, to: None, when: None }
    }
}

struct Entries {
    /// The comment on the line that opens the list.
    head: Option<String>,
    entries: Vec<Entry>,
    /// Comments after the last destination.
    tail: Vec<String>,
}

/// The destinations of the array at `span`, with each comment given to the entry it is beside.
fn entries_of(text: &str, array: &Array, span: &Range<usize>) -> Entries {
    let mut entries: Vec<Entry> = vec![];
    let mut from = span.start + 1;
    let head = text[from..].lines().next().map(str::trim).filter(|l| l.starts_with('#')).map(str::to_string);
    if head.is_some() {
        from += text[from..].find('\n').unwrap_or_default();
    }
    let spans: Vec<_> = array.iter().filter_map(|v| Some((v.span()?, v.as_inline_table()))).collect();
    let comments = |gap: &str, entries: &mut Vec<Entry>| -> Vec<String> {
        let mut above = vec![];
        for (n, line) in gap.lines().enumerate() {
            let Some(at) = line.find('#') else { continue };
            let comment = line[at..].trim_end().to_string();
            match entries.last_mut() {
                Some(last) if n == 0 => last.after = Some(comment),
                _ => above.push(comment),
            }
        }
        above
    };
    for (at, table) in spans {
        let above = comments(&text[from..at.start], &mut entries);
        let word = |k: &str| table.and_then(|t| t.get(k)).and_then(|v| v.as_str()).map(str::to_string);
        entries.push(Entry { text: text[at.clone()].to_string(), above, after: None, to: word("to"), when: word("when") });
        from = at.end;
    }
    let tail = comments(&text[from..span.end - 1], &mut entries);
    Entries { head, entries, tail }
}

fn entry_text(p: &PhasePath) -> String {
    let when = p.when.as_deref().map(str::trim).filter(|w| !w.is_empty());
    let when = when.map(|w| format!(", when = {}", quote(w))).unwrap_or_default();
    format!("{{ to = {}{when} }}", quote(&p.to))
}

/// A `paths` value: on one line when it was on one line or holds one destination and no comment,
/// else one destination a line.
fn list_text(head: Option<&str>, entries: &[Entry], tail: &[String], one_line: bool) -> String {
    let bare = head.is_none() && tail.is_empty() && entries.iter().all(|e| e.above.is_empty() && e.after.is_none());
    if bare && (one_line || entries.len() == 1) {
        let all: Vec<&str> = entries.iter().map(|e| e.text.as_str()).collect();
        return format!("[{}]", all.join(", "));
    }
    let mut out = head.map_or_else(|| "[\n".to_string(), |c| format!("[ {c}\n"));
    for e in entries {
        for c in &e.above {
            out.push_str(&format!("  {c}\n"));
        }
        let after = e.after.as_ref().map(|c| format!(" {c}")).unwrap_or_default();
        out.push_str(&format!("  {},{after}\n", e.text));
    }
    for c in tail {
        out.push_str(&format!("  {c}\n"));
    }
    out.push(']');
    out
}

/// Whether the Workflow `name` takes its phases from `base`, directly or through others.
fn based_on(file: &WorkflowFile, name: &str, base: &str) -> bool {
    let mut at = name;
    for _ in 0..file.workflows.len() {
        match file.workflows.get(at).and_then(|w| w.base.as_deref()) {
            Some(b) if b == base => return true,
            Some(b) => at = b,
            None => return false,
        }
    }
    false
}

fn phase_table<'a>(file: &'a Document<&str>, workflow: &str, index: usize) -> Option<&'a Table> {
    file.get("workflows")?.get(workflow)?.get("phases")?.as_array_of_tables()?.get(index)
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

    /// Point everything that leads to the phase `old` at `new`: the `inbox`, and the `paths`,
    /// `approved`, `changes` and `on_fail` of this Workflow's phases, and the inbox and overrides
    /// of the Workflows based on it. Only the names themselves are rewritten, however the file writes them.
    fn rename_phase(&mut self, read: &WorkflowFile, workflow: &str, old: &str, new: &str) -> Result<(), String> {
        let text = self.text();
        let file = Document::parse(text.as_str()).map_err(|_| format!("cannot read the file. {AS_TEXT}"))?;
        let Some(all) = file.get("workflows").and_then(Item::as_table_like) else { return Ok(()) };
        let mut found: Vec<(Range<usize>, String)> = vec![];
        let value = |item: Option<&Item>, found: &mut Vec<(Range<usize>, String)>| {
            if let Some(span) = item.filter(|i| i.as_str() == Some(old)).and_then(Item::span) {
                found.push((span, quote(new)));
            }
        };
        // A list of destinations, a phase's `paths` or a Workflow's `inbox`, however it is written.
        let list = |item: Option<&Item>, found: &mut Vec<(Range<usize>, String)>| {
            match item {
                Some(Item::ArrayOfTables(paths)) => paths.iter().for_each(|p| value(p.get("to"), found)),
                Some(item) => {
                    for p in item.as_array().into_iter().flatten().filter_map(|v| v.as_inline_table()) {
                        if let Some(span) = p.get("to").filter(|v| v.as_str() == Some(old)).and_then(|v| v.span()) {
                            found.push((span, quote(new)));
                        }
                    }
                }
                None => {}
            }
        };
        let phase = |table: &dyn TableLike, found: &mut Vec<(Range<usize>, String)>| {
            value(table.get("approved"), found);
            value(table.get("changes"), found);
            value(table.get("on_fail").and_then(Item::as_table_like).and_then(|t| t.get("back_to")), found);
            list(table.get("paths"), found);
        };
        if let Some(phases) = all.get(workflow).and_then(|w| w.get("phases")).and_then(Item::as_array_of_tables) {
            phases.iter().for_each(|p| phase(p, &mut found));
        }
        list(all.get(workflow).and_then(|w| w.get("inbox")), &mut found);
        for name in read.workflows.keys().filter(|name| based_on(read, name, workflow)) {
            list(all.get(name).and_then(|w| w.get("inbox")), &mut found);
            let Some(overrides) = all.get(name).and_then(|w| w.get("override")).and_then(Item::as_table_like) else { continue };
            for (key, item) in overrides.iter() {
                if let Some(table) = item.as_table_like() {
                    phase(table, &mut found);
                }
                if let Some(span) = overrides.key(key).filter(|_| key == old).and_then(|k| k.span()) {
                    found.push((span, self::key(new)));
                }
            }
        }
        found.sort_by_key(|(span, _)| span.start);
        let mut out = text.clone();
        for (span, with) in found.into_iter().rev() {
            out.replace_range(span, &with);
        }
        *self = Doc::new(&out);
        Ok(())
    }

    /// Write a phase's `paths`. A list already there is rewritten where it stands; a destination
    /// that stays keeps its line, and no comment is lost.
    fn set_paths(&mut self, workflow: &str, index: usize, paths: &[PhasePath]) -> Result<(), String> {
        let text = self.text();
        let file = Document::parse(text.as_str()).map_err(|_| format!("cannot read the file. {AS_TEXT}"))?;
        let item = phase_table(&file, workflow, index).and_then(|t| t.get("paths"));
        let Some(item) = item else {
            if !paths.is_empty() {
                let entries: Vec<Entry> = paths.iter().map(|p| Entry::new(entry_text(p))).collect();
                self.set(workflow, index, "paths", Some(format!("paths = {}", list_text(None, &entries, &[], false))))?;
            }
            return Ok(());
        };
        let (Some(array), Some(span)) = (item.as_array(), item.span()) else {
            return Err(format!("this phase's paths are written as their own tables. {AS_TEXT}"));
        };
        let old = entries_of(&text, array, &span);
        let mut used = vec![false; old.entries.len()];
        // A destination that stays takes its old line; a changed one takes the line in its place.
        let mut matched: Vec<Option<usize>> = paths.iter().map(|p| old.entries.iter().position(|o| o.to.as_deref() == Some(&p.to))).collect();
        for i in matched.iter().flatten() {
            used[*i] = true;
        }
        for (i, m) in matched.iter_mut().enumerate() {
            if m.is_none() && used.get(i) == Some(&false) {
                *m = Some(i);
                used[i] = true;
            }
        }
        let entries: Vec<Entry> = paths
            .iter()
            .zip(&matched)
            .map(|(p, m)| match m.map(|i| &old.entries[i]) {
                Some(o) if o.to.as_deref() == Some(&p.to) && o.when == p.when => o.clone(),
                Some(o) => Entry { text: entry_text(p), ..o.clone() },
                None => Entry::new(entry_text(p)),
            })
            .collect();
        let mut orphans = old.tail.clone();
        for (o, _) in old.entries.iter().zip(&used).filter(|(_, used)| !**used) {
            orphans.extend(o.above.iter().cloned());
            orphans.extend(o.after.iter().cloned());
        }
        let one_line = !text[span.clone()].contains('\n');
        let mut new = text.clone();
        if entries.is_empty() {
            // Drop the whole statement; only its comments stay.
            orphans.splice(0..0, old.head.clone());
            let from = text[..span.start].rfind('\n').map_or(0, |n| n + 1);
            let to = text[span.end..].find('\n').map_or(text.len(), |n| span.end + n + 1);
            let rest = text[span.end..to].trim();
            if rest.starts_with('#') {
                orphans.push(rest.to_string());
            }
            let kept: String = orphans.iter().map(|c| format!("{c}\n")).collect();
            new.replace_range(from..to, &kept);
        } else {
            new.replace_range(span, &list_text(old.head.as_deref(), &entries, &orphans, one_line));
        }
        *self = Doc::new(&new);
        Ok(())
    }

    /// Write a phase's `question` as one inline table; a blank `ask` removes it.
    fn set_question(&mut self, workflow: &str, index: usize, question: Option<&PhaseQuestion>) -> Result<(), String> {
        let text = self.text();
        let file = Document::parse(text.as_str()).map_err(|_| format!("cannot read the file. {AS_TEXT}"))?;
        if phase_table(&file, workflow, index).and_then(|t| t.get("question")).is_some_and(|i| !i.is_inline_table()) {
            return Err(format!("this phase's question is written as its own table. {AS_TEXT}"));
        }
        let line = question.filter(|q| !q.ask.trim().is_empty()).map(|q| {
            let when = q.when.as_deref().map(str::trim).filter(|w| !w.is_empty());
            let when = when.map(|w| format!(", when = {}", quote(w))).unwrap_or_default();
            format!("question = {{ ask = {}{when} }}", quote(q.ask.trim()))
        });
        self.set(workflow, index, "question", line)
    }

    /// Where a new setting of a phase goes: after its last one, before any blank lines and the
    /// comments that belong to what follows.
    fn end_of_settings(&self, workflow: &str, index: usize) -> usize {
        let starts = self.starts();
        let (start, mut at) = self.block(workflow, index).unwrap_or_default();
        while at > start + 1 && starts[at - 1] && (self.lines[at - 1].trim().is_empty() || self.lines[at - 1].trim_start().starts_with('#')) {
            at -= 1;
        }
        at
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
                let tail = if a == b { comment_of(&self.lines[a]).to_string() } else { String::new() };
                self.lines.splice(a..=b, [format!("{new}{tail}")]);
            }
            (Some((a, b)), None) => {
                self.lines.drain(a..=b);
            }
            (None, Some(new)) => {
                let at = self.end_of_settings(workflow, index);
                self.lines.insert(at, new);
            }
            (None, None) => {}
        }
        Ok(())
    }
}

/// The comment at the end of a one-line setting, with the blanks before it: a `#` outside quotes.
fn comment_of(line: &str) -> &str {
    let (mut open, mut escaped) = (None, false);
    for (i, c) in line.char_indices() {
        match open {
            Some(_) if escaped => escaped = false,
            Some('"') if c == '\\' => escaped = true,
            Some(q) if c == q => open = None,
            Some(_) => {}
            None if c == '"' || c == '\'' => open = Some(c),
            None if c == '#' => return &line[line[..i].trim_end().len()..],
            None => {}
        }
    }
    ""
}

fn is_phase_header(trimmed: &str, workflow: &str) -> bool {
    let Some(rest) = trimmed.strip_prefix("[[workflows.").and_then(|r| r.split('#').next()) else { return false };
    let Some(key) = rest.trim_end().strip_suffix(".phases]]") else { return false };
    key.trim_matches(|c| c == '"' || c == '\'') == workflow
}
