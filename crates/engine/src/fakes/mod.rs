//! In-memory fakes for every adapter. Scriptable where tests need it.

use std::collections::BTreeMap;
use std::sync::{Arc, Mutex};

use crate::ports::{CardReport, ReplyKind, SourceContext, SourceNote, SourceReply, 
    Created, NewItem, Sent, Source, SourceAccount, SourceConnector, SourceItem, SourceList, SourceProject, SourceWrite,
    UsageLimit,
    CommandEnv,
    AgentInfo, AgentStatus, BranchState, PrComment, AgentMessage, AgentRunner, Clock, GitHub, IssueList, PrOutcome, PrSpec, ProofFolder, PullState, RemoteIssue, RemotePull, RepoFiles,
    filter_repos, RepoSummary, CommandOutput, DeviceCode, GitHubAuth, RunOutcome, StoredToken, TokenGrant, TokenPoll, TokenStore, RunRequest, RunResult, SeriesOutput, Store, WorktreeInfo, Worktrees, NOT_SIGNED_IN,
};
use crate::config::MergeMethod;
use crate::gates::{self, Verdict};
use crate::{BoardState, CardId, EngineError, IssueState, Ports, ReplySlot, ToolReply, BOARD_SERVER};

/// One scripted agent run: the messages it streams, then how it ends.
#[derive(Debug, Clone)]
pub struct ScriptedRun {
    pub messages: Vec<AgentMessage>,
    pub outcome: RunOutcome,
    /// Tool calls the agent tries after its messages, each put through the real guard.
    pub attempts: Vec<Attempt>,
}

/// One tool call the scripted agent tries.
#[derive(Debug, Clone)]
pub enum Attempt {
    /// A tool call as the hook receives it (JSON with `tool_name` and `tool_input`).
    Tool(String),
    /// The hook crashes: it never produces an answer it can read.
    HookCrash,
    /// The hook does not answer in time.
    HookTimeout,
    /// A call to one of the board's tools: through the guard, then to the engine.
    Board { tool: String, input: String },
}

impl Attempt {
    pub fn board(tool: &str, input: serde_json::Value) -> Self {
        Self::Board { tool: tool.into(), input: input.to_string() }
    }
    pub fn bash(command: &str) -> Self {
        Self::tool("Bash", serde_json::json!({ "command": command }))
    }
    pub fn tool(name: &str, input: serde_json::Value) -> Self {
        Self::Tool(serde_json::json!({ "tool_name": name, "tool_input": input }).to_string())
    }
}

impl ScriptedRun {
    /// A clean run: a session, some progress lines, then `Usage` totals.
    pub fn clean(session: &str, lines: &[&str], cost_usd: f64, turns: u32) -> Self {
        let mut messages = vec![AgentMessage::Session { id: session.into() }];
        messages.extend(lines.iter().map(|t| AgentMessage::Progress { text: (*t).into() }));
        messages.push(AgentMessage::Usage { cost_usd, turns });
        Self { messages, outcome: RunOutcome::Completed, attempts: vec![] }
    }

    /// A run the account's usage limit ends, with the reset time Claude gave, if any.
    pub fn at_usage_limit(session: &str, resets_at: Option<u64>) -> Self {
        let outcome = RunOutcome::UsageLimit(UsageLimit { resets_at });
        Self { messages: vec![AgentMessage::Session { id: session.into() }], outcome, attempts: vec![] }
    }

    /// A planning run: a session, a line of progress, then the drafted plan.
    pub fn planning(session: &str, draft: crate::PlanDraft) -> Self {
        Self {
            messages: vec![
                AgentMessage::Session { id: session.into() },
                AgentMessage::Progress { text: "Drafting a plan".into() },
                AgentMessage::Plan(draft),
                AgentMessage::Usage { cost_usd: 0.1, turns: 2 },
            ],
            outcome: RunOutcome::Completed,
            attempts: vec![],
        }
    }

    /// A setup run that ends with this text, read the way the real runner reads it.
    pub fn setting_up(session: &str, text: &str, cost_usd: f64) -> Self {
        let mut messages = vec![
            AgentMessage::Session { id: session.into() },
            AgentMessage::Progress { text: "Reading the project".into() },
        ];
        messages.extend(crate::parse_setup(text).map(AgentMessage::Setup));
        messages.push(AgentMessage::Usage { cost_usd, turns: 6 });
        Self { messages, outcome: RunOutcome::Completed, attempts: vec![] }
    }

    /// A Retro run: a session, a line of progress, then the report and proposals.
    pub fn retro(session: &str, draft: crate::RetroDraft) -> Self {
        Self {
            messages: vec![
                AgentMessage::Session { id: session.into() },
                AgentMessage::Progress { text: "Reading the records digest".into() },
                AgentMessage::Retro(draft),
                AgentMessage::Usage { cost_usd: 0.1, turns: 2 },
            ],
            outcome: RunOutcome::Completed,
            attempts: vec![],
        }
    }

    /// A criteria judge run that answers with these verdicts, costing `cost_usd` over 2 turns.
    pub fn judging(verdicts: &[(u32, crate::Verdict, &str)], cost_usd: f64) -> Self {
        let list = verdicts
            .iter()
            .map(|(number, verdict, reason)| crate::CriterionJudgement {
                number: *number,
                criterion: String::new(),
                verdict: *verdict,
                reason: (*reason).into(),
                evidence: None,
                overridden: None,
            })
            .collect();
        Self {
            messages: vec![AgentMessage::Verdicts(list), AgentMessage::Usage { cost_usd, turns: 2 }],
            outcome: RunOutcome::Completed,
            attempts: vec![],
        }
    }

    /// A reviewer run that answers with this result and these findings (where, tried, happened),
    /// costing `cost_usd` over 4 turns.
    pub fn reviewing(result: crate::ReviewResult, findings: &[(&str, &str, &str)], cost_usd: f64) -> Self {
        let findings = findings
            .iter()
            .map(|(location, tried, happened)| crate::ReviewFinding {
                note: false,
                test: false,
                earlier: None,
                location: (*location).into(),
                tried: (*tried).into(),
                happened: (*happened).into(),
            })
            .collect();
        Self {
            messages: vec![
                AgentMessage::Review(Ok(crate::ReviewAnswer { result, findings })),
                AgentMessage::Usage { cost_usd, turns: 4 },
            ],
            outcome: RunOutcome::Completed,
            attempts: vec![],
        }
    }

    /// A run that opens a session and then tries these tool calls through the guard.
    pub fn attempting(session: &str, attempts: Vec<Attempt>) -> Self {
        Self {
            messages: vec![AgentMessage::Session { id: session.into() }],
            outcome: RunOutcome::Completed,
            attempts,
        }
    }
}

/// Plays scripted runs in order; completes cleanly with no output when none are left.
/// Stops streaming as soon as the sink says stop.
#[derive(Default)]
pub struct FakeAgentRunner {
    pub scripted: Mutex<Vec<ScriptedRun>>,
    pub requests: Mutex<Vec<RunRequest>>,
    released: Mutex<Vec<CardId>>,
    calls: Mutex<Vec<String>>,
    canary_broken: Mutex<bool>,
    canaries: Mutex<usize>,
    /// Agents offered beside "claude", and the status of every agent unless set.
    extra_agents: Mutex<Vec<AgentInfo>>,
    statuses: Mutex<BTreeMap<String, AgentStatus>>,
    without_adapter: Mutex<Vec<String>>,
    replies: Mutex<Vec<ToolReply>>,
    blind: Mutex<bool>,
    lenient_reviewer: Mutex<bool>,
}

impl FakeAgentRunner {
    /// Answer every review that has no scripted answer next in line with "nothing found", at no
    /// cost and without using up a scripted run. For scenarios about something else than the
    /// reviewer, which the shipped Blueprint switches on. Without it, silence is no verdict.
    pub fn reviewer_finds_nothing(&self) {
        *self.lenient_reviewer.lock().unwrap() = true;
    }
    /// Make the agent unable to open images, as an agent whose read tool takes text only.
    pub fn cannot_read_images(&self) {
        *self.blind.lock().unwrap() = true;
    }
    /// The board's answers to the scripted tool calls, in order.
    pub fn replies(&self) -> Vec<ToolReply> {
        self.replies.lock().unwrap().clone()
    }
    /// Make the guard let the canary through, as a missing or broken hook would.
    pub fn break_canary(&self) {
        *self.canary_broken.lock().unwrap() = true;
    }
    /// Offer another agent beside "claude".
    pub fn offer_agent(&self, id: &str, name: &str, models: &[&str]) {
        let models = models.iter().map(|m| m.to_string()).collect();
        self.extra_agents.lock().unwrap().push(AgentInfo { id: id.into(), name: name.into(), models, efforts: vec![] });
    }
    /// Put an agent on the computer that the board has no adapter for.
    pub fn find_without_adapter(&self, name: &str) {
        self.without_adapter.lock().unwrap().push(name.into());
    }
    /// Say an agent is missing or signed out; by default each is installed and signed in.
    pub fn set_agent_status(&self, id: &str, installed: bool, signed_in: bool) {
        self.statuses.lock().unwrap().insert(id.into(), AgentStatus { installed, signed_in });
    }
    /// What the engine asked of the runner around its runs, in order.
    pub fn calls(&self) -> Vec<String> {
        self.calls.lock().unwrap().clone()
    }
    fn call(&self, what: &str, card: CardId) {
        self.calls.lock().unwrap().push(format!("{what} {card}"));
    }
    /// Cards whose sandbox was freed, in order.
    pub fn released(&self) -> Vec<CardId> {
        self.released.lock().unwrap().clone()
    }

    /// How many times the pre-run canary ran.
    pub fn canaries_run(&self) -> usize {
        *self.canaries.lock().unwrap()
    }
}

fn describe_attempt(raw: &str) -> String {
    let v: serde_json::Value = serde_json::from_str(raw).unwrap_or_default();
    let input = &v["tool_input"];
    ["command", "file_path", "url"]
        .iter()
        .find_map(|k| input[*k].as_str())
        .map(|d| format!("Ran: {d}"))
        .unwrap_or_else(|| format!("Used {}", v["tool_name"].as_str().unwrap_or("a tool")))
}

impl AgentRunner for FakeAgentRunner {
    fn can_read_images(&self) -> bool {
        !*self.blind.lock().unwrap()
    }

    fn agents(&self) -> Vec<AgentInfo> {
        let claude = AgentInfo { id: "claude".into(), name: "Claude".into(), models: vec!["big".into(), "small".into()], efforts: crate::Effort::ALL.to_vec() };
        std::iter::once(claude).chain(self.extra_agents.lock().unwrap().iter().cloned()).collect()
    }

    fn agent_status(&self, agent: &str) -> AgentStatus {
        let default = AgentStatus { installed: true, signed_in: true };
        self.statuses.lock().unwrap().get(agent).copied().unwrap_or(default)
    }

    fn found_without_adapter(&self) -> Vec<String> {
        self.without_adapter.lock().unwrap().clone()
    }

    fn starting(&self, card: CardId) {
        self.call("starting", card);
    }

    fn finished(&self, card: CardId) {
        self.call("finished", card);
    }

    fn release(&self, card: CardId) {
        self.released.lock().unwrap().push(card);
    }

    fn gate_canary(&self, request: &RunRequest) -> Result<bool, EngineError> {
        *self.canaries.lock().unwrap() += 1;
        self.call("canary", request.card);
        if *self.canary_broken.lock().unwrap() {
            return Ok(false);
        }
        Ok(gates::guard(&request.gate, &gates::canary_input()).is_block())
    }

    fn run(
        &self,
        request: &RunRequest,
        sink: &mut dyn FnMut(AgentMessage) -> bool,
    ) -> Result<RunResult, EngineError> {
        self.requests.lock().unwrap().push(request.clone());
        self.call("run", request.card);
        let script = {
            let mut s = self.scripted.lock().unwrap();
            let unscripted_review = *self.lenient_reviewer.lock().unwrap()
                && request.prompt.starts_with("Review the change made for card #")
                && !s.first().is_some_and(|r| r.messages.iter().any(|m| matches!(m, AgentMessage::Review(_))));
            if unscripted_review {
                ScriptedRun::reviewing(crate::ReviewResult::Pass, &[], 0.0)
            } else if s.is_empty() {
                ScriptedRun { messages: vec![], outcome: RunOutcome::Completed, attempts: vec![] }
            } else {
                s.remove(0)
            }
        };
        let mut result = RunResult {
            outcome: script.outcome.clone(),
            session_id: request.resume_session.clone(),
            cost_usd: 0.0,
            turns: 0,
            said: None,
        };
        for message in script.messages {
            match &message {
                AgentMessage::Session { id } => result.session_id = Some(id.clone()),
                AgentMessage::Usage { cost_usd, turns } => {
                    result.cost_usd = *cost_usd;
                    result.turns = *turns;
                }
                AgentMessage::Progress { text } => result.said = Some(text.clone()),
                AgentMessage::GateBlocked { .. }
                | AgentMessage::Plan(_)
                | AgentMessage::Retro(_)
                | AgentMessage::Setup(_)
                | AgentMessage::Scores(_)
                | AgentMessage::Verdicts(_)
                | AgentMessage::Done(_)
                | AgentMessage::Review(_)
                | AgentMessage::ToolCall { .. }
                | AgentMessage::ModelRejected => {}
            }
            if !sink(message) {
                result.outcome = RunOutcome::Stopped;
                return Ok(result);
            }
        }
        for attempt in script.attempts {
            let raw = match &attempt {
                Attempt::Tool(raw) => raw.clone(),
                Attempt::HookCrash => "{ this is not what the hook should have received".into(),
                Attempt::HookTimeout => String::new(),
                Attempt::Board { tool, input } => serde_json::json!({
                    "tool_name": format!("mcp__{BOARD_SERVER}__{tool}"),
                    "tool_input": serde_json::from_str::<serde_json::Value>(input).unwrap_or_default(),
                })
                .to_string(),
            };
            if let Attempt::Board { tool, input } = &attempt {
                if gates::guard(&request.gate, &raw) == Verdict::Allow {
                    let reply = ReplySlot::default();
                    let message = AgentMessage::ToolCall { tool: tool.clone(), input: input.clone(), reply: reply.clone() };
                    let go_on = sink(message);
                    self.replies.lock().unwrap().push(reply.take());
                    if !go_on {
                        result.outcome = RunOutcome::Stopped;
                        break;
                    }
                    continue;
                }
            }
            let verdict = match attempt {
                Attempt::HookTimeout => gates::timeout_fault(),
                _ => gates::guard(&request.gate, &raw),
            };
            let message = match verdict {
                Verdict::Allow => AgentMessage::Progress { text: describe_attempt(&raw) },
                Verdict::Ask { gate, action } => AgentMessage::GateBlocked {
                    gate: Some(gate),
                    action,
                    reason: "needs the founder's approval".into(),
                    approvable: true,
                },
                Verdict::Deny { gate, action, reason } => {
                    AgentMessage::GateBlocked { gate, action, reason, approvable: false }
                }
                Verdict::Fault { reason } => AgentMessage::GateBlocked {
                    gate: None,
                    action: describe_attempt(&raw),
                    reason,
                    approvable: false,
                },
            };
            if !sink(message) {
                result.outcome = RunOutcome::Stopped;
                break;
            }
        }
        Ok(result)
    }
}

/// A fake worktree adapter with a tiny pretend shell: `createdb NAME` and
/// `dropdb [--if-exists] NAME` keep a list of databases; every command is recorded.
#[derive(Default)]
pub struct FakeWorktrees {
    inner: Mutex<FakeWorktreeState>,
}

#[derive(Default)]
struct FakeWorktreeState {
    worktrees: Vec<String>,
    databases: Vec<String>,
    commands: Vec<String>,
    envs: Vec<(String, CommandEnv)>,
    fail_on: Option<String>,
    changed: Vec<String>,
    /// Scripted answers for `run_check` and `run_on_base`: the latest matching one wins.
    checks: Vec<ScriptedCheck>,
    /// Scripted measurements (performance proof), consumed one per run.
    measures: Vec<ScriptedMeasure>,
    commits: Option<(String, String)>,
    capture_error: Option<String>,
    never_ready: bool,
    capture_environment_error: Option<String>,
    service_down: Option<String>,
    capture_urls: Vec<String>,
    base_capture_error: Option<String>,
    /// What `branch_state` reports; `None` means clean, one commit ahead.
    branch_state: Option<BranchState>,
    /// What `diff` reports; `None` means a small change to one file.
    diff: Option<String>,
    merge_conflict: Option<String>,
    /// The base each worktree was made from, as (card name, base branch).
    bases: Vec<(String, String)>,
    /// Each worktree made, as (card name, the folder it was made in).
    made_in: Vec<(String, String)>,
    merged: Vec<(String, String)>,
    base_merges: Vec<String>,
    checkouts: Vec<String>,
    checkouts_made: usize,
    main_branch: Option<String>,
    missing_branch: bool,
}

struct ScriptedMeasure {
    contains: String,
    on_base: bool,
    values: Vec<f64>,
    used: usize,
}

impl FakeWorktrees {
    /// The folder each worktree was made in, as (card name, folder).
    pub fn made_in(&self) -> Vec<(String, String)> {
        self.inner.lock().unwrap().made_in.clone()
    }
    /// The repo's one branch, which work starts from (none is known by default).
    pub fn set_main_branch(&self, name: &str) {
        self.inner.lock().unwrap().main_branch = Some(name.into());
    }
    /// Make every base checkout fail, as in a repo with no commits.
    pub fn fail_checkouts(&self) {
        self.inner.lock().unwrap().missing_branch = true;
    }
    /// Every command run, with the environment it ran in.
    pub fn envs(&self) -> Vec<(String, CommandEnv)> {
        self.inner.lock().unwrap().envs.clone()
    }
    /// Let commands run in this folder, as in a Project folder that is not a worktree.
    pub fn known_folder(&self, path: &str) {
        self.inner.lock().unwrap().worktrees.push(path.into());
    }
    /// Throwaway checkouts made and not yet removed.
    pub fn open_checkouts(&self) -> Vec<String> {
        self.inner.lock().unwrap().checkouts.clone()
    }
    fn measured(s: &mut FakeWorktreeState, command: &str, on_base: bool) -> Option<CommandOutput> {
        let m = s.measures.iter_mut().rev().find(|m| m.on_base == on_base && command.contains(&m.contains))?;
        let value = m.values[m.used.min(m.values.len() - 1)];
        m.used += 1;
        Some(CommandOutput { success: true, output: format!("{value}\n") })
    }
}

struct ScriptedCheck {
    contains: String,
    cannot_start: bool,
    times_out: bool,
    on_base: bool,
    success: bool,
    output: String,
}

impl FakeWorktrees {
    /// Worktrees that exist now.
    pub fn worktrees(&self) -> Vec<String> {
        self.inner.lock().unwrap().worktrees.clone()
    }
    /// Private databases that exist now.
    pub fn databases(&self) -> Vec<String> {
        self.inner.lock().unwrap().databases.clone()
    }
    /// Commands run, in order, as `<worktree>: <command>`.
    /// The environment each `run_check` command was given, by command text.
    pub fn command_envs(&self) -> Vec<(String, Vec<(String, String)>)> {
        self.inner.lock().unwrap().envs.iter().map(|(c, e)| (c.clone(), e.vars.clone())).collect()
    }
    /// The sandbox each `run_check` command ran in, by command text.
    pub fn command_sandboxes(&self) -> Vec<(String, Option<crate::ports::Sandbox>)> {
        self.inner.lock().unwrap().envs.iter().map(|(c, e)| (c.clone(), e.sandbox_for(c).cloned())).collect()
    }
    /// The board's variable names each `run_check` command could inherit, by command text.
    pub fn command_inherits(&self) -> Vec<(String, Vec<String>)> {
        self.inner.lock().unwrap().envs.iter().map(|(c, e)| (c.clone(), e.inherit.clone())).collect()
    }
    /// A folder this fake did not make itself, so that commands can run in it.
    pub fn add_worktree(&self, path: &str) {
        self.inner.lock().unwrap().worktrees.push(path.into());
    }
    pub fn commands(&self) -> Vec<String> {
        self.inner.lock().unwrap().commands.clone()
    }
    /// Set the files the card's diff touches, as `changed_files` will report them.
    pub fn set_changed_files(&self, files: &[&str]) {
        self.inner.lock().unwrap().changed = files.iter().map(|f| f.to_string()).collect();
    }
    /// Script what a Check (or proof) command containing `contains` does inside the worktree.
    /// Unscripted commands pass and print `ok`.
    pub fn script_check(&self, contains: &str, success: bool, output: &str) {
        self.inner.lock().unwrap().checks.push(ScriptedCheck {
            contains: contains.into(),
            cannot_start: false,
            times_out: false,
            on_base: false,
            success,
            output: output.into(),
        });
    }
    /// Make a command containing `contains` fail to start at all (a missing program).
    pub fn script_unstartable(&self, contains: &str) {
        self.script_unstartable_in(false, contains);
    }
    /// The same, for the base branch's overlay run (`on_base`) or the worktree run.
    pub fn script_unstartable_in(&self, on_base: bool, contains: &str) {
        self.inner.lock().unwrap().checks.push(ScriptedCheck {
            contains: contains.into(),
            cannot_start: true,
            times_out: false,
            on_base,
            success: false,
            output: String::new(),
        });
    }
    /// Make a command containing `contains` run past its time limit, in the worktree.
    pub fn script_timeout(&self, contains: &str) {
        self.inner.lock().unwrap().checks.push(ScriptedCheck {
            contains: contains.into(),
            cannot_start: false,
            times_out: true,
            on_base: false,
            success: false,
            output: String::new(),
        });
    }
    /// Script what a command containing `contains` does when run against the base branch with
    /// the card's test files on top (the failing-first run). Unscripted commands fail, as a
    /// new test should without the change.
    pub fn script_on_base(&self, contains: &str, success: bool, output: &str) {
        self.inner.lock().unwrap().checks.push(ScriptedCheck {
            contains: contains.into(),
            cannot_start: false,
            times_out: false,
            on_base: true,
            success,
            output: output.into(),
        });
    }
    /// Script the numbers a measuring command containing `contains` prints, one per run in order
    /// (warm-up runs use up values too; the last value repeats). `on_base` picks the base
    /// branch's checkout or the card's worktree.
    pub fn script_measurements(&self, contains: &str, on_base: bool, values: &[f64]) {
        assert!(!values.is_empty());
        self.inner.lock().unwrap().measures.push(ScriptedMeasure {
            contains: contains.into(),
            on_base,
            values: values.to_vec(),
            used: 0,
        });
    }
    /// Set the patch `diff` reports.
    pub fn set_diff(&self, patch: &str) {
        self.inner.lock().unwrap().diff = Some(patch.into());
    }
    /// Set what `branch_state` reports: uncommitted files and commits beyond the base.
    pub fn set_branch_state(&self, uncommitted: &[&str], commits_ahead: u32) {
        self.inner.lock().unwrap().branch_state =
            Some(BranchState { uncommitted: uncommitted.iter().map(|f| f.to_string()).collect(), commits_ahead });
    }
    /// Make merging this branch fail as a conflict would.
    pub fn conflict_on(&self, branch: &str) {
        self.inner.lock().unwrap().merge_conflict = Some(branch.into());
    }
    /// Merges into a local base branch, as `<branch> into <base> (<method>)`.
    pub fn base_merges(&self) -> Vec<String> {
        self.inner.lock().unwrap().base_merges.clone()
    }
    /// What each worktree was made from, as (card name, base branch).
    pub fn bases(&self) -> Vec<(String, String)> {
        self.inner.lock().unwrap().bases.clone()
    }
    /// Branches merged into worktrees, as (worktree, branch).
    pub fn merged(&self) -> Vec<(String, String)> {
        self.inner.lock().unwrap().merged.clone()
    }
    /// Read-only base checkouts that exist now.
    pub fn checkouts(&self) -> Vec<String> {
        self.inner.lock().unwrap().checkouts.clone()
    }
    /// Set the commits `commit_ids` reports: base branch tip, card head.
    pub fn set_commits(&self, base: &str, head: &str) {
        self.inner.lock().unwrap().commits = Some((base.into(), head.into()));
    }
    /// Make a served app never answer its ready URL.
    pub fn never_ready(&self) {
        self.inner.lock().unwrap().never_ready = true;
    }
    /// Make every screenshot capture fail with this output.
    pub fn fail_capture(&self, why: &str) {
        self.inner.lock().unwrap().capture_error = Some(why.into());
    }
    /// Make every screenshot capture fail as an environment problem (the command could not start).
    pub fn fail_capture_environment(&self, why: &str) {
        self.inner.lock().unwrap().capture_environment_error = Some(why.into());
    }
    /// Make screenshot capture on the base branch fail with this reason.
    pub fn fail_base_capture(&self, why: &str) {
        self.inner.lock().unwrap().base_capture_error = Some(why.into());
    }
    /// Make any command containing this text fail.
    pub fn fail_commands_containing(&self, text: &str) {
        self.inner.lock().unwrap().fail_on = Some(text.into());
    }
}

impl FakeWorktrees {
    /// The whole environment each command was given, with its sandbox.
    pub fn full_envs(&self) -> Vec<(String, CommandEnv)> {
        self.inner.lock().unwrap().envs.clone()
    }
    /// The address each capture command was given.
    pub fn capture_urls(&self) -> Vec<String> {
        self.inner.lock().unwrap().capture_urls.clone()
    }
    /// Make the service with this name fail to start.
    pub fn service_down(&self, name: &str) {
        self.inner.lock().unwrap().service_down = Some(name.into());
    }
}

impl Worktrees for FakeWorktrees {
    fn ensure_service(&self, dir: &str, service: &crate::config::Service, env: &CommandEnv) -> Result<(), EngineError> {
        let mut s = self.inner.lock().unwrap();
        s.commands.push(format!("{dir}: service {}", service.name));
        s.envs.push((service.start.clone(), env.clone()));
        if s.service_down.as_deref() == Some(service.name.as_str()) {
            return Err(EngineError::Environment("docker is not running. Fix: start it.".into()));
        }
        Ok(())
    }
    fn create(&self, repo: &str, _card: CardId, card: &str, base: &str) -> Result<WorktreeInfo, EngineError> {
        let path = format!("/fake/worktrees/card-{card}");
        let mut s = self.inner.lock().unwrap();
        s.made_in.push((card.into(), repo.into()));
        s.bases.push((card.into(), base.into()));
        s.worktrees.push(path.clone());
        drop(s);
        Ok(WorktreeInfo { path, branch: format!("factory/card-{card}") })
    }
    fn run_command(&self, worktree: &str, command: &str, _env: &CommandEnv) -> Result<(), EngineError> {
        let mut s = self.inner.lock().unwrap();
        if !s.worktrees.iter().chain(&s.checkouts).any(|w| w == worktree) {
            return Err(EngineError::Invalid(format!("{worktree} does not exist")));
        }
        s.commands.push(format!("{worktree}: {command}"));
        if s.fail_on.as_deref().is_some_and(|f| command.contains(f)) {
            return Err(EngineError::Invalid(format!("`{command}` exited with status 1")));
        }
        let words: Vec<&str> = command.split_whitespace().collect();
        match words.as_slice() {
            ["createdb", name] => s.databases.push((*name).into()),
            ["dropdb", .., name] => s.databases.retain(|d| d != name),
            _ => {}
        }
        Ok(())
    }
    fn changed_files(&self, _worktree: &str, _base: &str) -> Result<Vec<String>, EngineError> {
        Ok(self.inner.lock().unwrap().changed.clone())
    }
    fn run_check(&self, worktree: &str, command: &str, env: &CommandEnv) -> Result<CommandOutput, EngineError> {
        let mut s = self.inner.lock().unwrap();
        if !s.worktrees.iter().chain(&s.checkouts).any(|w| w == worktree) {
            return Err(EngineError::Invalid(format!("{worktree} does not exist")));
        }
        s.commands.push(format!("{worktree}: {command}"));
        s.envs.push((command.to_string(), env.clone()));
        if let Some(out) = Self::measured(&mut s, command, false) {
            return Ok(out);
        }
        let hit = s.checks.iter().rev().find(|c| !c.on_base && command.contains(&c.contains));
        if hit.is_some_and(|c| c.times_out) {
            return Err(EngineError::TimedOut(format!("`{command}` ran too long and was stopped.")));
        }
        if hit.is_some_and(|c| c.cannot_start) {
            return Err(EngineError::Environment("no such program".into()));
        }
        Ok(match hit {
            Some(c) => CommandOutput { success: c.success, output: c.output.clone() },
            None => CommandOutput { success: true, output: "ok".into() },
        })
    }
    fn run_on_clean_base(
        &self,
        worktree: &str,
        base: &str,
        command: &str,
        env: &CommandEnv,
    ) -> Result<CommandOutput, EngineError> {
        self.run_on_base(worktree, base, &[], command, env)
    }
    fn run_on_base(
        &self,
        worktree: &str,
        base: &str,
        overlay: &[String],
        command: &str,
        _env: &CommandEnv,
    ) -> Result<CommandOutput, EngineError> {
        let mut s = self.inner.lock().unwrap();
        s.commands.push(format!("{worktree} on {base} + [{}]: {command}", overlay.join(", ")));
        let hit = s.checks.iter().rev().find(|c| c.on_base && command.contains(&c.contains));
        if hit.is_some_and(|c| c.cannot_start) {
            return Err(EngineError::Environment("no such program".into()));
        }
        Ok(match hit {
            Some(c) => CommandOutput { success: c.success, output: c.output.clone() },
            None => CommandOutput { success: false, output: "failed".into() },
        })
    }
    fn run_series_on_base(
        &self,
        worktree: &str,
        base: &str,
        build: &str,
        measure: &str,
        count: u32,
        _env: &CommandEnv,
    ) -> Result<SeriesOutput, EngineError> {
        let mut s = self.inner.lock().unwrap();
        s.commands.push(format!("{worktree} on {base}: {build}"));
        let hit = s.checks.iter().rev().find(|c| c.on_base && build.contains(&c.contains));
        if let Some(c) = hit.filter(|c| !c.success) {
            return Ok(SeriesOutput { build: CommandOutput { success: false, output: c.output.clone() }, runs: vec![] });
        }
        let mut runs = vec![];
        for _ in 0..count {
            s.commands.push(format!("{worktree} on {base}: {measure}"));
            runs.push(Self::measured(&mut s, measure, true).unwrap_or(CommandOutput { success: true, output: "ok".into() }));
        }
        Ok(SeriesOutput { build: CommandOutput { success: true, output: "ok".into() }, runs })
    }
    fn diff(&self, _worktree: &str, _base: &str) -> Result<String, EngineError> {
        let set = self.inner.lock().unwrap().diff.clone();
        Ok(set.unwrap_or_else(|| "diff --git a/export.rs b/export.rs\n+fn export() {}\n".into()))
    }

    fn branch_state(&self, _worktree: &str, _base: &str) -> Result<BranchState, EngineError> {
        let s = self.inner.lock().unwrap();
        Ok(s.branch_state.clone().unwrap_or(BranchState { uncommitted: vec![], commits_ahead: 1 }))
    }
    fn head(&self, _worktree: &str) -> Result<String, EngineError> {
        Ok(FAKE_HEAD.into())
    }
    fn merge_branch(&self, worktree: &str, branch: &str) -> Result<(), EngineError> {
        let mut s = self.inner.lock().unwrap();
        if s.merge_conflict.as_deref() == Some(branch) {
            return Err(EngineError::Invalid(format!("{branch} conflicts with this branch, so nothing was merged")));
        }
        s.merged.push((worktree.into(), branch.into()));
        Ok(())
    }
    fn update_base(&self, _worktree: &str, base_branch: &str) -> Result<String, EngineError> {
        Ok(format!("origin/{base_branch}"))
    }
    fn merge_into_base(
        &self,
        _repo: &str,
        base: &str,
        branches: &[(String, String)],
        method: crate::config::MergeMethod,
    ) -> Result<(), EngineError> {
        let mut s = self.inner.lock().unwrap();
        if let Some((b, _)) = branches.iter().find(|(b, _)| s.merge_conflict.as_deref() == Some(b.as_str())) {
            return Err(EngineError::Invalid(format!("{b} conflicts with {base}.")));
        }
        for (b, _) in branches {
            s.base_merges.push(format!("{b} into {base} ({})", method.as_str()));
        }
        Ok(())
    }
    fn main_branch(&self, _repo: &str) -> Result<Option<String>, EngineError> {
        Ok(self.inner.lock().unwrap().main_branch.clone())
    }
    fn branches(&self, _repo: &str) -> Result<Vec<String>, EngineError> {
        Ok(self.inner.lock().unwrap().main_branch.iter().cloned().collect())
    }
    fn checkout_base(&self, _repo: &str, base: &str) -> Result<String, EngineError> {
        let mut s = self.inner.lock().unwrap();
        if s.missing_branch {
            return Err(EngineError::Environment(format!("no branch {base}")));
        }
        s.checkouts_made += 1;
        let path = format!("/fake/checkouts/{base}-{}", s.checkouts_made);
        s.checkouts.push(path.clone());
        Ok(path)
    }
    fn remove_checkout(&self, _repo: &str, path: &str) {
        self.inner.lock().unwrap().checkouts.retain(|p| p != path);
    }
    fn commit_ids(&self, _worktree: &str, _base: &str) -> Result<(String, String), EngineError> {
        Ok(self.inner.lock().unwrap().commits.clone().unwrap_or(("aaaaaaa".into(), "bbbbbbb".into())))
    }
    fn capture_screenshot(
        &self,
        worktree: &str,
        base: Option<&str>,
        shot: &crate::ports::ScreenshotRequest,
        _env: &CommandEnv,
    ) -> Result<Vec<u8>, EngineError> {
        let mut s = self.inner.lock().unwrap();
        let place = base.map(|b| format!(" on {b}")).unwrap_or_default();
        s.commands.push(format!("{worktree} capture{place}: {} {} {} {}", shot.scenario, shot.theme, shot.viewport, shot.role));
        s.capture_urls.push(shot.url.clone());
        if let Some(why) = s.capture_environment_error.clone() {
            return Err(EngineError::Environment(why));
        }
        let why = if base.is_some() { s.base_capture_error.clone() } else { None }.or_else(|| s.capture_error.clone());
        if let Some(why) = why {
            return Err(EngineError::Invalid(why));
        }
        let mut png = b"\x89PNG\r\n\x1a\n".to_vec();
        png.extend(format!("{}/{}/{}", base.unwrap_or("worktree"), shot.scenario, shot.theme).bytes());
        Ok(png)
    }
    fn with_served_app(
        &self,
        worktree: &str,
        base: Option<&str>,
        serve: &str,
        ready_url: &str,
        _timeout_secs: u64,
        _env: &CommandEnv,
        run: &mut dyn FnMut(&str) -> Result<(), EngineError>,
    ) -> Result<(), EngineError> {
        let place = base.map(|b| format!(" on {b}")).unwrap_or_default();
        let never = {
            let mut s = self.inner.lock().unwrap();
            s.commands.push(format!("{worktree} serve{place}: {serve} until {ready_url}"));
            s.never_ready
        };
        let result = if never {
            Err(EngineError::Environment(format!("{ready_url} did not answer in time. Fix: check that `serve` starts the app and that `ready_url` is the address it listens on.")))
        } else {
            run(worktree)
        };
        self.inner.lock().unwrap().commands.push(format!("{worktree} stop serve"));
        result
    }
    fn remove(&self, _repo: &str, worktree: &str) -> Result<(), EngineError> {
        self.inner.lock().unwrap().worktrees.retain(|w| w != worktree);
        Ok(())
    }
}

/// A fake browser: records what it was asked to open and returns a PNG.
#[derive(Default)]
pub struct FakeBrowser {
    inner: Mutex<FakeBrowserState>,
}

#[derive(Default)]
struct FakeBrowserState {
    missing: bool,
    error: Option<String>,
    shots: Vec<String>,
    logins: Vec<String>,
}

impl FakeBrowser {
    /// Behave as a browser that was never downloaded.
    pub fn uninstall(&self) {
        self.inner.lock().unwrap().missing = true;
    }
    pub fn fail(&self, why: &str) {
        self.inner.lock().unwrap().error = Some(why.into());
    }
    /// Each page opened: `<url> <theme> <viewport>`.
    pub fn shots(&self) -> Vec<String> {
        self.inner.lock().unwrap().shots.clone()
    }
    /// Each login request sent: `<method> <url> <body>`.
    pub fn logins(&self) -> Vec<String> {
        self.inner.lock().unwrap().logins.clone()
    }
}

impl crate::ports::Browser for FakeBrowser {
    fn status(&self) -> crate::ports::BrowserStatus {
        let missing = self.inner.lock().unwrap().missing;
        crate::ports::BrowserStatus {
            installed: !missing,
            version: (!missing).then(|| "fake".to_string()),
            path: (!missing).then(|| "/fake/chrome".to_string()),
        }
    }
    fn capture(&self, shot: &crate::ports::BrowserShot) -> Result<Vec<u8>, EngineError> {
        let mut s = self.inner.lock().unwrap();
        if s.missing {
            return Err(EngineError::Environment("the browser is not installed.".into()));
        }
        for r in &shot.login {
            s.logins.push(format!("{} {} {}", r.method, r.url, r.body.clone().unwrap_or_default()));
        }
        s.shots.push(format!("{} {} {}", shot.url, shot.theme, shot.viewport));
        if let Some(why) = s.error.clone() {
            return Err(EngineError::Invalid(why));
        }
        let mut png = b"\x89PNG\r\n\x1a\n".to_vec();
        png.extend(format!("browser {} {}", shot.url, shot.theme).bytes());
        Ok(png)
    }
}

/// Fake database ids differ from issue numbers, so a write that passes the wrong one fails.
const DATABASE_ID_OFFSET: u64 = 5000;

/// A fake GitHub repo: issues, labels, ETags and a log of writes. Methods that are not part
/// of the [`GitHub`] port act as "someone else on GitHub" (the phone, the web UI).
pub struct FakeGitHub {
    inner: Mutex<FakeRepo>,
    /// Other repos read beside this one (`for_repo`), each with its own issues and writes.
    others: Mutex<std::collections::BTreeMap<String, Arc<FakeGitHub>>>,
}

struct FakeRepo {
    signed_in: bool,
    connected: Option<String>,
    issues: Vec<RemoteIssue>,
    /// Bumped on every change; the ETag is derived from it.
    version: u64,
    full_fetches: usize,
    writes: Vec<String>,
    fail_writes: bool,
    fail_listing: bool,
    /// Issues and pull requests share one number space, as on GitHub.
    next_number: CardId,
    pull_requests: Vec<FakePr>,
    pushes: Vec<(String, String)>,
    reject_uploads: bool,
    fail_push: bool,
    merge_refusal: Option<String>,
    fail_close: bool,
    /// Numbers handed out before any repo is connected (the real adapter's counter file).
    local_counter: CardId,
    local_numbers: bool,
    /// Added to every database id this repo hands out.
    id_salt: u64,
    repos: Vec<RepoSummary>,
    repo_listing_failure: Option<String>,
    pr_comments: Vec<(u64, PrComment)>,
    created_repos: Vec<(String, bool)>,
    first_commits: Vec<(String, String, Vec<String>)>,
}

/// The commit every fake worktree is at, and every fake pull request until a test says otherwise.
pub const FAKE_HEAD: &str = "1111111111111111111111111111111111111111";

/// A pull request as the fake GitHub holds it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FakePr {
    pub number: u64,
    pub url: String,
    pub title: String,
    pub body: String,
    pub head: String,
    pub base: String,
    pub draft: bool,
    /// Names of the images GitHub accepted, across all calls.
    pub uploaded: Vec<String>,
    /// How many times the body was replaced.
    pub edits: u32,
    pub merged: bool,
    /// Closed without merging.
    pub closed: bool,
    /// `squash`, `merge` or `rebase`, as the board asked for it.
    pub merge_method: Option<String>,
    pub head_commit: String,
    pub ci: crate::ports::CiState,
    pub review: crate::ports::ReviewState,
}

impl Default for FakeGitHub {
    fn default() -> Self {
        Self {
            inner: Mutex::new(FakeRepo {
                signed_in: true,
                connected: None,
                issues: vec![],
                version: 1,
                full_fetches: 0,
                writes: vec![],
                fail_writes: false,
                fail_listing: false,
                next_number: 1,
                pull_requests: vec![],
                pushes: vec![],
                reject_uploads: false,
                fail_push: false,
                merge_refusal: None,
                fail_close: false,
                local_counter: 0,
                local_numbers: false,
                id_salt: 0,
                repos: vec![],
                repo_listing_failure: None,
                pr_comments: vec![],
                created_repos: vec![],
                first_commits: vec![],
            }),
            others: Mutex::default(),
        }
    }
}

impl FakeGitHub {
    /// Another repo of the same login, with issues of its own. The engine reaches it through
    /// `for_repo`; a test files and reads its issues here.
    pub fn repo(&self, name: &str) -> Arc<FakeGitHub> {
        let signed_in = self.inner.lock().unwrap().signed_in;
        let mut others = self.others.lock().unwrap();
        others
            .entry(name.to_string())
            .or_insert_with(|| {
                let one = FakeGitHub::default();
                {
                    let mut r = one.inner.lock().unwrap();
                    r.connected = Some(name.to_string());
                    r.signed_in = signed_in;
                    // Database ids differ between repos, as on GitHub.
                    r.id_salt = others_salt(name);
                }
                Arc::new(one)
            })
            .clone()
    }

    /// Before a repo is connected, `create_issue` hands out numbers from a local counter
    /// without filing anything, as the real adapter does (its `issue-counter` file).
    pub fn local_issue_numbers(&self, on: bool) {
        self.inner.lock().unwrap().local_numbers = on;
    }
    pub fn sign_out(&self) {
        self.inner.lock().unwrap().signed_in = false;
    }
    pub fn fail_writes(&self, fail: bool) {
        self.inner.lock().unwrap().fail_writes = fail;
    }
    pub fn fail_listing(&self, fail: bool) {
        self.inner.lock().unwrap().fail_listing = fail;
    }
    /// GitHub refuses every image upload from now on (the pull request is still made).
    pub fn reject_uploads(&self, reject: bool) {
        self.inner.lock().unwrap().reject_uploads = reject;
    }
    pub fn fail_push(&self, fail: bool) {
        self.inner.lock().unwrap().fail_push = fail;
    }
    /// GitHub refuses every merge with this message (branch protection, a failing check).
    pub fn refuse_merge(&self, message: &str) {
        self.inner.lock().unwrap().merge_refusal = Some(message.to_string());
    }
    /// GitHub stops refusing merges.
    pub fn allow_merge(&self) {
        self.inner.lock().unwrap().merge_refusal = None;
    }
    /// Closing an issue fails from now on (GitHub did not answer), while everything else works.
    pub fn fail_close(&self, fail: bool) {
        self.inner.lock().unwrap().fail_close = fail;
    }
    /// Someone comments on a pull request; `trusted` means they can write to the repo.
    pub fn comment_on_pr(&self, number: u64, author: &str, text: &str, trusted: bool) {
        let mut r = self.inner.lock().unwrap();
        let id = format!("c{}", r.pr_comments.len() + 1);
        r.pr_comments.push((number, PrComment { id, author: author.into(), text: text.into(), trusted, path: None }));
    }
    /// The repos the founder can see on GitHub, in the order GitHub lists them.
    pub fn set_repos(&self, repos: Vec<RepoSummary>) {
        self.inner.lock().unwrap().repos = repos;
    }
    /// Listing repos fails with this message (a rate limit, no answer) until cleared.
    pub fn fail_repo_listing(&self, message: Option<&str>) {
        self.inner.lock().unwrap().repo_listing_failure = message.map(String::from);
    }
    /// Repos the board made: name and whether private, in order.
    pub fn created_repos(&self) -> Vec<(String, bool)> {
        self.inner.lock().unwrap().created_repos.clone()
    }
    /// First commits pushed to a new repo: repo, folder and the files, in order.
    pub fn first_commits(&self) -> Vec<(String, String, Vec<String>)> {
        self.inner.lock().unwrap().first_commits.clone()
    }
    /// Pushes the board made: worktree and branch, in order.
    pub fn pushes(&self) -> Vec<(String, String)> {
        self.inner.lock().unwrap().pushes.clone()
    }
    pub fn pull_requests(&self) -> Vec<FakePr> {
        self.inner.lock().unwrap().pull_requests.clone()
    }
    pub fn pull_request(&self, number: u64) -> FakePr {
        self.pull_requests().into_iter().find(|p| p.number == number).expect("no such pull request")
    }
    /// Someone files an issue on GitHub; returns its number.
    /// Someone closes or reopens an issue on GitHub.
    pub fn set_issue_state(&self, number: CardId, state: crate::IssueState) {
        let mut r = self.inner.lock().unwrap();
        r.issues.iter_mut().filter(|i| i.number == number).for_each(|i| i.state = state);
        r.version += 1;
    }
    pub fn file_issue(&self, title: &str, body: &str, labels: &[&str]) -> CardId {
        let mut r = self.inner.lock().unwrap();
        r.version += 1;
        let number = r.next_number;
        r.next_number += 1;
        let id = DATABASE_ID_OFFSET + r.id_salt + number;
        r.issues.push(RemoteIssue {
            number,
            id,
            parent: None,
            blocked_by: vec![],
            title: title.into(),
            body: body.into(),
            labels: labels.iter().map(|l| l.to_string()).collect(),
            state: IssueState::Open,
            not_planned: false,
        });
        number
    }
    /// Someone changes a pull request on GitHub's side.
    pub fn edit_pull(&self, number: u64, f: impl FnOnce(&mut FakePr)) {
        let mut r = self.inner.lock().unwrap();
        r.version += 1;
        f(r.pull_requests.iter_mut().find(|p| p.number == number).expect("no such pull request"));
    }
    /// A change GitHub does not report as one, such as a renamed label.
    pub fn edit_quietly(&self, number: CardId, f: impl FnOnce(&mut RemoteIssue)) {
        let mut r = self.inner.lock().unwrap();
        f(r.issues.iter_mut().find(|i| i.number == number).expect("no such issue"));
    }
    /// Edit an issue on GitHub's side.
    pub fn edit(&self, number: CardId, f: impl FnOnce(&mut RemoteIssue)) {
        let mut r = self.inner.lock().unwrap();
        r.version += 1;
        f(r.issues.iter_mut().find(|i| i.number == number).expect("no such issue"));
    }
    pub fn issue(&self, number: CardId) -> RemoteIssue {
        let r = self.inner.lock().unwrap();
        r.issues.iter().find(|i| i.number == number).expect("no such issue").clone()
    }
    /// Someone makes `child` a sub-issue of `parent` on GitHub.
    pub fn link_sub_issue(&self, parent: CardId, child: CardId) {
        self.edit(child, |i| i.parent = Some(parent));
    }
    /// Someone marks `issue` as blocked by `blocker` on GitHub.
    pub fn block(&self, issue: CardId, blocker: CardId) {
        self.edit(issue, |i| i.blocked_by.push(blocker));
    }
    pub fn database_id(&self, number: CardId) -> u64 {
        self.issue(number).id
    }
    pub fn parent_of(&self, number: CardId) -> Option<CardId> {
        self.issue(number).parent
    }
    /// The repo the engine connected to.
    pub fn connected_repo(&self) -> Option<String> {
        self.inner.lock().unwrap().connected.clone()
    }
    /// Number of list requests that returned data (not 304).
    pub fn full_fetches(&self) -> usize {
        self.inner.lock().unwrap().full_fetches
    }
    /// Writes the engine sent, in order, e.g. `remove_label #3 inbox`.
    pub fn writes(&self) -> Vec<String> {
        self.inner.lock().unwrap().writes.clone()
    }

    fn write(
        &self,
        number: CardId,
        line: String,
        apply: impl FnOnce(&mut RemoteIssue),
    ) -> Result<(), EngineError> {
        let mut r = self.inner.lock().unwrap();
        if r.fail_writes {
            return Err(EngineError::GitHub("GitHub did not answer".into()));
        }
        r.writes.push(line);
        r.version += 1;
        let issue = r.issues.iter_mut().find(|i| i.number == number).expect("no such issue");
        apply(issue);
        Ok(())
    }
}

fn others_salt(name: &str) -> u64 {
    1_000_000 * name.bytes().fold(7u64, |a, b| a.wrapping_mul(31).wrapping_add(b as u64) % 9_000 + 1)
}

impl GitHub for FakeGitHub {
    fn for_repo(&self, repo: &str) -> Result<Arc<dyn GitHub>, EngineError> {
        if !self.inner.lock().unwrap().signed_in {
            return Err(EngineError::GitHub(NOT_SIGNED_IN.into()));
        }
        Ok(self.repo(repo))
    }
    fn list_repos(&self, query: Option<&str>) -> Result<Vec<RepoSummary>, EngineError> {
        let r = self.inner.lock().unwrap();
        if !r.signed_in {
            return Err(EngineError::GitHub(NOT_SIGNED_IN.into()));
        }
        if let Some(m) = &r.repo_listing_failure {
            return Err(EngineError::GitHub(m.clone()));
        }
        Ok(filter_repos(r.repos.clone(), query))
    }
    fn cli_login(&self) -> Option<String> {
        self.inner.lock().unwrap().signed_in.then(|| "gh-user".to_string())
    }
    fn create_repo(&self, name: &str, private: bool) -> Result<RepoSummary, EngineError> {
        let mut r = self.inner.lock().unwrap();
        if !r.signed_in {
            return Err(EngineError::GitHub(NOT_SIGNED_IN.into()));
        }
        if r.fail_writes {
            return Err(EngineError::GitHub("GitHub did not answer".into()));
        }
        let full = format!("gh-user/{name}");
        if r.repos.iter().any(|x| x.full_name == full) {
            return Err(EngineError::GitHub(format!("{full} already exists")));
        }
        let made = RepoSummary {
            full_name: full,
            description: None,
            private,
            default_branch: "main".into(),
            updated_at: "2026-01-01T00:00:00Z".into(),
            permission: crate::ports::RepoPermission::Admin,
            archived: false,
        };
        r.repos.push(made.clone());
        r.created_repos.push((name.to_string(), private));
        Ok(made)
    }
    fn publish_first_commit(&self, repo: &str, folder: &str, paths: &[String], _message: &str) -> Result<(), EngineError> {
        let mut r = self.inner.lock().unwrap();
        if r.fail_push {
            return Err(EngineError::GitHub("could not push the first commit".into()));
        }
        r.first_commits.push((repo.to_string(), folder.to_string(), paths.to_vec()));
        Ok(())
    }
    fn open_files_pull_request(&self, _repo: &str, folder: &str, paths: &[String], spec: &PrSpec) -> Result<PrOutcome, EngineError> {
        let mut r = self.inner.lock().unwrap();
        if spec.head == spec.base {
            return Err(EngineError::GitHub(format!("refusing to push {}: it is the default branch", spec.base)));
        }
        if r.fail_push {
            return Err(EngineError::GitHub("could not push the branch".into()));
        }
        if r.fail_writes {
            return Err(EngineError::GitHub("GitHub did not answer".into()));
        }
        r.pushes.push((folder.to_string(), spec.head.clone()));
        let number = r.next_number;
        r.next_number += 1;
        let url = format!("https://github.com/fake/repo/pull/{number}");
        let body = format!("{}\n\nFiles:\n{}", spec.body, paths.join("\n"));
        r.pull_requests.push(FakePr {
            number,
            url: url.clone(),
            title: spec.title.clone(),
            body,
            head: spec.head.clone(),
            base: spec.base.clone(),
            draft: false,
            uploaded: vec![],
            edits: 0,
            merged: false,
            closed: false,
            merge_method: None,
            head_commit: FAKE_HEAD.into(),
            ci: crate::ports::CiState::Clear,
            review: crate::ports::ReviewState::Clear,
        });
        Ok(PrOutcome { number, url, rejected: vec![] })
    }
    fn connect(&self, repo: &str) -> Result<(), EngineError> {
        let mut r = self.inner.lock().unwrap();
        if !r.signed_in {
            return Err(EngineError::GitHub(NOT_SIGNED_IN.into()));
        }
        r.connected = Some(repo.to_string());
        Ok(())
    }
    fn create_issue(&self, title: &str) -> Result<CardId, EngineError> {
        {
            let mut r = self.inner.lock().unwrap();
            if r.connected.is_none() && r.local_numbers {
                r.local_counter += 1;
                return Ok(r.local_counter);
            }
        }
        Ok(self.file_issue(title, "", &[]))
    }
    fn list_issues(&self, etag: Option<&str>) -> Result<IssueList, EngineError> {
        let mut r = self.inner.lock().unwrap();
        if r.fail_listing {
            return Err(EngineError::GitHub("GitHub did not answer".into()));
        }
        let current = format!("v{}", r.version);
        if etag == Some(current.as_str()) {
            return Ok(IssueList::NotModified);
        }
        r.full_fetches += 1;
        let pulls = r
            .pull_requests
            .iter()
            .map(|p| RemotePull {
                number: p.number,
                title: p.title.clone(),
                draft: p.draft,
                state: match (p.merged, p.closed) {
                    (true, _) => PullState::Merged,
                    (_, true) => PullState::Closed,
                    _ => PullState::Open,
                },
            })
            .collect();
        Ok(IssueList::Modified { etag: Some(current), issues: r.issues.clone(), pulls })
    }
    fn add_label(&self, issue: CardId, label: &str) -> Result<(), EngineError> {
        let l = label.to_string();
        self.write(issue, format!("add_label #{issue} {label}"), move |i| {
            if !i.labels.contains(&l) {
                i.labels.push(l)
            }
        })
    }
    fn remove_label(&self, issue: CardId, label: &str) -> Result<(), EngineError> {
        self.write(issue, format!("remove_label #{issue} {label}"), |i| {
            i.labels.retain(|x| x != label)
        })
    }
    fn set_body(&self, issue: CardId, body: &str) -> Result<(), EngineError> {
        self.write(issue, format!("set_body #{issue}"), |i| i.body = body.to_string())
    }
    fn add_sub_issue(&self, parent: CardId, child_id: u64) -> Result<(), EngineError> {
        let mut r = self.inner.lock().unwrap();
        if r.fail_writes {
            return Err(EngineError::GitHub("GitHub did not answer".into()));
        }
        if !r.issues.iter().any(|i| i.number == parent) {
            return Err(EngineError::GitHub(format!("no issue #{parent}")));
        }
        let Some(child) = r.issues.iter_mut().find(|i| i.id == child_id) else {
            return Err(EngineError::GitHub(format!("no issue has database id {child_id}")));
        };
        child.parent = Some(parent);
        r.writes.push(format!("add_sub_issue #{parent} <- id {child_id}"));
        r.version += 1;
        Ok(())
    }
    fn add_blocked_by(&self, issue: CardId, blocker_id: u64) -> Result<(), EngineError> {
        let mut r = self.inner.lock().unwrap();
        if r.fail_writes {
            return Err(EngineError::GitHub("GitHub did not answer".into()));
        }
        let Some(blocker) = r.issues.iter().find(|i| i.id == blocker_id).map(|i| i.number) else {
            return Err(EngineError::GitHub(format!("no issue has database id {blocker_id}")));
        };
        let Some(target) = r.issues.iter_mut().find(|i| i.number == issue) else {
            return Err(EngineError::GitHub(format!("no issue #{issue}")));
        };
        if !target.blocked_by.contains(&blocker) {
            target.blocked_by.push(blocker);
        }
        r.writes.push(format!("add_blocked_by #{issue} <- id {blocker_id}"));
        r.version += 1;
        Ok(())
    }
    fn push_branch(&self, worktree: &str, branch: &str) -> Result<(), EngineError> {
        let mut r = self.inner.lock().unwrap();
        if r.fail_push {
            return Err(EngineError::GitHub("could not push the branch".into()));
        }
        r.pushes.push((worktree.to_string(), branch.to_string()));
        Ok(())
    }
    fn create_draft_pr(&self, spec: &PrSpec) -> Result<PrOutcome, EngineError> {
        let mut r = self.inner.lock().unwrap();
        if r.fail_writes {
            return Err(EngineError::GitHub("GitHub did not answer".into()));
        }
        let number = r.next_number;
        r.next_number += 1;
        r.pull_requests.push(FakePr {
            number,
            url: format!("https://github.com/fake/repo/pull/{number}"),
            title: spec.title.clone(),
            body: String::new(),
            head: spec.head.clone(),
            base: spec.base.clone(),
            draft: true,
            uploaded: vec![],
            edits: 0,
            merged: false,
            closed: false,
            merge_method: None,
            head_commit: FAKE_HEAD.into(),
            ci: crate::ports::CiState::Clear,
            review: crate::ports::ReviewState::Clear,
        });
        let url = r.pull_requests.last().unwrap().url.clone();
        let rejected = Self::apply_body(&mut r, number, spec);
        Ok(PrOutcome { number, url, rejected })
    }
    fn update_pr(&self, number: u64, spec: &PrSpec) -> Result<PrOutcome, EngineError> {
        let mut r = self.inner.lock().unwrap();
        if r.fail_writes {
            return Err(EngineError::GitHub("GitHub did not answer".into()));
        }
        let Some(pr) = r.pull_requests.iter_mut().find(|p| p.number == number) else {
            return Err(EngineError::GitHub(format!("no pull request #{number}")));
        };
        pr.edits += 1;
        let url = pr.url.clone();
        let rejected = Self::apply_body(&mut r, number, spec);
        Ok(PrOutcome { number, url, rejected })
    }
    fn merge_pr(&self, number: u64, method: MergeMethod) -> Result<(), EngineError> {
        let mut r = self.inner.lock().unwrap();
        if let Some(message) = r.merge_refusal.clone() {
            return Err(EngineError::GitHub(message));
        }
        let Some(pr) = r.pull_requests.iter_mut().find(|p| p.number == number) else {
            return Err(EngineError::GitHub(format!("no pull request #{number}")));
        };
        if pr.merged {
            return Err(EngineError::GitHub(format!("pull request #{number} is already merged")));
        }
        pr.merged = true;
        pr.draft = false;
        pr.merge_method = Some(method.as_str().to_string());
        Ok(())
    }
    fn merge_pr_at(&self, number: u64, method: MergeMethod, head: &str) -> Result<(), EngineError> {
        let pr = self.pull_request(number);
        if pr.draft {
            return Err(EngineError::GitHub("Pull Request is still a draft".into()));
        }
        if pr.head_commit != head {
            return Err(EngineError::GitHub("Head branch was modified. Review and try the merge again.".into()));
        }
        self.merge_pr(number, method)
    }
    fn pr_look(&self, number: u64) -> Result<crate::ports::PrLook, EngineError> {
        let pr = self.pull_request(number);
        let state = match (pr.merged, pr.closed) {
            (true, _) => crate::ports::PullState::Merged,
            (_, true) => crate::ports::PullState::Closed,
            _ => crate::ports::PullState::Open,
        };
        Ok(crate::ports::PrLook { state, head: pr.head_commit, draft: pr.draft, ci: pr.ci, review: pr.review })
    }
    fn mark_ready(&self, number: u64) -> Result<(), EngineError> {
        self.edit_pull(number, |p| p.draft = false);
        Ok(())
    }
    fn pr_comments(&self, number: u64) -> Result<Vec<PrComment>, EngineError> {
        let r = self.inner.lock().unwrap();
        Ok(r.pr_comments.iter().filter(|(n, _)| *n == number).map(|(_, c)| c.clone()).collect())
    }
    fn reopen_issue(&self, issue: CardId) -> Result<(), EngineError> {
        self.write(issue, format!("reopen_issue #{issue}"), |i| i.state = IssueState::Open)
    }
    fn close_issue(&self, issue: CardId) -> Result<(), EngineError> {
        if self.inner.lock().unwrap().fail_close {
            return Err(EngineError::GitHub("GitHub did not answer".into()));
        }
        self.write(issue, format!("close_issue #{issue}"), |i| i.state = IssueState::Closed)
    }
}

impl FakeGitHub {
    /// Store the body, uploading images unless uploads are refused: each `./name` reference
    /// becomes a hosted asset link, as `gh --attach` rewrites it.
    fn apply_body(r: &mut FakeRepo, number: u64, spec: &PrSpec) -> Vec<String> {
        let reject = r.reject_uploads;
        let mut body = spec.body.clone();
        let mut rejected = vec![];
        let mut accepted = vec![];
        for a in &spec.attachments {
            if reject {
                rejected.push(a.name.clone());
            } else {
                body = body.replace(&format!("./{}", a.name), &format!("https://github.com/user-attachments/assets/{}", a.name));
                accepted.push(a.name.clone());
            }
        }
        let pr = r.pull_requests.iter_mut().find(|p| p.number == number).unwrap();
        pr.body = body;
        pr.uploaded.extend(accepted);
        rejected
    }
}

pub struct InMemoryStore {
    pub saved: Mutex<BoardState>,
}
/// An empty board of this version: what a test puts in it is not an old board to bring up to date.
impl Default for InMemoryStore {
    fn default() -> Self {
        Self { saved: Mutex::new(BoardState { version: crate::BOARD_VERSION, ..Default::default() }) }
    }
}
impl Store for InMemoryStore {
    fn load(&self) -> Result<BoardState, EngineError> {
        Ok(self.saved.lock().unwrap().clone())
    }
    fn save(&self, state: &BoardState) -> Result<(), EngineError> {
        *self.saved.lock().unwrap() = state.clone();
        Ok(())
    }
}

/// Factories in memory. The old single board is the `InMemoryStore` it is built on, so a test
/// saves a board there as the app did before Factories.
pub struct InMemoryFactoryStore {
    legacy: Arc<InMemoryStore>,
    index: Mutex<Option<crate::FactoryIndex>>,
    boards: Mutex<BTreeMap<String, Arc<InMemoryStore>>>,
    proofs: Mutex<BTreeMap<String, Arc<InMemoryProofFolder>>>,
}
impl InMemoryFactoryStore {
    pub fn new(legacy: Arc<InMemoryStore>) -> Self {
        Self { legacy, index: Mutex::default(), boards: Mutex::default(), proofs: Mutex::default() }
    }
    /// The proof folder a Factory other than the first keeps, for assertions.
    pub fn proof_of(&self, id: &str) -> Arc<InMemoryProofFolder> {
        self.proofs.lock().unwrap().entry(id.to_string()).or_default().clone()
    }
    fn slot(&self, id: &str) -> Arc<InMemoryStore> {
        self.boards.lock().unwrap().entry(id.to_string()).or_default().clone()
    }
    /// What one Factory has saved, for assertions.
    pub fn board_of(&self, id: &str) -> BoardState {
        self.slot(id).saved.lock().unwrap().clone()
    }
}
impl crate::ports::FactoryStore for InMemoryFactoryStore {
    fn load_index(&self) -> Result<Option<crate::FactoryIndex>, EngineError> {
        Ok(self.index.lock().unwrap().clone())
    }
    fn save_index(&self, index: &crate::FactoryIndex) -> Result<(), EngineError> {
        *self.index.lock().unwrap() = Some(index.clone());
        Ok(())
    }
    fn board(&self, id: &str) -> Arc<dyn Store> {
        self.slot(id)
    }
    fn load_legacy(&self) -> Result<Option<BoardState>, EngineError> {
        let saved = self.legacy.saved.lock().unwrap().clone();
        Ok((saved != BoardState { version: crate::BOARD_VERSION, ..Default::default() }).then_some(saved))
    }
    fn proof(&self, id: &str) -> Option<Arc<dyn crate::ports::ProofFolder>> {
        (id != crate::FIRST_FACTORY_ID).then(|| self.proof_of(id) as Arc<dyn crate::ports::ProofFolder>)
    }
    fn remove(&self, id: &str) -> Result<(), EngineError> {
        self.boards.lock().unwrap().remove(id);
        if id != crate::FIRST_FACTORY_ID {
            self.proofs.lock().unwrap().remove(id);
        }
        Ok(())
    }
}

pub struct FixedClock(pub u64);
impl Clock for FixedClock {
    fn now_unix(&self) -> u64 {
        self.0
    }
}

#[derive(Default)]
pub struct InMemoryProofFolder {
    files: Mutex<BTreeMap<(CardId, u32), BTreeMap<String, Vec<u8>>>>,
}
impl InMemoryProofFolder {
    /// A stored file as text, for assertions.
    pub fn text(&self, card: CardId, run: u32, name: &str) -> Option<String> {
        self.files
            .lock()
            .unwrap()
            .get(&(card, run))
            .and_then(|m| m.get(name))
            .map(|b| String::from_utf8_lossy(b).into_owned())
    }
    /// A stored file's bytes, for assertions.
    pub fn bytes(&self, card: CardId, run: u32, name: &str) -> Option<Vec<u8>> {
        self.files.lock().unwrap().get(&(card, run)).and_then(|m| m.get(name)).cloned()
    }
    /// Every file of every card and run, as `card/run/name`.
    pub fn everything(&self) -> Vec<String> {
        self.files
            .lock()
            .unwrap()
            .iter()
            .flat_map(|((c, r), m)| m.keys().map(move |n| format!("{c}/{r}/{n}")))
            .collect()
    }
}
impl ProofFolder for InMemoryProofFolder {
    fn write(&self, card: CardId, run: u32, name: &str, bytes: &[u8]) -> Result<(), EngineError> {
        self.files.lock().unwrap().entry((card, run)).or_default().insert(name.into(), bytes.to_vec());
        Ok(())
    }
    fn read(&self, card: CardId, run: u32, name: &str) -> Result<Option<Vec<u8>>, EngineError> {
        Ok(self.files.lock().unwrap().get(&(card, run)).and_then(|m| m.get(name)).cloned())
    }
    fn list(&self, card: CardId, run: u32) -> Result<Vec<String>, EngineError> {
        Ok(self.files.lock().unwrap().get(&(card, run)).map(|m| m.keys().cloned().collect()).unwrap_or_default())
    }
    fn runs(&self, card: CardId) -> Result<Vec<u32>, EngineError> {
        Ok(self.files.lock().unwrap().keys().filter(|(c, _)| *c == card).map(|(_, r)| *r).collect())
    }
    fn local_path(&self, card: CardId, run: u32, name: &str) -> Option<String> {
        self.files.lock().unwrap().get(&(card, run))?.contains_key(name).then(|| format!("/fake-proof/card-{card}/run-{run}/{name}"))
    }
    fn local_root(&self) -> Option<String> {
        Some("/fake-proof".into())
    }
}

/// An in-memory repo. Paths are relative to the repo root; the repo path is ignored, so a
/// fake holds one repo.
#[derive(Default)]
pub struct FakeRepoFiles {
    files: Mutex<BTreeMap<String, String>>,
    /// Files of one folder only, as (folder, path): a Factory with several Codebases.
    scoped: Mutex<BTreeMap<(String, String), String>>,
}
impl FakeRepoFiles {
    /// A file that exists in this folder alone. A folder's own file wins over `put`.
    pub fn put_in(&self, repo: &str, path: &str, text: &str) {
        self.scoped.lock().unwrap().insert((repo.into(), path.into()), text.into());
    }
    fn own(&self, repo: &str, path: &str) -> Option<String> {
        self.scoped.lock().unwrap().get(&(repo.to_string(), path.to_string())).cloned()
    }
    pub fn put(&self, path: &str, text: &str) {
        self.files.lock().unwrap().insert(path.into(), text.into());
    }
    pub fn get(&self, path: &str) -> Option<String> {
        self.files.lock().unwrap().get(path).cloned()
    }
    /// Every file path in the fake repo.
    pub fn list_all(&self) -> Vec<String> {
        self.files.lock().unwrap().keys().cloned().collect()
    }
}
impl RepoFiles for FakeRepoFiles {
    fn exists(&self, repo: &str, path: &str) -> Result<bool, EngineError> {
        if self.own(repo, path).is_some() {
            return Ok(true);
        }
        let prefix = format!("{path}/");
        Ok(self.files.lock().unwrap().keys().any(|k| k == path || k.starts_with(&prefix)))
    }
    fn read(&self, repo: &str, path: &str) -> Result<Option<String>, EngineError> {
        Ok(self.own(repo, path).or_else(|| self.get(path)))
    }
    fn list(&self, _repo: &str, dir: &str) -> Result<Vec<String>, EngineError> {
        let prefix = format!("{dir}/");
        Ok(self
            .files
            .lock()
            .unwrap()
            .keys()
            .filter_map(|k| k.strip_prefix(&prefix))
            .filter(|rest| !rest.contains('/'))
            .map(String::from)
            .collect())
    }
    fn write(&self, _repo: &str, path: &str, text: &str) -> Result<(), EngineError> {
        self.put(path, text);
        Ok(())
    }
    fn list_dirs(&self, _repo: &str, dir: &str) -> Result<Vec<String>, EngineError> {
        let prefix = format!("{dir}/");
        let mut out: Vec<String> = self
            .files
            .lock()
            .unwrap()
            .keys()
            .filter_map(|k| k.strip_prefix(&prefix))
            .filter_map(|rest| rest.split_once('/').map(|(d, _)| d.to_string()))
            .collect();
        out.dedup();
        Ok(out)
    }
    fn remove_dir(&self, _repo: &str, path: &str) -> Result<(), EngineError> {
        let prefix = format!("{path}/");
        self.files.lock().unwrap().retain(|k, _| !k.starts_with(&prefix));
        Ok(())
    }
}

/// Skills "installed on this machine": `put` adds one to a place.
#[derive(Default)]
pub struct FakeInstalledSkills {
    entries: Mutex<Vec<(crate::ports::InstalledEntry, BTreeMap<String, String>)>>,
}
impl FakeInstalledSkills {
    /// A skill named `name` found in `source`, invoked by its name, with these files.
    pub fn put(&self, source: &str, name: &str, files: &[(&str, &str)]) {
        self.put_as(source, name, name, files);
    }
    /// The same, invoked as `invoked_as` (for example `plugin:name`).
    pub fn put_as(&self, source: &str, name: &str, invoked_as: &str, files: &[(&str, &str)]) {
        let mut e = self.entries.lock().unwrap();
        let id = format!("{source}/{name}#{}", e.len());
        e.push((
            crate::ports::InstalledEntry { id, source: source.into(), name: name.into(), invoked_as: invoked_as.into() },
            files.iter().map(|(p, t)| (p.to_string(), t.to_string())).collect(),
        ));
    }
}
impl crate::ports::InstalledSkills for FakeInstalledSkills {
    fn list(&self) -> Result<Vec<crate::ports::InstalledEntry>, EngineError> {
        Ok(self.entries.lock().unwrap().iter().map(|(e, _)| e.clone()).collect())
    }
    fn files(&self, id: &str) -> Result<Vec<String>, EngineError> {
        Ok(self.entries.lock().unwrap().iter().find(|(e, _)| e.id == id).map(|(_, f)| f.keys().cloned().collect()).unwrap_or_default())
    }
    fn read(&self, id: &str, path: &str) -> Result<Option<String>, EngineError> {
        Ok(self.entries.lock().unwrap().iter().find(|(e, _)| e.id == id).and_then(|(_, f)| f.get(path).cloned()))
    }
}

/// Pretend project folders. Every folder is a Git repository unless `set_folder` says otherwise;
/// a folder not named does not exist only after `set_folder(.., ..)` has been used for others.
#[derive(Default)]
pub struct FakeCardFolders {
    inner: Mutex<FakeFolderState>,
}

#[derive(Default)]
struct FakeFolderState {
    /// Folders that exist and whether each is a Git repository. Empty: any folder is a Git repo.
    projects: BTreeMap<String, bool>,
    created: Vec<String>,
    files: BTreeMap<(String, String), Vec<u8>>,
    /// What each Card folder holds (one text stands for every file).
    content: BTreeMap<String, String>,
    /// Kept versions per folder, oldest first: (version, content).
    versions: BTreeMap<String, Vec<(crate::FolderVersion, String)>>,
    saved: usize,
}

impl FakeCardFolders {
    /// Make `project` exist, as a Git repository or not. Once any is set, unnamed folders do not exist.
    pub fn set_folder(&self, project: &str, git: bool) {
        self.inner.lock().unwrap().projects.insert(project.into(), git);
    }
    /// Put a file in a Card's folder.
    pub fn put_file(&self, folder: &str, name: &str, text: &str) {
        self.inner.lock().unwrap().files.insert((folder.into(), name.into()), text.as_bytes().to_vec());
    }

    /// Pretend the agent (or a person) left the Card folder holding `text`.
    pub fn set_content(&self, folder: &str, text: &str) {
        self.inner.lock().unwrap().content.insert(folder.into(), text.into());
    }
    /// What the Card folder holds now (empty when nothing was written).
    pub fn content(&self, folder: &str) -> String {
        self.inner.lock().unwrap().content.get(folder).cloned().unwrap_or_default()
    }

    /// Make `file` appear in `folder`.
    pub fn add_file(&self, folder: &str, file: &str) {
        self.inner.lock().unwrap().files.insert((folder.into(), file.into()), Vec::new());
    }

    /// A file's text, when it is there.
    pub fn file(&self, folder: &str, name: &str) -> Option<String> {
        let s = self.inner.lock().unwrap();
        s.files.get(&(folder.to_string(), name.to_string())).map(|b| String::from_utf8_lossy(b).into_owned())
    }
    /// How many files were copied between folders.
    pub fn saved_count(&self) -> usize {
        self.inner.lock().unwrap().saved
    }
    /// Card folders made, in order.
    pub fn created(&self) -> Vec<String> {
        self.inner.lock().unwrap().created.clone()
    }
}

impl crate::ports::CardFolders for FakeCardFolders {
    fn is_git_repo(&self, project: &str) -> Result<bool, EngineError> {
        let s = self.inner.lock().unwrap();
        if s.projects.is_empty() {
            return Ok(true);
        }
        s.projects.get(project).copied().ok_or_else(|| {
            EngineError::Invalid(format!("{project} is not a folder on this computer. Fix: choose a folder that exists."))
        })
    }
    fn create(&self, folder: &str) -> Result<(), EngineError> {
        let mut s = self.inner.lock().unwrap();
        if !s.created.iter().any(|f| f == folder) {
            s.created.push(folder.into());
        }
        Ok(())
    }
    fn read_file(&self, folder: &str, name: &str) -> Result<Option<Vec<u8>>, EngineError> {
        Ok(self.inner.lock().unwrap().files.get(&(folder.to_string(), name.to_string())).cloned())
    }

    fn snapshot(&self, folder: &str, at: u64, label: &str) -> Result<Option<crate::FolderVersion>, EngineError> {
        let mut s = self.inner.lock().unwrap();
        let now = s.content.get(folder).cloned().unwrap_or_default();
        let list = s.versions.entry(folder.into()).or_default();
        if list.last().map_or(now.is_empty(), |(_, c)| *c == now) {
            return Ok(None);
        }
        let v = crate::FolderVersion { id: format!("v{}", list.len() + 1), at, label: label.into() };
        list.push((v.clone(), now));
        Ok(Some(v))
    }
    fn versions(&self, folder: &str) -> Result<Vec<crate::FolderVersion>, EngineError> {
        let s = self.inner.lock().unwrap();
        Ok(s.versions.get(folder).map(|l| l.iter().rev().map(|(v, _)| v.clone()).collect()).unwrap_or_default())
    }
    fn restore(&self, folder: &str, id: &str) -> Result<(), EngineError> {
        let mut s = self.inner.lock().unwrap();
        let text = s
            .versions
            .get(folder)
            .and_then(|l| l.iter().find(|(v, _)| v.id == id))
            .map(|(_, c)| c.clone())
            .ok_or_else(|| EngineError::Invalid(format!("there is no version {id}")))?;
        s.content.insert(folder.into(), text);
        Ok(())
    }

    fn list_files(&self, folder: &str) -> Result<Vec<String>, EngineError> {
        let s = self.inner.lock().unwrap();
        Ok(s.files.keys().filter(|(f, _)| f == folder).map(|(_, n)| n.clone()).collect())
    }
    fn has_file(&self, folder: &str, file: &str) -> Result<bool, EngineError> {
        Ok(self.file(folder, file).is_some())
    }
    fn copy_file(&self, from: &str, to: &str, file: &str) -> Result<(), EngineError> {
        let mut s = self.inner.lock().unwrap();
        let content = s.files.get(&(from.to_string(), file.to_string())).cloned().unwrap_or_default();
        s.files.insert((to.to_string(), file.to_string()), content);
        s.saved += 1;
        Ok(())
    }
}

/// All fakes wired together; keep the concrete handles to script or inspect them.
pub struct Fakes {
    pub folders: Arc<FakeCardFolders>,
    pub agent: Arc<FakeAgentRunner>,
    pub github: Arc<FakeGitHub>,
    pub store: Arc<InMemoryStore>,
    pub factory_store: Arc<InMemoryFactoryStore>,
    pub proof: Arc<InMemoryProofFolder>,
    pub repo: Arc<FakeRepoFiles>,
    pub installed: Arc<FakeInstalledSkills>,
    pub worktrees: Arc<FakeWorktrees>,
    pub browser: Arc<FakeBrowser>,
    pub auth: Arc<FakeGitHubAuth>,
    pub tokens: Arc<InMemoryTokenStore>,
    pub secrets: Arc<InMemorySecretStore>,
    /// The Source that is not GitHub: what `SourceChoice::Dpaperwork` opens.
    pub tasks: Arc<FakeSource>,
}

impl Fakes {
    pub fn new() -> Self {
        let store: Arc<InMemoryStore> = Arc::default();
        Self {
            folders: Arc::default(),
            agent: Arc::default(),
            github: Arc::default(),
            factory_store: Arc::new(InMemoryFactoryStore::new(store.clone())),
            store,
            proof: Arc::default(),
            repo: Arc::default(),
            installed: Arc::default(),
            worktrees: Arc::default(),
            browser: Arc::default(),
            auth: Arc::default(),
            tokens: Arc::default(),
            secrets: Arc::default(),
            tasks: Arc::default(),
        }
    }

    pub fn ports(&self, now: u64) -> Ports {
        Ports {
            agent: self.agent.clone(),
            github: self.github.clone(),
            store: self.store.clone(),
            clock: Arc::new(FixedClock(now)),
            proof: self.proof.clone(),
            repo: self.repo.clone(),
            installed: self.installed.clone(),
            worktrees: self.worktrees.clone(),
            browser: self.browser.clone(),
            folders: self.folders.clone(),
            auth: self.auth.clone(),
            tokens: self.tokens.clone(),
            secrets: self.secrets.clone(),
            sources: Arc::new(FakeSourceConnector(self.tasks.clone())),
            env_client_id: None,
            before_build: crate::config::BeforeBuild::Off,
        }
    }
}

impl Default for Fakes {
    fn default() -> Self {
        Self::new()
    }
}

/// The token the fake sign-in hands out. Tests search for it in state, events and errors.
pub const FAKE_OAUTH_TOKEN: &str = "gho_fake-oauth-token-for-tests";

/// A scriptable OAuth Device Flow. Polls answer from the script in order; the last answer
/// repeats. Records every client id it was asked with, and never touches a network.
pub struct FakeGitHubAuth {
    inner: Mutex<FakeAuth>,
}

struct FakeAuth {
    device: DeviceCode,
    script: std::collections::VecDeque<TokenPoll>,
    login: String,
    fail_request: Option<String>,
    requests: Vec<(String, String)>,
    polls: usize,
    refresh: Result<Option<TokenGrant>, String>,
    refreshes: Vec<(String, String)>,
}

impl Default for FakeGitHubAuth {
    fn default() -> Self {
        Self {
            inner: Mutex::new(FakeAuth {
                device: DeviceCode {
                    user_code: "WDJB-MJHT".into(),
                    verification_uri: "https://example.test/login/device".into(),
                    device_code: "fake-device-code".into(),
                    interval: 5,
                    expires_in: 900,
                },
                script: [TokenPoll::Token(FAKE_OAUTH_TOKEN.into())].into(),
                login: "octocat".into(),
                fail_request: None,
                requests: vec![],
                polls: 0,
                refresh: Ok(None),
                refreshes: vec![],
            }),
        }
    }
}

impl FakeGitHubAuth {
    /// What the next polls answer, in order.
    pub fn script(&self, polls: Vec<TokenPoll>) {
        self.inner.lock().unwrap().script = polls.into();
    }
    pub fn fail_request(&self, message: &str) {
        self.inner.lock().unwrap().fail_request = Some(message.to_string());
    }
    /// The (client id, scope) of every device-code request.
    pub fn requests(&self) -> Vec<(String, String)> {
        self.inner.lock().unwrap().requests.clone()
    }
    pub fn polls(&self) -> usize {
        self.inner.lock().unwrap().polls
    }
    /// What a refresh answers: a new grant, a refusal (`None`, the default) or a failure.
    pub fn answer_refresh(&self, answer: Result<Option<TokenGrant>, String>) {
        self.inner.lock().unwrap().refresh = answer;
    }
    /// The (client id, refresh token) of every refresh.
    pub fn refreshes(&self) -> Vec<(String, String)> {
        self.inner.lock().unwrap().refreshes.clone()
    }
}

impl GitHubAuth for FakeGitHubAuth {
    fn request_device_code(&self, client_id: &str, scope: &str) -> Result<DeviceCode, EngineError> {
        let mut a = self.inner.lock().unwrap();
        if let Some(m) = &a.fail_request {
            return Err(EngineError::GitHub(m.clone()));
        }
        a.requests.push((client_id.to_string(), scope.to_string()));
        Ok(a.device.clone())
    }
    fn poll_token(&self, _client_id: &str, device_code: &str) -> Result<TokenPoll, EngineError> {
        let mut a = self.inner.lock().unwrap();
        if device_code != a.device.device_code {
            return Err(EngineError::GitHub("unknown device code".into()));
        }
        a.polls += 1;
        Ok(if a.script.len() > 1 { a.script.pop_front().unwrap() } else { a.script[0].clone() })
    }
    fn refresh_token(&self, client_id: &str, refresh_token: &str) -> Result<Option<TokenGrant>, EngineError> {
        let mut a = self.inner.lock().unwrap();
        a.refreshes.push((client_id.to_string(), refresh_token.to_string()));
        a.refresh.clone().map_err(EngineError::GitHub)
    }
    fn user_login(&self, _token: &str) -> Result<String, EngineError> {
        Ok(self.inner.lock().unwrap().login.clone())
    }
}

/// An in-memory token store. `peek` lets a test see what a real store would hold.
#[derive(Default)]
pub struct InMemoryTokenStore {
    inner: Mutex<Option<StoredToken>>,
}

impl InMemoryTokenStore {
    pub fn peek(&self) -> Option<StoredToken> {
        self.inner.lock().unwrap().clone()
    }
}

impl TokenStore for InMemoryTokenStore {
    fn get(&self) -> Result<Option<StoredToken>, EngineError> {
        Ok(self.inner.lock().unwrap().clone())
    }
    fn set(&self, token: &StoredToken) -> Result<(), EngineError> {
        *self.inner.lock().unwrap() = Some(token.clone());
        Ok(())
    }
    fn clear(&self) -> Result<(), EngineError> {
        *self.inner.lock().unwrap() = None;
        Ok(())
    }
}

/// An in-memory keychain for the secrets delivery commands need. `peek` lets a test see what a
/// real keychain would hold.
#[derive(Default)]
pub struct InMemorySecretStore {
    inner: Mutex<std::collections::BTreeMap<String, String>>,
}

impl InMemorySecretStore {
    pub fn peek(&self, name: &str) -> Option<String> {
        self.inner.lock().unwrap().get(name).cloned()
    }
}

impl crate::ports::SecretStore for InMemorySecretStore {
    fn get(&self, name: &str) -> Result<Option<String>, EngineError> {
        Ok(self.inner.lock().unwrap().get(name).cloned())
    }
    fn set(&self, name: &str, value: &str) -> Result<(), EngineError> {
        self.inner.lock().unwrap().insert(name.to_string(), value.to_string());
        Ok(())
    }
    fn remove(&self, name: &str) -> Result<(), EngineError> {
        self.inner.lock().unwrap().remove(name);
        Ok(())
    }
}

/// One Task of the fake second Source.
#[derive(Debug, Clone, Default)]
pub struct FakeItem {
    pub title: String,
    pub body: String,
    pub labels: Vec<String>,
    pub done: bool,
    pub parent: Option<String>,
    pub blocked_by: Vec<String>,
    /// Gone from the list: trashed, or no longer visible to the connected person.
    pub gone: bool,
    pub mine: bool,
    pub automated: bool,
    /// Assigned to a person other than the one connected.
    pub others: bool,
    pub priority: u8,
    pub order: i64,
    pub status: Option<crate::WorkStatus>,
    pub checklist: Vec<String>,
}

#[derive(Debug, Default)]
struct FakeSourceState {
    items: std::collections::BTreeMap<String, FakeItem>,
    sent: Vec<SourceWrite>,
    created: usize,
    refuse: Option<String>,
    opened_with: Vec<(String, String, String)>,
    results: std::collections::BTreeMap<String, Vec<(String, String, Option<String>)>>,
    made: std::collections::BTreeMap<String, String>,
    replies: Vec<SourceReply>,
    replied: usize,
    shown: std::collections::BTreeMap<String, CardReport>,
    published: usize,
    outcomes: Vec<(String, bool, Option<String>)>,
    context: Option<SourceContext>,
    notes: std::collections::BTreeMap<String, Vec<SourceNote>>,
    images: Vec<(String, String)>,
    documents: Vec<(String, String, String)>,
    rules: Vec<(String, String)>,
}

/// A second Source with keys that are not numbers, as dpaperwork's are.
#[derive(Debug)]
pub struct FakeSource {
    state: Mutex<FakeSourceState>,
    pub capabilities: Mutex<crate::Capabilities>,
}

impl Default for FakeSource {
    fn default() -> Self {
        Self {
            state: Default::default(),
            capabilities: Mutex::new(crate::Capabilities {
                parents: true,
                blockers: true,
                labels: true,
                statuses: true,
                results: true,
                text: true,
                create: true,
                links: false,
                nested: false,
                exchange: false,
            }),
        }
    }
}

impl FakeSource {
    fn key(n: usize) -> String {
        format!("task-{n}")
    }

    /// Add a Task and answer its key; its number is `T-n`.
    pub fn file(&self, title: &str, body: &str, labels: &[&str]) -> String {
        let mut s = self.state.lock().unwrap();
        s.created += 1;
        let key = Self::key(s.created);
        let labels = labels.iter().map(|l| l.to_string()).collect();
        let status = Some(crate::WorkStatus::Todo);
        let order = s.created as i64;
        s.items.insert(key.clone(), FakeItem { title: title.into(), body: body.into(), labels, status, order, ..Default::default() });
        key
    }

    /// Change a Task as a person would. `done` and a Done status stay one thing.
    pub fn edit(&self, key: &str, change: impl FnOnce(&mut FakeItem)) {
        let mut s = self.state.lock().unwrap();
        let item = s.items.get_mut(key).expect("a filed Task");
        let was = (item.done, item.status);
        change(item);
        if item.status != was.1 {
            item.done = item.status == Some(crate::WorkStatus::Done);
        } else if item.done != was.0 {
            item.status = Some(if item.done { crate::WorkStatus::Done } else { crate::WorkStatus::Todo });
        }
    }

    /// The results posted on a Task: (once, text, link).
    pub fn results(&self, key: &str) -> Vec<(String, String, Option<String>)> {
        self.state.lock().unwrap().results.get(key).cloned().unwrap_or_default()
    }

    pub fn keys(&self) -> Vec<String> {
        self.state.lock().unwrap().items.keys().cloned().collect()
    }

    pub fn item(&self, key: &str) -> FakeItem {
        self.state.lock().unwrap().items[key].clone()
    }

    /// Every write sent to it, in order.
    pub fn sent(&self) -> Vec<SourceWrite> {
        self.state.lock().unwrap().sent.clone()
    }

    /// Answer every call with this sentence, until `None`.
    pub fn refuse(&self, why: Option<&str>) {
        self.state.lock().unwrap().refuse = why.map(str::to_string);
    }

    /// The person does something in the Source for the board to act on; answers its id.
    pub fn reply(&self, key: &str, kind: ReplyKind, ask_key: Option<&str>, choice: Option<&str>, note: Option<&str>) -> String {
        let mut s = self.state.lock().unwrap();
        s.replied += 1;
        let id = format!("reply-{}", s.replied);
        s.replies.push(SourceReply {
            id: id.clone(),
            key: key.into(),
            kind,
            ask_key: ask_key.map(str::to_string),
            choice: choice.map(str::to_string),
            note: note.map(str::to_string),
        });
        id
    }

    /// What the owner sees of the card for this item.
    pub fn shown(&self, key: &str) -> Option<CardReport> {
        self.state.lock().unwrap().shown.get(key).cloned()
    }

    /// How many card reports were ever published.
    pub fn published(&self) -> usize {
        self.state.lock().unwrap().published
    }

    /// What the board said came of each reply: (id, done, note).
    pub fn outcomes(&self) -> Vec<(String, bool, Option<String>)> {
        self.state.lock().unwrap().outcomes.clone()
    }

    pub fn set_context(&self, context: SourceContext) {
        self.state.lock().unwrap().context = Some(context);
    }

    pub fn note(&self, key: &str, by: &str, text: &str) {
        let note = SourceNote { by: by.into(), text: text.into() };
        self.state.lock().unwrap().notes.entry(key.into()).or_default().push(note);
    }

    /// Screenshots kept: (item key, file name).
    pub fn images(&self) -> Vec<(String, String)> {
        self.state.lock().unwrap().images.clone()
    }

    /// Documents kept: (item key, title, text).
    pub fn documents(&self) -> Vec<(String, String, String)> {
        self.state.lock().unwrap().documents.clone()
    }

    /// Rules proposed: (item key, rule).
    pub fn rules(&self) -> Vec<(String, String)> {
        self.state.lock().unwrap().rules.clone()
    }

    /// The address, token and project it was opened with.
    pub fn opened_with(&self) -> Vec<(String, String, String)> {
        self.state.lock().unwrap().opened_with.clone()
    }

    fn check(s: &FakeSourceState) -> Result<(), EngineError> {
        s.refuse.clone().map_or(Ok(()), |why| Err(EngineError::Source(why)))
    }

    fn as_item(key: &str, i: &FakeItem) -> SourceItem {
        let n = key.trim_start_matches("task-");
        SourceItem {
            project: "p1".into(),
            key: key.to_string(),
            label: format!("T-{n}"),
            url: Some(format!("https://tasks.example/t/{n}")),
            title: i.title.clone(),
            body: i.body.clone(),
            labels: i.labels.clone(),
            state: if i.done { crate::IssueState::Closed } else { crate::IssueState::Open },
            parent: i.parent.clone(),
            blocked_by: i.blocked_by.clone(),
            mine: i.mine,
            automated: i.automated,
            others: i.others,
            priority: i.priority,
            order: i.order,
            status: i.status,
            checklist: i.checklist.clone(),
            ..Default::default()
        }
    }
}

impl Source for FakeSource {
    fn info(&self) -> crate::SourceInfo {
        crate::SourceInfo {
            kind: crate::TASKS_SOURCE,
            name: "dpaperwork",
            noun: "Task",
            capabilities: *self.capabilities.lock().unwrap(),
        }
    }

    fn projects(&self) -> Vec<String> {
        vec!["p1".into()]
    }

    fn exchange(&self, cards: &[CardReport], removed: &[String]) -> Result<Vec<SourceReply>, EngineError> {
        let mut s = self.state.lock().unwrap();
        Self::check(&s)?;
        s.published += cards.len();
        for c in cards {
            s.shown.insert(c.key.clone(), c.clone());
        }
        for key in removed {
            s.shown.remove(key);
        }
        Ok(s.replies.clone())
    }

    fn reply_outcome(&self, id: &str, done: bool, note: Option<&str>) -> Result<(), EngineError> {
        let mut s = self.state.lock().unwrap();
        Self::check(&s)?;
        s.replies.retain(|r| r.id != id);
        s.outcomes.push((id.into(), done, note.map(str::to_string)));
        Ok(())
    }

    fn context(&self, _project: &str, known: Option<&str>) -> Result<Option<SourceContext>, EngineError> {
        let s = self.state.lock().unwrap();
        Self::check(&s)?;
        Ok(s.context.clone().filter(|c| known != Some(c.version.as_str())))
    }

    fn attach_image(&self, key: &str, name: &str, _bytes: &[u8]) -> Result<(), EngineError> {
        self.state.lock().unwrap().images.push((key.into(), name.into()));
        Ok(())
    }

    fn save_document(&self, key: &str, title: &str, markdown: &str, _once: &str) -> Result<(), EngineError> {
        self.state.lock().unwrap().documents.push((key.into(), title.into(), markdown.into()));
        Ok(())
    }

    fn suggest_rule(&self, key: &str, statement: &str) -> Result<(), EngineError> {
        let mut s = self.state.lock().unwrap();
        Self::check(&s)?;
        s.rules.push((key.into(), statement.into()));
        Ok(())
    }

    fn notes(&self, key: &str) -> Result<Vec<SourceNote>, EngineError> {
        Ok(self.state.lock().unwrap().notes.get(key).cloned().unwrap_or_default())
    }

    fn list(&self, _cursor: Option<&str>) -> Result<SourceList, EngineError> {
        let s = self.state.lock().unwrap();
        Self::check(&s)?;
        let items = s.items.iter().filter(|(_, i)| !i.gone).map(|(k, i)| Self::as_item(k, i)).collect();
        Ok(SourceList::Modified { cursor: None, items, pulls: vec![] })
    }

    fn create(&self, new: &NewItem) -> Result<Created, EngineError> {
        {
            let s = self.state.lock().unwrap();
            Self::check(&s)?;
            if let Some(key) = s.made.get(&new.once) {
                return Ok(Created::Made(Self::as_item(key, &s.items[key])));
            }
            let same = s.items.iter().find(|(_, i)| !i.gone && !i.done && i.title.eq_ignore_ascii_case(&new.title));
            if let Some((key, i)) = same.filter(|_| !new.even_if_same_name) {
                return Ok(Created::SameName(Self::as_item(key, i)));
            }
        }
        let labels: Vec<&str> = new.label.iter().map(String::as_str).collect();
        let key = self.file(&new.title, &new.text, &labels);
        self.edit(&key, |i| i.parent = new.parent.clone());
        self.state.lock().unwrap().made.insert(new.once.clone(), key.clone());
        Ok(Created::Made(Self::as_item(&key, &self.item(&key))))
    }

    fn send(&self, write: &SourceWrite) -> Result<Sent, EngineError> {
        let mut s = self.state.lock().unwrap();
        Self::check(&s)?;
        s.sent.push(write.clone());
        use crate::WorkStatus;
        match write {
            SourceWrite::Close { key } => s.items.get_mut(key).into_iter().for_each(|i| {
                (i.done, i.status) = (true, Some(WorkStatus::Done));
            }),
            SourceWrite::Reopen { key } => s.items.get_mut(key).into_iter().for_each(|i| {
                (i.done, i.status) = (false, Some(WorkStatus::Todo));
            }),
            SourceWrite::SetText { key, text } => s.items.get_mut(key).into_iter().for_each(|i| i.body = text.clone()),
            SourceWrite::SetStatus { key, status, expected } => {
                if let Some(i) = s.items.get_mut(key) {
                    if let (Some(theirs), Some(expected)) = (i.status, expected) {
                        if theirs != *expected && theirs != *status {
                            return Ok(Sent::Kept(theirs));
                        }
                    }
                    (i.done, i.status) = (*status == WorkStatus::Done, Some(*status));
                }
            }
            SourceWrite::PostResult { key, text, link, once } => {
                let posted = s.results.entry(key.clone()).or_default();
                if !posted.iter().any(|(o, _, _)| o == once) {
                    posted.push((once.clone(), text.clone(), link.clone()));
                }
            }
            _ => {}
        }
        Ok(Sent::Done)
    }
}

struct FakeSourceConnector(Arc<FakeSource>);

impl SourceConnector for FakeSourceConnector {
    fn account(&self, address: &str, token: &str) -> Result<SourceAccount, EngineError> {
        FakeSource::check(&self.0.state.lock().unwrap())?;
        if token == "wrong" {
            return Err(EngineError::Source("dpaperwork did not accept the token.".into()));
        }
        self.0.state.lock().unwrap().opened_with.push((address.into(), token.into(), String::new()));
        let projects = vec![SourceProject { id: "p1".into(), name: "Acme".into() }];
        Ok(SourceAccount { workspace: "Studio".into(), you: "Founder".into(), projects })
    }

    fn open(&self, address: &str, token: &str, projects: &[String]) -> Arc<dyn Source> {
        self.0.state.lock().unwrap().opened_with.push((address.into(), token.into(), projects.join(",")));
        self.0.clone()
    }
}

/// A scripted dpaperwork sign-in. Polls answer from the script in order; the last answer repeats.
/// Records every host it was asked, and never touches a network.
pub struct FakeSourceSignIn {
    script: Mutex<(Vec<crate::ports::SignInPoll>, usize)>,
    pub hosts: Mutex<Vec<String>>,
    pub devices: Mutex<Vec<String>>,
}

impl FakeSourceSignIn {
    pub fn new(script: Vec<crate::ports::SignInPoll>) -> Self {
        Self { script: Mutex::new((script, 0)), hosts: Default::default(), devices: Default::default() }
    }
}

impl crate::ports::SourceSignIn for FakeSourceSignIn {
    fn start(&self, host: &str, device: &str) -> Result<crate::ports::SignInCode, EngineError> {
        self.hosts.lock().unwrap().push(host.into());
        self.devices.lock().unwrap().push(device.into());
        Ok(crate::ports::SignInCode {
            device_code: "device-secret".into(),
            user_code: "ABCD-2345".into(),
            url: format!("{host}/connect-factory?code=ABCD-2345"),
            interval: 3,
            expires_in: 600,
        })
    }

    fn poll(&self, _host: &str, device_code: &str) -> Result<crate::ports::SignInPoll, EngineError> {
        assert_eq!(device_code, "device-secret");
        let mut s = self.script.lock().unwrap();
        let at = s.1.min(s.0.len().saturating_sub(1));
        s.1 += 1;
        Ok(s.0[at].clone())
    }
}
