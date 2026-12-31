//! The one change a Retro proposes, as full text: what the board refuses before a person sees it, and
//! how the approved text is written. The board writes it, not an agent, so what was approved is what
//! is there.

use std::sync::Arc;

use serde::{Deserialize, Serialize};

use crate::ports::{AgentInfo, AgentMessage, AgentRunner, AgentStatus, RepoFiles, RunOutcome, RunRequest, RunResult, Worktrees};
use crate::setup::SetupAnswer;
use crate::{config, skills, EngineError};

/// A step of a Blueprint.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct StepRef {
    pub blueprint: String,
    pub step: String,
}

impl StepRef {
    pub(super) fn words(&self) -> String {
        format!("{} / {}", self.blueprint, self.step)
    }
}

/// One change to how the Project works.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Change {
    /// The skill or the Codebase file, from the top of the Codebase.
    pub file: String,
    /// What it held when this was proposed; `None` when it is new.
    pub before: Option<String>,
    /// What it is to hold. `None` leaves the file alone.
    pub text: Option<String>,
    /// The step the skill is given to, or taken from.
    #[serde(default)]
    pub step: Option<StepRef>,
    /// Takes the skill out of the step instead.
    #[serde(default)]
    pub take_out: bool,
}

impl Change {
    /// The skill it is about, if it is one.
    pub(super) fn skill(&self) -> Option<&str> {
        skill_of(&self.file)
    }

    /// What it does, in one line.
    pub(super) fn words(&self) -> String {
        let name = self.skill().map(|s| format!("the skill \"{s}\"")).unwrap_or_else(|| self.file.clone());
        let step = self.step.as_ref().map(|s| format!("{} the step \"{}\"", if self.take_out { "take it out of" } else { "give it to" }, s.words()));
        let doing = match (&self.text, &self.before) {
            (Some(_), None) => format!("Add {name}"),
            (Some(_), Some(_)) => format!("Change {name}"),
            (None, _) => format!("Leave {name} as it is"),
        };
        step.map(|s| format!("{doing} and {s}")).unwrap_or(doing)
    }

    /// The change that puts things back. `None` when the file is no longer what this change left.
    pub(super) fn undone(&self, now: &Option<String>) -> Option<Change> {
        if self.text.is_some() && *now != self.text {
            return None;
        }
        // A new skill is only taken out of its step: the file does nothing there.
        let text = self.text.as_ref().and(self.before.clone());
        Some(Change { file: self.file.clone(), before: now.clone(), text, step: self.step.clone(), take_out: !self.take_out })
    }
}

fn skill_of(file: &str) -> Option<&str> {
    let name = file.strip_prefix(skills::SKILLS_DIR)?.strip_prefix('/')?.strip_suffix(skills::SKILL_FILE)?.strip_suffix('/')?;
    skills::valid_name(name).then_some(name)
}

/// The same words, whatever the spacing and case.
pub(super) fn same(a: &str, b: &str) -> bool {
    a.split_whitespace().map(str::to_lowercase).eq(b.split_whitespace().map(str::to_lowercase))
}

/// What a Retro's agent said, as the board understands it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct Answer {
    /// The mistake in one sentence.
    pub mistake: String,
    /// Why the change stops it, or why none would help.
    pub why: String,
    pub change: Option<Change>,
}

/// Files of the answer that are not files: what the agent says about the change.
pub(super) const WHY: &str = "why.md";
pub(super) const STEP: &str = "step.md";

/// Most text one file may hold.
const MAX_TEXT: usize = 40_000;

/// Front matter that lets a skill do more than its words say.
const GRANTS: &[&str] = &["allowed-tools", "tools", "hooks", "permissions", "permissionmode"];

/// Words that get round a safety rule. A line that forbids them is fine.
const WEAKENS: &[&str] = &["--no-verify", "--force", "dangerously", "bypasspermissions", "skip-permissions"];

/// What a proposal is checked against, held without the engine.
#[derive(Clone)]
pub(super) struct Judge {
    pub repo: String,
    pub files: Arc<dyn RepoFiles>,
    pub config_file: String,
    /// Every step there is, and the skills it has.
    pub steps: Vec<(StepRef, Vec<String>)>,
    /// (file, text) of the proposals a person rejected.
    pub rejected: Vec<(String, String)>,
}

impl Judge {
    /// The agent's answer, or everything that stops it being shown.
    pub fn read(&self, answer: SetupAnswer) -> Result<Answer, Vec<String>> {
        let SetupAnswer { summary, mut files } = answer;
        let why = files.remove(WHY).unwrap_or_default().trim().to_string();
        let step = files.remove(STEP).map(|s| s.trim().to_string()).filter(|s| !s.is_empty());
        let mut out = vec![];
        if summary.is_empty() || why.is_empty() {
            out.push("it must say the mistake in summary.md and the reason in why.md.".to_string());
        }
        if files.len() > 1 {
            out.push(format!("it changes {} files. Fix: change exactly one.", files.len()));
        }
        let mut change = None;
        if let Some((file, text)) = files.into_iter().next().filter(|_| out.is_empty()) {
            let before = self.files.read(&self.repo, &file).ok().flatten();
            let step = match step {
                Some(s) => match self.steps.iter().find(|(r, _)| r.words() == s) {
                    Some((r, _)) => Some(r.clone()),
                    None => {
                        out.push(format!("there is no step \"{s}\". Fix: use one from the list, written `blueprint / step`."));
                        None
                    }
                },
                None => None,
            };
            let made = Change { file, before, text: Some(text), step, take_out: false };
            out.extend(self.problems(&made));
            change = Some(made);
        }
        if out.is_empty() { Ok(Answer { mistake: summary, why, change }) } else { Err(out) }
    }

    fn problems(&self, c: &Change) -> Vec<String> {
        let text = c.text.as_deref().unwrap_or_default();
        let mut out = vec![];
        if text.trim().is_empty() || text.len() > MAX_TEXT {
            out.push(format!("{} must hold its whole new text, under {MAX_TEXT} characters.", c.file));
            return out;
        }
        if c.before.as_deref().is_some_and(|b| b.trim_end() == text.trim_end()) {
            out.push(format!("{} would be the same as it is now.", c.file));
        }
        if self.rejected.iter().any(|(f, t)| *f == c.file && same(t, text)) {
            out.push("the person rejected this exact change before.".into());
        }
        let was = c.before.as_deref().unwrap_or_default().to_lowercase();
        for line in text.lines().map(|l| l.trim().to_lowercase()).filter(|l| !was.contains(l.as_str())) {
            let forbids = ["never", "do not", "don't", "must not"].iter().any(|w| line.contains(w));
            if let Some(w) = WEAKENS.iter().find(|w| line.contains(**w) && !forbids) {
                out.push(format!("it uses \"{w}\", which gets round a safety rule."));
            }
        }
        if let Some(name) = c.skill() {
            out.extend(skills::problems_of(text));
            let was = grants(c.before.as_deref().unwrap_or_default());
            if let Some(line) = grants(text).into_iter().find(|l| !was.contains(l)) {
                out.push(format!("it gives the skill a permission (\"{line}\"). Only a person does that."));
            }
            let has = |r: &StepRef| self.steps.iter().any(|(s, names)| s == r && names.iter().any(|n| n == name));
            match &c.step {
                None if c.before.is_none() => out.push(format!("the skill \"{name}\" is new, so no step uses it. Fix: name the step in step.md.")),
                Some(s) if has(s) => out.push(format!("the step \"{}\" already has the skill \"{name}\". Fix: leave step.md out.", s.words())),
                _ => {}
            }
        } else if c.file == self.config_file {
            out.extend(skills::credential_problems(text));
            out.extend(self.config_problems(c.before.as_deref(), text));
            if c.step.is_some() {
                out.push("only a skill is given to a step. Fix: leave step.md out.".into());
            }
        } else {
            out.push(format!("it may not write \"{}\". Fix: change {}/<name>/{} or {}.", c.file, skills::SKILLS_DIR, skills::SKILL_FILE, self.config_file));
        }
        out
    }

    /// In the Codebase file only how the project runs may change: its Checks, services, worktree and
    /// proof. Nothing there may be taken away.
    fn config_problems(&self, before: Option<&str>, text: &str) -> Vec<String> {
        let Some(old) = before.and_then(|b| config::parse(b).ok()) else {
            return vec![format!("there is no {} that can be read, so it cannot be changed here.", self.config_file)];
        };
        let new = match config::parse(text) {
            Ok(c) => c,
            Err(problems) => return problems.iter().map(ToString::to_string).collect(),
        };
        let mut out = vec![];
        for c in old.checks.iter().filter(|c| !new.checks.iter().any(|n| n.name == c.name)) {
            out.push(format!("it takes away the Check \"{}\", which weakens what is checked.", c.name));
        }
        let fewer = new.proof.screenshot.len() < old.proof.screenshot.len() || (old.proof.behaviour.is_some() && new.proof.behaviour.is_none());
        if fewer {
            out.push("it takes away a way to prove work, which weakens what is checked.".into());
        }
        let rest = config::ProjectConfig { checks: old.checks.clone(), services: old.services.clone(), worktree: old.worktree.clone(), proof: old.proof.clone(), ..new };
        if rest != old {
            out.push("it changes more than Checks, services, worktree commands and proof. The rest of the file is only a person's to change.".into());
        }
        out
    }
}

/// The front matter lines that grant something.
fn grants(text: &str) -> Vec<String> {
    let mut lines = text.lines().map(str::trim);
    if lines.next() != Some("---") {
        return vec![];
    }
    lines
        .take_while(|l| *l != "---")
        .filter(|l| l.split_once(':').is_some_and(|(k, _)| GRANTS.contains(&k.trim().to_ascii_lowercase().as_str())))
        .map(String::from)
        .collect()
}

/// Stands where the agent does in a build and writes the approved text, then commits it.
pub(super) struct Writer {
    pub files: Arc<dyn RepoFiles>,
    pub worktrees: Arc<dyn Worktrees>,
    pub change: Change,
    pub env: crate::ports::CommandEnv,
    pub message: String,
}

impl AgentRunner for Writer {
    fn run(&self, request: &RunRequest, sink: &mut dyn FnMut(AgentMessage) -> bool) -> Result<RunResult, EngineError> {
        let Change { file, before, text, .. } = &self.change;
        let end = |outcome| Ok(RunResult { outcome, session_id: None, cost_usd: 0.0, turns: 0, said: None });
        if self.files.read(&request.cwd, file)? != *before {
            let reason = format!("{file} is not on the base branch as it was when you approved this. Fix: commit or pull it, then run the Retro again.");
            return end(RunOutcome::Failed { reason });
        }
        self.files.write(&request.cwd, file, text.as_deref().unwrap_or_default())?;
        self.worktrees.run_command(&request.cwd, &format!("git add -- \"{file}\" && git commit -q -m \"{}\"", self.message), &self.env)?;
        sink(AgentMessage::Progress { text: format!("Wrote {file} as you approved it") });
        end(RunOutcome::Completed)
    }
    /// It runs no tool, so there is nothing for the guard to refuse.
    fn gate_canary(&self, _: &RunRequest) -> Result<bool, EngineError> {
        Ok(true)
    }
    fn agents(&self) -> Vec<AgentInfo> {
        vec![]
    }
    fn agent_status(&self, _: &str) -> AgentStatus {
        AgentStatus { installed: true, signed_in: true }
    }
}
