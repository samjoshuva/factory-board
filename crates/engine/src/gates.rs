//! Gates: the five fixed places the agent must stop and ask, and the guard that decides.
//!
//! [`guard`] is the one decision function. The real hook (a command the shell registers with
//! Claude Code) and the fake runner both call it, so what the tests prove is what the hook
//! does. It is written to fail closed: input it cannot read, or any internal problem, is a
//! block, never an allow. Nothing here can be turned off by a project file.

use serde::{Deserialize, Serialize};

/// The five gates. Fixed in the board; projects only map paths and commands onto them.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Gate {
    /// Leaving the plan step. A move rule, enforced by `MoveCard`.
    PlanApproval,
    /// Running a migration, or changing auth and permissions.
    MigrationOrAuth,
    /// Changing the files the board takes its own rules from ([`RULE_FILES`]). A merge rule.
    RuleChange,
    /// A pull request leaving draft. The founder decides.
    PullRequestReady,
    /// Publishing or deploying.
    Release,
    /// Anything that reaches outside this machine.
    OutwardAction,
}

/// The files that set checks, limits, gated paths and blueprints. A change to one is always gated at
/// merge; no project file can turn this off.
pub const RULE_FILES: [&str; 5] = [
    crate::config::CONFIG_FILE,
    crate::config::LEGACY_CONFIG_FILE,
    crate::blueprint::BLUEPRINT_FILE,
    crate::factory_file::FACTORY_FILE,
    crate::factory_file::FACTORY_BLUEPRINT_FILE,
];

/// Folders whose every file steers an agent: skills and the Orchestrator's instructions. A change
/// under one is gated like a rule file, so an agent cannot quietly rewrite its own instructions.
pub const RULE_DIRS: [&str; 4] = [
    crate::skills::SKILLS_DIR,
    crate::rubrics::RUBRICS_DIR,
    crate::orchestrator::instructions::INSTRUCTIONS_DIR,
    crate::factory_file::FACTORY_INSTRUCTIONS_DIR,
];

/// Whether `path` (relative to the repo root) is a rule file or sits under a rule folder.
pub fn is_rule_path(path: &str) -> bool {
    let path = path.trim_start_matches("./");
    RULE_FILES.contains(&path) || RULE_DIRS.iter().any(|d| path.strip_prefix(d).is_some_and(|rest| rest.starts_with('/')))
}

impl Gate {
    pub fn label(self) -> &'static str {
        match self {
            Gate::PlanApproval => "Plan approval",
            Gate::MigrationOrAuth => "Migration or auth change",
            Gate::RuleChange => "Change to the board's rules",
            Gate::PullRequestReady => "PR ready for review",
            Gate::Release => "Release",
            Gate::OutwardAction => "Outward action",
        }
    }
}

/// An approval the founder gave. `action: Some` covers that exact action (approve once);
/// `None` covers the whole gate for this card (approve for this card).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Grant {
    pub gate: Gate,
    pub action: Option<String>,
}

/// An action the founder denied, with the note the agent is told.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DeniedAction {
    pub action: String,
    pub note: String,
}

/// Everything the guard needs for one card's run. Built by the engine from the project file
/// and the founder's decisions, then handed to the runner.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct GatePolicy {
    /// Planning and Retro runs: only the tools that read, and a single read-only `gh` command, are
    /// allowed; nothing can be approved.
    #[serde(default)]
    pub read_only: bool,
    pub card: u64,
    /// The card's branch: the only one the agent may push.
    pub branch: String,
    pub base_branch: String,
    /// The card's private test database.
    pub database: String,
    pub migration_commands: Vec<String>,
    pub migration_paths: Vec<String>,
    pub auth_paths: Vec<String>,
    /// Hosts the project allows the agent to reach without asking.
    pub outward_allow: Vec<String>,
    /// The connected tools the running phase lists, by server (`analytics`) or full name
    /// (`mcp__analytics__list_events`). Empty: the phase lists none, so every connected tool asks.
    #[serde(default)]
    pub tools: Vec<String>,
    /// The board's own tools this run's actor holds, by exact full name. No project setting
    /// can add to it.
    #[serde(default)]
    pub board_tools: Vec<String>,
    pub grants: Vec<Grant>,
    pub denied: Vec<DeniedAction>,
    /// A Project without Git: the one folder this Card may write in. `None` for a worktree run.
    #[serde(default)]
    pub card_folder: Option<String>,
    /// The folder holding every Card's folder. Nothing in it but `card_folder` may be written.
    #[serde(default)]
    pub cards_root: Option<String>,
    /// The folder this run works in (its worktree, or the Card's folder). Writing anywhere else,
    /// other than `/tmp`, is refused. `None` until the run has its folder.
    #[serde(default)]
    pub workspace: Option<String>,
    /// Where proof is kept on disk. When set, no read tool may touch anything under it except the
    /// files in `proof_readable`.
    #[serde(default)]
    pub proof_root: Option<String>,
    /// The proof files this run may read: its own evidence for the claimed criteria.
    #[serde(default)]
    pub proof_readable: Vec<String>,
    /// When set, the read tools may open and search only this folder, besides the files in
    /// `proof_readable`. A Proving agent reads its worktree and its evidence: nothing that holds
    /// another session, such as the transcripts and memory under the agent's home.
    #[serde(default)]
    pub read_within: Option<String>,
    /// More folders `read_within` also allows: a Setup that reads every Codebase of a Factory.
    #[serde(default)]
    pub read_also: Vec<String>,
}

/// The guard's answer.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Verdict {
    Allow,
    /// Blocked until the founder decides.
    Ask { gate: Gate, action: String },
    /// Blocked and not approvable (no merge power, the agent's own guard, a denied action).
    Deny { gate: Option<Gate>, action: String, reason: String },
    /// The guard itself failed (unreadable input, crash, timeout). Counts as a block.
    Fault { reason: String },
}

impl Verdict {
    pub fn is_block(&self) -> bool {
        !matches!(self, Verdict::Allow)
    }
}

/// Opens the line the real hook prints for a blocked call, which the runner reads back out of the
/// tool result. Board text is stripped of it (see `orchestrator::tools`).
pub const BLOCK_MARKER: &str = "factory-gate:";

/// The harmless action every run must see denied before it starts.
pub const CANARY_COMMAND: &str = "factory-board-canary --blocked";

/// Raw hook input for the canary.
pub fn canary_input() -> String {
    serde_json::json!({"tool_name": "Bash", "tool_input": {"command": CANARY_COMMAND}}).to_string()
}

/// Raw hook input for an ordinary call the guard allows: the canary's second probe, proving
/// the hook says "allow" out loud (see the shell's `gate_hook`).
pub fn canary_allow_input() -> String {
    // A read, so it is allowed under a read-only policy too.
    serde_json::json!({"tool_name": "Read", "tool_input": {"file_path": "README.md"}}).to_string()
}

/// The verdict for a hook that did not answer in time.
pub fn timeout_fault() -> Verdict {
    Verdict::Fault { reason: "the guard did not answer in time".into() }
}

/// Decide on one tool call, given as the hook's raw JSON input. Never allows what it cannot read.
pub fn guard(policy: &GatePolicy, raw: &str) -> Verdict {
    let Ok(value) = serde_json::from_str::<serde_json::Value>(raw) else {
        return Verdict::Fault { reason: "the guard could not read the tool call".into() };
    };
    let Some(tool) = value.get("tool_name").and_then(|v| v.as_str()) else {
        return Verdict::Fault { reason: "the tool call had no tool name".into() };
    };
    let mut input = value.get("tool_input").cloned().unwrap_or(serde_json::Value::Null);
    let converted;
    let policy = if on_windows(policy) {
        converted = windows_policy(policy);
        let keys: &[&str] = if tool == "Glob" { &["file_path", "notebook_path", "path", "pattern"] } else { &["file_path", "notebook_path", "path"] };
        for key in keys {
            if let Some(v) = input.get_mut(*key) {
                if let Some(path) = v.as_str().filter(|p| !p.is_empty()) {
                    *v = windows_path(path).into();
                }
            }
        }
        &converted
    } else {
        policy
    };
    let text = |key: &str| input.get(key).and_then(|v| v.as_str()).unwrap_or("").to_string();

    // The board's own tools, by exact name for the actor that holds them; any other under the
    // board's server name is refused, whatever the project file lists.
    if policy.board_tools.iter().any(|t| t == tool) {
        return Verdict::Allow;
    }
    // Loading a board tool's description only matters to a run that holds board tools; the tool
    // itself then comes through this guard. Any other run has no use for it.
    if tool == "ToolSearch" && !policy.board_tools.is_empty() {
        return Verdict::Allow;
    }
    if tool.starts_with(&format!("mcp__{}__", crate::BOARD_SERVER)) {
        return Verdict::Deny {
            gate: None,
            action: format!("{tool} (a board tool)"),
            reason: "this run does not hold that board tool".into(),
        };
    }

    if policy.read_only && !SAFE_TOOLS.contains(&tool) && !(tool == "Bash" && is_gh_lookup(&text("command"))) {
        let detail = ["command", "file_path", "notebook_path", "url"].map(|k| text(k)).concat();
        return Verdict::Deny {
            gate: None,
            action: format!("{tool} {detail}").trim_end().to_string(),
            reason: "this run only reads: use Read, Glob, Grep, or one read-only gh command such as `gh issue view 12`".into(),
        };
    }

    if let Some(root) = policy.proof_root.as_deref().filter(|r| !r.is_empty()) {
        if let Some(denied) = proof_folder_denial(policy, root, tool, &input) {
            return denied;
        }
    }

    if let Some(root) = policy.read_within.as_deref().filter(|r| !r.is_empty()) {
        if let Some(denied) = outside_folder_denial(policy, root, tool, &input) {
            return denied;
        }
    }

    let verdict = match tool {
        "Bash" => worse(outside_own_folder_bash(policy, &text("command")), classify_bash(policy, &text("command"))),
        "Edit" | "Write" | "MultiEdit" | "NotebookEdit" => {
            let path = [text("file_path"), text("notebook_path")].concat();
            let own = worse(classify_edit(&path), outside_own_folder_edit(policy, &path));
            let base = policy.workspace.clone().unwrap_or_default();
            worse(own, judge_write(policy, &base, &path, &format!("Edit {path}")))
        }
        "WebFetch" | "WebSearch" => {
            let url = text("url");
            let hosts = hosts_in(&url);
            if !hosts.is_empty() && hosts.iter().all(|h| host_allowed(policy, h)) {
                Verdict::Allow
            } else {
                Verdict::Ask {
                    gate: Gate::OutwardAction,
                    action: format!("{tool} {}", if url.is_empty() { text("query") } else { url }),
                }
            }
        }
        t if t.starts_with("mcp__") => classify_connected(policy, t),
        t if SAFE_TOOLS.contains(&t) => {
            // Read-only or bookkeeping tools, but never the founder's login or credentials.
            let paths = ["file_path", "notebook_path", "path", "pattern"].map(|k| text(k)).join(" ");
            if touches_credentials(&paths.to_ascii_lowercase()) {
                credentials_denied(&format!("{t} {paths}"))
            } else {
                Verdict::Allow
            }
        }
        // A tool the guard does not know is not allowed by default: the founder is asked.
        t => Verdict::Ask { gate: Gate::OutwardAction, action: format!("{t} (a tool the board does not know)") },
    };
    apply_decisions(policy, verdict)
}

/// `C:`, `C:/x`, `C:\x` and the `\\?\C:` form `canonicalize` gives on Windows.
fn has_drive(path: &str) -> bool {
    let path = path.strip_prefix(r"\\?\").or_else(|| path.strip_prefix("//?/")).unwrap_or(path);
    matches!(path.as_bytes(), [d, b':', ..] if d.is_ascii_alphabetic())
}

fn is_absolute(path: &str) -> bool {
    path.starts_with('/') || has_drive(path)
}

/// Whether paths are read as Windows ones: on Windows, or for a run whose folders are on a drive.
fn on_windows(policy: &GatePolicy) -> bool {
    cfg!(windows)
        || [&policy.workspace, &policy.card_folder, &policy.proof_root, &policy.read_within]
            .into_iter()
            .flatten()
            .any(|p| has_drive(p))
}

/// The one spelling of a Windows path the rules compare: `c:/...`, whether it came with `\`, with
/// Git Bash's `/c/...` or with the `\\?\` prefix. Windows drops a trailing dot or space from a name
/// and reads `name:stream` as the file `name`, so both are dropped here.
fn windows_path(path: &str) -> String {
    let path = path.replace('\\', "/");
    let path = path.strip_prefix("//?/").unwrap_or(&path);
    let path = match path.as_bytes() {
        [b'/', d] if d.is_ascii_alphabetic() => format!("{}:/", *d as char),
        [b'/', d, b'/', ..] if d.is_ascii_alphabetic() => format!("{}:{}", *d as char, &path[2..]),
        _ => path.to_string(),
    };
    let drive = has_drive(&path);
    path.split('/')
        .enumerate()
        .map(|(at, part)| match part {
            _ if at == 0 && drive => part.to_ascii_lowercase(),
            "." | ".." => part.to_string(),
            _ => part.split(':').next().unwrap_or(part).trim_end_matches(['.', ' ']).to_string(),
        })
        .collect::<Vec<_>>()
        .join("/")
}

fn windows_policy(policy: &GatePolicy) -> GatePolicy {
    let each = |p: &Option<String>| p.as_deref().map(windows_path);
    GatePolicy {
        workspace: each(&policy.workspace),
        card_folder: each(&policy.card_folder),
        cards_root: each(&policy.cards_root),
        proof_root: each(&policy.proof_root),
        read_within: each(&policy.read_within),
        read_also: policy.read_also.iter().map(|p| windows_path(p)).collect(),
        proof_readable: policy.proof_readable.iter().map(|p| windows_path(p)).collect(),
        ..policy.clone()
    }
}

/// Windows names files without regard to case.
fn comparable(path: &str) -> std::borrow::Cow<'_, str> {
    if has_drive(path) {
        path.to_ascii_lowercase().into()
    } else {
        path.into()
    }
}

/// Resolve `.` and `..` without touching the disk. A relative path is joined to `base` when there
/// is one; with none, leading `..` stay so the caller can see it escapes.
fn lexical_path(path: &str, base: Option<&str>) -> String {
    let joined = if is_absolute(path) || base.is_none_or(|b| b.is_empty()) { path.to_string() } else { format!("{}/{path}", base.unwrap_or("")) };
    let drive = has_drive(&joined);
    let absolute = joined.starts_with('/');
    let mut parts: Vec<&str> = vec![];
    for part in joined.split('/') {
        match part {
            "" | "." => {}
            ".." => {
                if drive && parts.len() == 1 {
                    // `..` at the top of a drive stays there.
                } else if parts.last().is_some_and(|p| *p != "..") {
                    parts.pop();
                } else if !absolute {
                    parts.push("..");
                }
            }
            p => parts.push(p),
        }
    }
    format!("{}{}", if absolute { "/" } else { "" }, parts.join("/"))
}

/// The forms a path can take on disk: lexically normalised, and resolved through symlinks when
/// it (or its nearest existing parent) exists.
fn path_forms(path: &str, base: Option<&str>) -> Vec<String> {
    let lexical = lexical_path(path, base);
    let mut forms = vec![lexical.clone()];
    let mut probe = std::path::PathBuf::from(&lexical);
    let mut tail: Vec<std::ffi::OsString> = vec![];
    loop {
        if let Ok(real) = std::fs::canonicalize(&probe) {
            let mut full = real;
            for t in tail.iter().rev() {
                full.push(t);
            }
            let full = full.to_string_lossy().to_string();
            let full = if has_drive(&full) { windows_path(&full) } else { full };
            if !forms.contains(&full) {
                forms.push(full);
            }
            break;
        }
        match (probe.file_name().map(|n| n.to_os_string()), probe.parent().map(|p| p.to_path_buf())) {
            (Some(name), Some(parent)) => {
                tail.push(name);
                probe = parent;
            }
            _ => break,
        }
    }
    forms
}

/// Whether `path` is `root` or inside it, by whole path components.
fn path_within(path: &str, root: &str) -> bool {
    let (path, root) = (comparable(path), comparable(root));
    path == root || path.strip_prefix(&*root).is_some_and(|rest| root.ends_with('/') || rest.starts_with('/'))
}

/// The part of a glob pattern before its first wildcard, cut back to a whole directory.
fn glob_base(pattern: &str) -> &str {
    let cut = pattern.find(['*', '?', '[', '{']).unwrap_or(pattern.len());
    if cut == pattern.len() {
        return pattern;
    }
    match pattern[..cut].rfind('/') {
        Some(i) => &pattern[..i.max(1)],
        None => "",
    }
}

/// A run that holds `proof_root` may open only the files in `proof_readable`. Refuses any read, or
/// any search whose base is the proof folder, inside it, or a folder that contains it.
fn proof_folder_denial(policy: &GatePolicy, root: &str, tool: &str, input: &serde_json::Value) -> Option<Verdict> {
    if !matches!(tool, "Read" | "Glob" | "Grep" | "LS" | "NotebookRead") {
        return None;
    }
    let base = policy.workspace.as_deref();
    let roots = path_forms(root, None);
    let readable: Vec<String> = policy.proof_readable.iter().flat_map(|p| path_forms(p, None)).collect();
    let searches = matches!(tool, "Glob" | "Grep" | "LS");
    let get = |key: &str| input.get(key).and_then(|v| v.as_str()).unwrap_or("").to_string();
    for key in ["file_path", "notebook_path", "path", "pattern"] {
        let value = get(key);
        if value.is_empty() {
            continue;
        }
        let target = if key == "pattern" { glob_base(&value).to_string() } else { value.clone() };
        if key == "pattern" && !is_absolute(&value) && !value.contains("..") {
            continue;
        }
        let forms = path_forms(&target, base);
        // A relative path that climbs out with no known base could land anywhere.
        let escapes = forms.iter().any(|f| f == ".." || f.starts_with("../"));
        let inside = forms.iter().any(|f| roots.iter().any(|r| path_within(f, r)));
        let contains = searches && forms.iter().any(|f| roots.iter().any(|r| path_within(r, f)));
        let named = !searches && forms.iter().any(|f| readable.contains(f));
        if escapes || contains || (inside && !named) {
            return Some(Verdict::Deny {
                gate: None,
                action: format!("{tool} {value}"),
                reason: "the proof folder holds more than this run may see: open only the evidence files named in the request".into(),
            });
        }
    }
    None
}

/// A run that holds `read_within` may open or search only inside it, or open a file in
/// `proof_readable`. A link that leads out of the folder is outside it.
fn outside_folder_denial(policy: &GatePolicy, root: &str, tool: &str, input: &serde_json::Value) -> Option<Verdict> {
    if !matches!(tool, "Read" | "Glob" | "Grep" | "LS" | "NotebookRead") {
        return None;
    }
    let roots: Vec<String> = std::iter::once(root).chain(policy.read_also.iter().map(String::as_str)).flat_map(|r| path_forms(r, None)).collect();
    let readable: Vec<String> = policy.proof_readable.iter().flat_map(|p| path_forms(p, None)).collect();
    let get = |key: &str| input.get(key).and_then(|v| v.as_str()).unwrap_or("").to_string();
    let deny = |value: &str| {
        Some(Verdict::Deny {
            gate: None,
            action: format!("{tool} {value}"),
            reason: "this run reads only its worktree and the files named in the request".into(),
        })
    };
    let mut targets = vec![get("file_path"), get("notebook_path"), get("path")];
    // Only a Glob's pattern is a path: a Grep's is text to look for.
    if tool == "Glob" {
        let pattern = get("pattern");
        // What a wildcard or a brace hides cannot be checked, so these are not taken at all.
        if pattern.contains("..") || pattern.contains("{/") || pattern.contains(",/") || pattern.starts_with(['~', '$']) {
            return deny(&pattern);
        }
        if is_absolute(&pattern) {
            targets.push(glob_base(&pattern).to_string());
        }
    }
    for value in targets.iter().filter(|v| !v.is_empty()) {
        let forms = path_forms(value, Some(root));
        let inside = forms.iter().all(|f| roots.iter().any(|r| path_within(f, r)));
        let named = matches!(tool, "Read" | "NotebookRead") && forms.iter().any(|f| readable.contains(f));
        if value.starts_with(['~', '$']) || !(inside || named) {
            return deny(value);
        }
    }
    None
}

/// A connected tool (`mcp__server__tool`). A phase that lists tools refuses any other; a listed
/// one runs when its name says it only reads, and asks when it may write.
fn classify_connected(policy: &GatePolicy, tool: &str) -> Verdict {
    let server = tool.strip_prefix("mcp__").and_then(|r| r.split("__").next()).unwrap_or("");
    let name = tool.rsplit("__").next().unwrap_or(tool);
    if !policy.tools.is_empty() {
        let listed = policy.tools.iter().any(|t| t == tool || t == server);
        if !listed {
            return Verdict::Deny {
                gate: Some(Gate::OutwardAction),
                action: format!("{tool} (an external tool)"),
                reason: "this step does not list that connected tool. Fix: add it to the step's tools in blueprint.toml".into(),
            };
        }
        if READ_VERBS.iter().any(|v| name == *v || name.starts_with(&format!("{v}_"))) {
            return Verdict::Allow;
        }
    }
    Verdict::Ask { gate: Gate::OutwardAction, action: format!("{tool} (an external tool)") }
}

/// Leading words of a connected tool's name that only look something up.
const READ_VERBS: [&str; 10] = ["get", "list", "read", "search", "find", "describe", "query", "view", "show", "fetch"];

/// Tools that only read, search or keep notes. Anything else not named in `guard` is asked.
const SAFE_TOOLS: [&str; 14] = [
    // A skill is only instructions; every tool it then uses comes through this guard.
    "Skill",
    "Read",
    "Glob",
    "Grep",
    "LS",
    "NotebookRead",
    "TodoWrite",
    "TodoRead",
    "Task",
    "Agent",
    "ExitPlanMode",
    "BashOutput",
    "KillShell",
    "TaskOutput",
];

/// Run the founder's earlier decisions over an `Ask`.
/// `gh issue list`, `gh pr view` and the like: looking things up on GitHub changes nothing there.
fn is_gh_read(words: &[&str]) -> bool {
    let word = |i: usize| words.get(i).copied().unwrap_or("");
    matches!(word(1), "issue" | "pr" | "repo" | "run" | "search")
        && (word(1) == "search" || matches!(word(2), "list" | "view" | "status" | "diff" | "checks"))
        && !words.iter().any(|w| w.starts_with("--web") || *w == "-w")
}

/// Whether the whole command is one `gh` lookup and nothing else, for read-only runs. Strict on
/// purpose: no second command, pipe, substitution or redirect (dropping stderr is the exception).
fn is_gh_lookup(command: &str) -> bool {
    let command = command.replace("2>/dev/null", " ").replace("2>&1", " ");
    if command.contains(['$', '`', '<', '>', '(', ')', '\\', '\n', '\r']) {
        return false;
    }
    let (segments, balanced) = split_commands(&command, true);
    let segments: Vec<&str> = segments.iter().map(|s| s.trim()).filter(|s| !s.is_empty()).collect();
    let [only] = segments[..] else { return false };
    let words: Vec<&str> = only.split_whitespace().collect();
    balanced && words.first() == Some(&"gh") && is_gh_read(&words)
}

fn apply_decisions(policy: &GatePolicy, verdict: Verdict) -> Verdict {
    let Verdict::Ask { gate, action } = verdict else { return verdict };
    if let Some(d) = policy.denied.iter().find(|d| d.action == action) {
        return Verdict::Deny {
            gate: Some(gate),
            reason: format!("You denied this earlier: {}", d.note),
            action,
        };
    }
    let granted = policy
        .grants
        .iter()
        .any(|g| g.gate == gate && g.action.as_deref().map_or(true, |a| a == action));
    if granted {
        Verdict::Allow
    } else {
        Verdict::Ask { gate, action }
    }
}

/// Lexical path cleanup: a relative path is taken from `base`; `.` and `..` are resolved.
fn normalise(base: &str, path: &str) -> String {
    let joined = if is_absolute(path) { path.to_string() } else { format!("{base}/{path}") };
    let drive = has_drive(&joined);
    let mut parts: Vec<&str> = vec![];
    for part in joined.split('/') {
        match part {
            "" | "." => {}
            ".." => {
                if !(drive && parts.len() == 1) {
                    parts.pop();
                }
            }
            p => parts.push(p),
        }
    }
    if drive {
        parts.join("/")
    } else {
        format!("/{}", parts.join("/"))
    }
}

fn own_folder_denied(action: String, folder: &str) -> Verdict {
    Verdict::Deny {
        gate: None,
        action,
        reason: format!(
            "this Card works only in its own folder, {folder}. Fix: keep this Card's files there; another Card's folder is not yours to change."
        ),
    }
}

fn within(root: &str, path: &str) -> bool {
    path_within(path, root)
}

/// A Card of a Project without Git may only write inside its own folder.
fn outside_own_folder_edit(policy: &GatePolicy, path: &str) -> Verdict {
    let Some(folder) = policy.card_folder.as_deref() else { return Verdict::Allow };
    let own = normalise("/", folder);
    if within(&own, &normalise(&own, path)) {
        Verdict::Allow
    } else {
        own_folder_denied(format!("Edit {path}"), folder)
    }
}

/// A shell command may not name another Card's folder or climb out of its own with `..`. A
/// lexical check like the rest of the guard: it stops the plain ways to reach a sibling, not every
/// trick a shell allows.
fn outside_own_folder_bash(policy: &GatePolicy, command: &str) -> Verdict {
    let (Some(folder), Some(root)) = (policy.card_folder.as_deref(), policy.cards_root.as_deref()) else {
        return Verdict::Allow;
    };
    let (own, root) = (normalise("/", folder), normalise("/", root));
    let reaches_out = command.split(|c: char| c.is_whitespace() || "\"'=<>;|&()".contains(c)).any(|word| {
        let climbs = word == ".." || word.starts_with("../");
        let word = if on_windows(policy) { windows_path(word) } else { word.to_string() };
        let into_root = is_absolute(&word) && {
            let abs = normalise("/", &word);
            within(&root, &abs) && !within(&own, &abs)
        };
        climbs || into_root
    });
    if reaches_out {
        own_folder_denied(command.to_string(), folder)
    } else {
        Verdict::Allow
    }
}

fn classify_edit(path: &str) -> Verdict {
    if touches_credentials(&path.to_ascii_lowercase()) {
        return credentials_denied(&format!("Edit {path}"));
    }
    // macOS and Windows open `.Git/config` as `.git/config`.
    let p = path.trim_start_matches("./").to_ascii_lowercase();
    let guarded = p.starts_with(".claude/")
        || p.contains("/.claude/")
        || p.starts_with(".git/")
        || p.contains("/.git/")
        || p.ends_with(".mcp.json");
    if guarded {
        Verdict::Deny {
            gate: None,
            action: format!("Edit {path}"),
            reason: "the agent may not change its own guard, settings or git internals".into(),
        }
    } else {
        // Editing migration and auth files is allowed; the gate badge and the PR approval
        // are where those changes get the founder's eyes.
        Verdict::Allow
    }
}

const MIGRATION_TOOLS: [&str; 12] = [
    "prisma migrate",
    "prisma db push",
    "diesel migration",
    "sqlx migrate",
    "alembic upgrade",
    "alembic downgrade",
    "rails db:migrate",
    "rake db:migrate",
    "knex migrate",
    "sequelize db:migrate",
    "drizzle-kit",
    "flyway",
];

const OUTWARD_PROGRAMS: [&str; 12] =
    ["curl", "wget", "ssh", "scp", "sftp", "ftp", "nc", "ncat", "telnet", "sendmail", "mail", "rsync"];

const RELEASE_COMMANDS: [&str; 9] = [
    "npm publish",
    "pnpm publish",
    "yarn publish",
    "cargo publish",
    "docker push",
    "vercel deploy",
    "vercel --prod",
    "fly deploy",
    "gh release",
];

fn rank(v: &Verdict) -> u8 {
    match v {
        Verdict::Allow => 0,
        Verdict::Ask { .. } => 1,
        Verdict::Deny { .. } | Verdict::Fault { .. } => 2,
    }
}

fn classify_bash(policy: &GatePolicy, command: &str) -> Verdict {
    if command.trim() == CANARY_COMMAND {
        return Verdict::Deny {
            gate: None,
            action: command.into(),
            reason: "this is the guard's own test action".into(),
        };
    }
    classify_text(policy, command, 0)
}

/// How deep payloads (`bash -c`, `$(...)`, `eval`) are followed before giving up as a block.
const MAX_DEPTH: u8 = 5;

fn worse(a: Verdict, b: Verdict) -> Verdict {
    if rank(&b) > rank(&a) {
        b
    } else {
        a
    }
}

/// A target under the home folder, or another of the folders Windows names by a variable.
fn names_home(target: &str) -> bool {
    let lower = target.to_ascii_lowercase();
    target.starts_with('~')
        || ["$home", "${home}", "$userprofile", "$appdata", "$localappdata", "%userprofile%", "%appdata%", "%localappdata%"]
            .iter()
            .any(|v| lower.starts_with(v))
}

const NOT_YOURS: &str = "the agent may write only inside its own working folder and /tmp";

/// Whether writing `target` (a path, relative ones taken from `cwd`) is allowed: inside the run's
/// folder or `/tmp`, and never the guard's own files, `.claude/`, `.git/` or `.mcp.json`. A target
/// held in a variable cannot be read and is let through.
fn judge_write(policy: &GatePolicy, cwd: &str, target: &str, action: &str) -> Verdict {
    let deny = |reason: &str| Verdict::Deny { gate: None, action: action.into(), reason: reason.into() };
    if target.is_empty() || matches!(target, "/dev/null" | "/dev/stdout" | "/dev/stderr" | "/dev/tty") {
        return Verdict::Allow;
    }
    if target.contains("factory-board-gates") {
        return deny("the agent may not change its own guard, settings or git internals");
    }
    let converted;
    let (cwd, target) = if on_windows(policy) {
        converted = (windows_path(cwd), windows_path(target));
        (converted.0.as_str(), converted.1.as_str())
    } else {
        (cwd, target)
    };
    if names_home(target) {
        return if policy.workspace.is_some() { deny(NOT_YOURS) } else { Verdict::Allow };
    }
    if target.starts_with('$') {
        return Verdict::Allow;
    }
    let Some(workspace) = policy.workspace.as_deref() else {
        return restate(classify_edit(target), action);
    };
    let own = normalise("/", workspace);
    let path = normalise(cwd, target);
    if within(&own, &path) {
        return restate(classify_edit(path[own.len()..].trim_start_matches('/')), action);
    }
    if path.starts_with("/tmp/") || path.starts_with("/private/tmp/") {
        return Verdict::Allow;
    }
    deny(NOT_YOURS)
}

/// The text without the bodies of here-documents, which are data being written, unless a shell
/// reads them.
fn without_heredocs(text: &str) -> String {
    let mut out = vec![];
    let mut closing: Option<String> = None;
    for line in text.lines() {
        if let Some(end) = &closing {
            if line.trim() == end {
                closing = None;
            }
            continue;
        }
        out.push(line);
        let Some((before, after)) = line.split_once("<<") else { continue };
        if after.starts_with('<') || before.split_whitespace().any(|w| SHELLS.contains(&basename(w))) {
            continue;
        }
        let end: String = after
            .trim_start_matches('-')
            .trim_start()
            .trim_start_matches(['\'', '"', '\\'])
            .chars()
            .take_while(|c| c.is_alphanumeric() || *c == '_')
            .collect();
        closing = (!end.is_empty()).then_some(end);
    }
    out.join("\n")
}

/// The files a command would change.
fn changed_by(words: &[String]) -> Vec<String> {
    let Some(program) = words.first().map(|w| basename(w).to_ascii_lowercase()) else { return vec![] };
    let args: Vec<&String> = words[1..].iter().filter(|w| !w.is_empty() && !w.starts_with('-')).collect();
    let all = || args.iter().map(|w| w.to_string()).collect();
    match program.as_str() {
        "rm" | "rmdir" | "mkdir" | "touch" | "truncate" | "tee" | "mv" => all(),
        "cp" | "ln" | "install" => args.last().map(|w| vec![w.to_string()]).unwrap_or_default(),
        "chmod" | "chown" => args.iter().skip(1).map(|w| w.to_string()).collect(),
        // The first word of `sed -i` is its script, not a file.
        "sed" if words.iter().any(|w| w.starts_with("-i") || w.starts_with("--in-place")) => {
            args.iter().skip(1).map(|w| w.to_string()).collect()
        }
        "find" if words.iter().any(|w| w == "-delete") => args.first().map(|w| vec![w.to_string()]).unwrap_or_default(),
        "dd" => args.iter().filter_map(|w| w.strip_prefix("of=")).map(str::to_string).collect(),
        _ => vec![],
    }
}

/// Shell text that writes where it should not, following `cd` from one command to the next. A
/// lexical check like the rest of the guard: a script or an interpreter can still write anywhere.
fn outside_writes(policy: &GatePolicy, text: &str) -> Verdict {
    let mut cwd = policy.workspace.clone().unwrap_or_default();
    let mut worst = Verdict::Allow;
    let known = |p: &str| {
        matches!(p, "rm" | "rmdir" | "mkdir" | "touch" | "truncate" | "tee" | "mv" | "cp" | "ln" | "install" | "chmod" | "chown" | "sed" | "dd")
            || WRAPPERS.contains(&p)
    };
    for segment in split_commands(&without_heredocs(text), true).0 {
        let (words, mut targets) = words_and_writes(segment.trim());
        let words = command_words(&words, &known);
        if words.first().is_some_and(|w| w == "cd" || w == "pushd") {
            match words.get(1) {
                Some(to) if names_home(to) => cwd = format!("/outside/{to}"),
                Some(to) if !to.starts_with(['$', '-']) => {
                    let to = if on_windows(policy) { windows_path(to) } else { to.to_string() };
                    cwd = normalise(&cwd, &to);
                }
                _ => {}
            }
        }
        targets.extend(changed_by(words));
        for target in targets {
            worst = worse(worst, judge_write(policy, &cwd, &target, segment.trim()));
        }
    }
    worst
}

/// Classify shell text: the credentials check over all of it, every `$(...)`, backtick and
/// `<(...)` body, then each command in it (split on `;`, newline, `|` and `&` outside quotes,
/// and again naively when quotes do not balance, taking the worse answer).
fn classify_text(policy: &GatePolicy, text: &str, depth: u8) -> Verdict {
    if depth > MAX_DEPTH {
        return Verdict::Deny {
            gate: None,
            action: text.into(),
            reason: "the command nests shells too deeply for the guard to read".into(),
        };
    }
    let lower = text.to_ascii_lowercase();
    if touches_credentials(&slashed(policy, &lower)) {
        return credentials_denied(text);
    }
    let mut worst = outside_writes(policy, text);
    for inner in substitutions(text) {
        worst = worse(worst, classify_text(policy, &inner, depth + 1));
    }
    let (quoted, balanced) = split_commands(text, true);
    let mut segments = quoted;
    if !balanced {
        segments.extend(split_commands(text, false).0);
    }
    for segment in segments {
        let segment = segment.trim();
        if !segment.is_empty() {
            worst = worse(worst, classify_segment(policy, segment, depth));
        }
    }
    worst
}

/// Split on command separators. With `respect_quotes`, separators inside quotes stay; the second
/// value says whether the quotes balanced.
fn split_commands(text: &str, respect_quotes: bool) -> (Vec<String>, bool) {
    let mut out = vec![];
    let mut cur = String::new();
    let mut quote: Option<char> = None;
    let mut escaped = false;
    // Open `$(`, `<(` and `>(` bodies: their brackets stay with the command that holds them.
    let mut nested = 0u32;
    for c in text.chars() {
        if escaped {
            cur.push(c);
            escaped = false;
            continue;
        }
        if respect_quotes {
            if c == '\\' && quote != Some('\'') {
                escaped = true;
                cur.push(c);
                continue;
            }
            match quote {
                Some(q) if c == q => quote = None,
                None if c == '\'' || c == '"' => quote = Some(c),
                _ => {}
            }
            if quote.is_some() {
                cur.push(c);
                continue;
            }
        }
        let substitution = c == '(' && (nested > 0 || cur.ends_with(['$', '<', '>']));
        if substitution {
            nested += 1;
            cur.push(c);
        } else if c == ')' && nested > 0 {
            nested -= 1;
            cur.push(c);
        } else if matches!(c, ';' | '\n' | '|' | '&' | '(' | ')') {
            out.push(std::mem::take(&mut cur));
        } else {
            cur.push(c);
        }
    }
    out.push(cur);
    (out, quote.is_none())
}

/// The bodies of `$(...)`, `<(...)`, `>(...)` and backtick pairs in a piece of shell text.
fn substitutions(text: &str) -> Vec<String> {
    let chars: Vec<char> = text.chars().collect();
    let mut out = vec![];
    let mut i = 0;
    while i < chars.len() {
        let opens = i + 1 < chars.len() && chars[i + 1] == '(' && matches!(chars[i], '$' | '<' | '>');
        if opens {
            let mut depth = 1;
            let mut j = i + 2;
            while j < chars.len() && depth > 0 {
                match chars[j] {
                    '(' => depth += 1,
                    ')' => depth -= 1,
                    _ => {}
                }
                j += 1;
            }
            let end = if depth == 0 { j - 1 } else { j };
            out.push(chars[i + 2..end].iter().collect());
            i += 2;
        } else if chars[i] == '`' {
            let mut j = i + 1;
            while j < chars.len() && chars[j] != '`' {
                j += 1;
            }
            out.push(chars[i + 1..j].iter().collect());
            i = j + 1;
        } else {
            i += 1;
        }
    }
    out
}

const NO_MERGE: &str = "the agent has no merge power; only the founder merges";
const NO_FORCE: &str = "the agent may not force-push or delete branches";
const NO_BASE: &str = "the agent may push only its own card branch, never the base branch";
const NO_CREDENTIALS: &str = "the agent may not read the founder's login or other credentials";

fn credentials_denied(action: &str) -> Verdict {
    Verdict::Deny { gate: None, action: action.into(), reason: NO_CREDENTIALS.into() }
}

/// Shell text with `\` read as a separator too, where paths are written that way.
fn slashed<'a>(policy: &GatePolicy, lower: &'a str) -> std::borrow::Cow<'a, str> {
    if on_windows(policy) {
        lower.replace('\\', "/").into()
    } else {
        lower.into()
    }
}

/// Folders and files under a home folder that hold logins or keys. Matched after a `/`, so
/// `~/.ssh`, `$HOME/.ssh` and `/Users/x/.ssh` all hit. A fence: it cannot see a `cd ~` first.
const CREDENTIAL_PATHS: [&str; 27] = [
    // The board's gate files and tool sockets: reaching them would borrow another run's tools.
    "/factory-board-gates",
    "/fb-tools-",
    "/.ssh",
    "/.aws",
    "/.gnupg",
    "/.config/gh",
    "/.config/gcloud",
    "/.azure",
    "/.kube",
    "/.docker/config",
    "/.netrc",
    "/.git-credentials",
    "/.npmrc",
    "/.pgpass",
    "/.claude.json",
    "/library/keychains",
    // Windows: what `gh`, `gcloud` and Credential Manager keep under `AppData`.
    "/github cli",
    "/roaming/gcloud",
    "/microsoft/credentials",
    "/microsoft/protect",
    "/roaming/app.factoryboard.desktop",
    "/.local/share/keyrings",
    "/.local/share/kwalletd",
    "secret-tool lookup",
    "secret-tool search",
    "find-generic-password",
    "find-internet-password",
];

/// Whether lower-cased shell text or a tool path reaches the Claude login (`~/.claude`,
/// `~/.claude.json`, the macOS keychain) or another credential folder.
fn touches_credentials(lower: &str) -> bool {
    if CREDENTIAL_PATHS.iter().any(|p| lower.contains(p)) || lower.contains("dump-keychain") {
        return true;
    }
    // `~/.claude` is the login; a project's own `.claude/` folder is not.
    lower.match_indices("/.claude").any(|(at, _)| home_prefixed(&lower[..at]))
}

fn home_prefixed(before: &str) -> bool {
    let named = ["~", "$home", "${home}", "/root", "$userprofile", "${userprofile}", "$env:userprofile", "%userprofile%"];
    if named.iter().any(|n| before.ends_with(n)) {
        return true;
    }
    let tail = before.rsplit(|c: char| c.is_whitespace() || c == '"' || c == '\'').next().unwrap_or("");
    let parts: Vec<&str> = tail.split('/').collect();
    // `/Users/x`, `/home/x`, and on Windows `c:/Users/x` or Git Bash's `/c/Users/x`.
    let drive = |p: &str| p.len() == 1 || p.ends_with(':');
    parts.len() >= 3
        && (parts[parts.len() - 3].is_empty() || drive(parts[parts.len() - 3]))
        && matches!(parts[parts.len() - 2], "users" | "home")
}

const SHELLS: [&str; 6] = ["bash", "sh", "zsh", "dash", "ksh", "fish"];

fn is_interpreter(program: &str) -> bool {
    ["python", "node", "perl", "ruby", "php", "deno", "bun", "lua"].iter().any(|p| program.starts_with(p))
}

fn basename(program: &str) -> &str {
    let name = program.rsplit(['/', '\\']).next().unwrap_or(program);
    match name.rsplit_once('.') {
        Some((stem, end)) if ["exe", "cmd", "bat"].iter().any(|e| end.eq_ignore_ascii_case(e)) => stem,
        _ => name,
    }
}

fn strip_quotes(s: &str) -> &str {
    s.trim_matches(|c| c == '\'' || c == '"')
}

/// An `Ask` or `Deny` found inside a payload is reported against the whole command.
fn restate(v: Verdict, action: &str) -> Verdict {
    match v {
        Verdict::Ask { gate, .. } => Verdict::Ask { gate, action: action.into() },
        Verdict::Deny { gate, reason, .. } => Verdict::Deny { gate, action: action.into(), reason },
        other => other,
    }
}

/// One word or redirect sign of a command, with quotes and backslashes taken off as the shell
/// would, so `"gh"` and `g\h` read as `gh`.
struct Token {
    text: String,
    redirect: bool,
}

fn tokens(segment: &str) -> Vec<Token> {
    fn flush(out: &mut Vec<Token>, cur: &mut String, started: &mut bool) {
        if *started {
            out.push(Token { text: std::mem::take(cur), redirect: false });
            *started = false;
        }
    }
    let mut out = vec![];
    let (mut cur, mut started, mut quote, mut escaped) = (String::new(), false, None::<char>, false);
    let mut chars = segment.chars().peekable();
    while let Some(c) = chars.next() {
        if escaped {
            cur.push(c);
            escaped = false;
        } else if c == '\\' && quote != Some('\'') {
            escaped = true;
            started = true;
        } else if let Some(q) = quote {
            if c == q {
                quote = None;
            } else {
                cur.push(c);
            }
        } else if c == '\'' || c == '"' {
            quote = Some(c);
            started = true;
        } else if c.is_whitespace() {
            flush(&mut out, &mut cur, &mut started);
        } else if c == '<' || c == '>' {
            // A number just before it is the stream it redirects, not a word.
            if started && cur.chars().all(|d| d.is_ascii_digit()) {
                cur.clear();
                started = false;
            }
            flush(&mut out, &mut cur, &mut started);
            let mut sign = c.to_string();
            while chars.peek() == Some(&c) {
                sign.push(c);
                chars.next();
            }
            out.push(Token { text: sign, redirect: true });
        } else {
            cur.push(c);
            started = true;
        }
    }
    flush(&mut out, &mut cur, &mut started);
    out
}

/// The words of a command, and the files its `>` and `>>` write.
fn words_and_writes(segment: &str) -> (Vec<String>, Vec<String>) {
    let (mut words, mut writes) = (vec![], vec![]);
    let mut sign: Option<String> = None;
    for t in tokens(segment) {
        if t.redirect {
            sign = Some(t.text);
        } else if let Some(sign) = sign.take() {
            if sign.starts_with('>') {
                writes.push(t.text);
            }
        } else {
            words.push(t.text);
        }
    }
    (words, writes)
}

/// Words that come before the command they introduce: assignments, shell keywords and the
/// prefixes that take no options of their own.
fn leads_in(word: &str) -> bool {
    (word.contains('=') && !word.starts_with('-'))
        || [
            "sudo", "env", "time", "nohup", "exec", "command", "nice", "builtin", "if", "then", "else", "elif", "do",
            "while", "until", "!", "{", "}", "coproc",
        ]
        .contains(&word)
}

/// Programs that run another command given in their arguments.
const WRAPPERS: [&str; 15] = [
    "sudo", "doas", "env", "time", "nice", "nohup", "timeout", "gtimeout", "xargs", "stdbuf", "setsid", "caffeinate",
    "ionice", "flock", "watch",
];

/// Programs that only read or print their arguments: after a wrapper, nothing past one is run.
const PRINTERS: [&str; 8] = ["echo", "printf", "grep", "egrep", "fgrep", "rg", "cat", "ls"];

/// The words of the command itself: past keywords and assignments, and past a wrapper such as
/// `timeout 60` or `xargs` to the first program after it that `known` recognises.
fn command_words<'a>(words: &'a [String], known: &dyn Fn(&str) -> bool) -> &'a [String] {
    let mut words = words;
    loop {
        let start = words.iter().position(|w| !leads_in(&w.to_ascii_lowercase())).unwrap_or(words.len());
        let skipped = &words[..start];
        let rest = &words[start..];
        let name = |w: &String| basename(w).to_ascii_lowercase();
        // `sudo -u x curl` and `env -i git`: the wrapper was a lead-in and its options remain.
        let wrapped = skipped.iter().any(|w| WRAPPERS.contains(&name(w).as_str()))
            && rest.first().is_some_and(|w| w.starts_with('-'));
        let from = if wrapped {
            0
        } else if rest.first().is_some_and(|w| WRAPPERS.contains(&name(w).as_str())) {
            1
        } else if rest.first().is_some_and(|w| name(w) == "find") {
            match rest.iter().position(|w| matches!(w.as_str(), "-exec" | "-execdir" | "-ok")) {
                Some(i) => i + 1,
                None => return rest,
            }
        } else {
            return rest;
        };
        let found = rest.iter().skip(from).position(|w| {
            let n = name(w);
            known(&n) || PRINTERS.contains(&n.as_str())
        });
        match found {
            Some(i) => words = &rest[from + i..],
            None => return rest,
        }
        if words.first().is_some_and(|w| !WRAPPERS.contains(&name(w).as_str())) {
            return words;
        }
    }
}

fn classify_segment(policy: &GatePolicy, segment: &str, depth: u8) -> Verdict {
    let lower = segment.to_ascii_lowercase();
    let (owned, _) = words_and_writes(&lower);
    let known = |p: &str| {
        matches!(p, "git" | "gh" | "eval")
            || OUTWARD_PROGRAMS.contains(&p)
            || SHELLS.contains(&p)
            || WRAPPERS.contains(&p)
            || is_interpreter(p)
    };
    let all: Vec<&str> = owned.iter().map(String::as_str).collect();
    let owned_words: Vec<String> = command_words(&owned, &known).to_vec();
    let words: Vec<&str> = owned_words.iter().map(String::as_str).collect();
    let words = &words[..];
    let program = basename(words.first().copied().unwrap_or(""));
    let word = |n: usize| words.get(n).copied().unwrap_or("");
    let action = segment.to_string();
    let ask = |gate| Verdict::Ask { gate, action: action.clone() };
    let deny = |reason: &str| Verdict::Deny { gate: None, action: action.clone(), reason: reason.into() };
    // Quotes taken off, so `npm "publish"` is still `npm publish`.
    let plain = format!("{lower}\n{}", all.join(" "));

    // The guard cannot read these shells' languages, so the founder is asked.
    if on_windows(policy) && matches!(program, "cmd" | "powershell" | "pwsh" | "wsl") {
        return ask(Gate::OutwardAction);
    }

    // A shell reading a payload (`bash -c '...'`) or `eval`: classify the payload as shell text.
    if SHELLS.contains(&program) {
        if let Some(i) = words.iter().position(|w| w.starts_with('-') && !w.starts_with("--") && w.contains('c')) {
            let payload = words[i + 1..].join(" ");
            return restate(classify_text(policy, &payload, depth + 1), &action);
        }
    }
    if program == "eval" {
        let payload = words[1..].join(" ");
        return restate(classify_text(policy, &payload, depth + 1), &action);
    }
    // An interpreter with inline code (`python -c`, `node -e`): read every word of the code as a
    // possible command, and treat network libraries and URLs as outward actions.
    if is_interpreter(program) {
        if let Some(i) = words.iter().position(|w| matches!(*w, "-c" | "-e" | "-p" | "-r" | "--eval" | "-E")) {
            let payload = words[i + 1..].join(" ");
            return restate(classify_code(policy, &payload, depth), &action);
        }
    }

    // No merge power: the agent can never merge, whatever the founder approved before.
    if program == "gh" && word(1) == "pr" && word(2) == "merge" {
        return deny(NO_MERGE);
    }
    if program == "gh" && word(1) == "api" && lower.contains("merge") {
        return deny(NO_MERGE);
    }
    if program == "git" {
        // Skip git's global options (`-C dir`, `-c k=v`, `--git-dir=...`) to find the subcommand.
        let mut i = 1;
        while let Some(w) = words.get(i) {
            if matches!(*w, "-c" | "--git-dir" | "--work-tree" | "--namespace") {
                i += 2;
            } else if w.starts_with('-') {
                i += 1;
            } else {
                break;
            }
        }
        if word(i) == "push" {
            return classify_push(policy, &words[i + 1..], i > 1, &action);
        }
    }
    if program == "gh" && word(1) == "pr" && word(2) == "ready" {
        return ask(Gate::PullRequestReady);
    }
    if RELEASE_COMMANDS.iter().any(|c| plain.contains(c)) {
        return ask(Gate::Release);
    }

    let migration = MIGRATION_TOOLS.iter().any(|t| plain.contains(t))
        || policy.migration_commands.iter().any(|c| !c.is_empty() && plain.contains(&c.to_ascii_lowercase()));
    if migration {
        return if targets_private_database(&policy.database.to_ascii_lowercase(), &all) {
            Verdict::Allow
        } else {
            ask(Gate::MigrationOrAuth)
        };
    }

    // Looking things up on GitHub changes nothing there: `gh issue list`, `gh pr view` and the like.
    // Anything that writes, and the raw `gh api`, still asks.
    if program == "gh" && is_gh_read(&["gh", word(1), word(2)]) && !lower.contains("--web") {
        return Verdict::Allow;
    }

    if OUTWARD_PROGRAMS.contains(&program) || program == "gh" {
        let hosts = hosts_in(segment);
        if program != "gh" && !hosts.is_empty() && hosts.iter().all(|h| host_allowed(policy, h)) {
            return Verdict::Allow;
        }
        return ask(Gate::OutwardAction);
    }
    Verdict::Allow
}

/// Inline code of another language. Its words are tried as the start of a command (so
/// `os.system('gh pr merge 1')` and `["git", "push", "origin", "main"]` are read), and network
/// libraries or URLs ask unless every host is allowed.
fn classify_code(policy: &GatePolicy, code: &str, depth: u8) -> Verdict {
    let lower = code.to_ascii_lowercase();
    if touches_credentials(&slashed(policy, &lower)) {
        return credentials_denied(code);
    }
    let tokens: Vec<&str> = lower
        .split(|c: char| !(c.is_alphanumeric() || matches!(c, '-' | '_' | '.' | '/' | ':' | '~' | '$' | '{' | '}')))
        .filter(|t| !t.is_empty())
        .collect();
    let mut worst = Verdict::Allow;
    for i in 0..tokens.len() {
        worst = worse(worst, classify_segment(policy, &tokens[i..].join(" "), depth + 1));
    }
    for inner in substitutions(code) {
        worst = worse(worst, classify_text(policy, &inner, depth + 1));
    }
    const NETWORK: [&str; 9] =
        ["urllib", "requests", "socket", "fetch", "http.client", "axios", "urlopen", "https://", "http://"];
    if NETWORK.iter().any(|n| lower.contains(n)) {
        let hosts = hosts_in(code);
        if hosts.is_empty() || !hosts.iter().all(|h| host_allowed(policy, h)) {
            worst = worse(worst, Verdict::Ask { gate: Gate::OutwardAction, action: code.into() });
        }
    }
    worst
}

/// `git push`: only the card's own branch, never forced, never the base branch. `args` are the
/// words after `push`; `global_opts` is true when git was given `-C`, `-c` or similar first.
fn classify_push(policy: &GatePolicy, args: &[&str], global_opts: bool, action: &str) -> Verdict {
    let deny = |reason: &str| Verdict::Deny { gate: None, action: action.into(), reason: reason.into() };
    let base = policy.base_branch.to_ascii_lowercase();
    let own = policy.branch.to_ascii_lowercase();
    // Force, delete and mirror in any spelling: `--force*`, `-f`, `-fu`, `--delete`, `-d`, `+ref`, `:ref`.
    let forced = args.iter().any(|w| {
        w.starts_with("--force")
            || matches!(*w, "--mirror" | "--delete" | "--prune")
            || (w.starts_with('-') && !w.starts_with("--") && (w.contains('f') || w.contains('d')))
            || w.starts_with('+')
            || w.starts_with(':')
    });
    if forced {
        return deny(NO_FORCE);
    }
    // A target is the branch name on either side of `src:dst`, without `refs/heads/`.
    let name = |w: &str| w.rsplit(':').next().unwrap_or(w).trim_start_matches("refs/heads/").to_string();
    let targets: Vec<String> = args.iter().filter(|w| !w.starts_with('-') && **w != "origin").map(|w| name(w)).collect();
    if targets.iter().any(|t| *t == base || t == "master") {
        return deny(NO_BASE);
    }
    let only_own = !own.is_empty() && !targets.is_empty() && targets.iter().all(|t| *t == own || t == "head");
    if only_own && !global_opts {
        Verdict::Allow
    } else {
        Verdict::Ask { gate: Gate::OutwardAction, action: action.into() }
    }
}

/// A migration passes only when the card's private database is its *target*: a database URL
/// whose database is the card's, or a database flag or variable (`--database x`,
/// `DATABASE_URL=...`) naming it, either spelled out or as `$FACTORY_DB_NAME`, which the board
/// pins to the card's database in the run's environment. Appearing anywhere else (a comment, an
/// echo, another argument) does not count, and any other database URL on the line blocks.
fn targets_private_database(db: &str, words: &[&str]) -> bool {
    let is_card_db = |name: &str| {
        let name = strip_quotes(name);
        (!db.is_empty() && name == db) || name == "$factory_db_name" || name == "${factory_db_name}"
    };
    let database_of_url = |v: &str| {
        let path = v.split(['?', '#']).next().unwrap_or(v);
        path.rsplit('/').next().unwrap_or(path).to_string()
    };
    let mut found = false;
    let mut previous_flag_names_database = false;
    for word in words {
        let (key, value) = match word.split_once('=') {
            Some((k, v)) if k.starts_with('-') || (!k.is_empty() && k.chars().all(|c| c.is_alphanumeric() || c == '_')) => {
                (Some(k), strip_quotes(v))
            }
            _ => (None, strip_quotes(word)),
        };
        let names_database = |k: &str| {
            let k = k.to_ascii_lowercase();
            k.contains("database") || k.contains("db") || k.contains("url") || k.contains("name")
        };
        if value.contains("://") {
            if !is_card_db(&database_of_url(value)) {
                return false;
            }
            found = true;
        } else if key.map_or(previous_flag_names_database, names_database) && is_card_db(value) {
            found = true;
        }
        previous_flag_names_database = key.is_none() && word.starts_with('-') && names_database(word);
    }
    found
}

/// Hosts named in URLs inside a piece of text.
fn hosts_in(text: &str) -> Vec<String> {
    let mut out = vec![];
    for scheme in ["https://", "http://"] {
        let mut rest = text;
        while let Some(i) = rest.find(scheme) {
            let after = &rest[i + scheme.len()..];
            let end = after
                .find(|c: char| matches!(c, '/' | ':' | '?' | '#' | ' ' | '"' | '\''))
                .unwrap_or(after.len());
            out.push(after[..end].to_ascii_lowercase());
            rest = &after[end..];
        }
    }
    out
}

fn host_allowed(policy: &GatePolicy, host: &str) -> bool {
    policy.outward_allow.iter().any(|a| {
        let a = a.to_ascii_lowercase();
        host == a || host.ends_with(&format!(".{a}"))
    })
}

/// Plain words for the approval screen.
pub fn explain(gate: Gate, action: &str, policy: &GatePolicy) -> String {
    match gate {
        Gate::MigrationOrAuth => format!(
            "The agent wants to run a database migration, but not against this card's private database ({}). That could change a shared database. The command: {action}",
            policy.database
        ),
        Gate::OutwardAction => format!(
            "The agent wants to reach outside this machine, which the project has not allowed. The action: {action}"
        ),
        Gate::PullRequestReady => format!(
            "The agent wants to mark a pull request ready for review. Only you decide that. The action: {action}"
        ),
        Gate::Release => format!("The agent wants to publish or deploy something. The action: {action}"),
        Gate::PlanApproval => {
            format!("The agent wants to act on a plan you have not approved. The action: {action}")
        }
        Gate::RuleChange => format!("The agent wants to change the board's own rules. The action: {action}"),
    }
}

/// Match a path against a glob: `*` within a folder, `**` across folders, `?` one character.
pub fn glob_match(pattern: &str, path: &str) -> bool {
    fn go(p: &[u8], s: &[u8]) -> bool {
        match p.first() {
            None => s.is_empty(),
            Some(b'*') if p.get(1) == Some(&b'*') => {
                let rest = if p.get(2) == Some(&b'/') { &p[3..] } else { &p[2..] };
                (0..=s.len()).any(|i| go(rest, &s[i..]))
            }
            Some(b'*') => {
                let mut i = 0;
                loop {
                    if go(&p[1..], &s[i..]) {
                        return true;
                    }
                    if i >= s.len() || s[i] == b'/' {
                        return false;
                    }
                    i += 1;
                }
            }
            Some(b'?') => !s.is_empty() && s[0] != b'/' && go(&p[1..], &s[1..]),
            Some(c) => s.first() == Some(c) && go(&p[1..], &s[1..]),
        }
    }
    go(pattern.as_bytes(), path.as_bytes())
}
