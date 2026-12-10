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
    /// Planning to Ready. A move rule, enforced by `MoveCard`.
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

/// The files that set checks, limits, gated paths and workflows. A change to one is always gated at
/// merge; no project file can turn this off.
pub const RULE_FILES: [&str; 2] = [crate::config::CONFIG_FILE, crate::workflow::WORKFLOW_FILE];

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
    pub grants: Vec<Grant>,
    pub denied: Vec<DeniedAction>,
    /// A Project without Git: the one folder this Card may write in. `None` for a worktree run.
    #[serde(default)]
    pub card_folder: Option<String>,
    /// The folder holding every Card's folder. Nothing in it but `card_folder` may be written.
    #[serde(default)]
    pub cards_root: Option<String>,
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
    let input = value.get("tool_input").cloned().unwrap_or(serde_json::Value::Null);
    let text = |key: &str| input.get(key).and_then(|v| v.as_str()).unwrap_or("").to_string();

    if policy.read_only && !SAFE_TOOLS.contains(&tool) && !(tool == "Bash" && is_gh_lookup(&text("command"))) {
        let detail = ["command", "file_path", "notebook_path", "url"].map(|k| text(k)).concat();
        return Verdict::Deny {
            gate: None,
            action: format!("{tool} {detail}").trim_end().to_string(),
            reason: "this run only reads: use Read, Glob, Grep, or one read-only gh command such as `gh issue view 12`".into(),
        };
    }

    let verdict = match tool {
        "Bash" => worse(classify_bash(policy, &text("command")), outside_own_folder_bash(policy, &text("command"))),
        "Edit" | "Write" | "MultiEdit" | "NotebookEdit" => {
            let path = [text("file_path"), text("notebook_path")].concat();
            worse(classify_edit(&path), outside_own_folder_edit(policy, &path))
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
                reason: "this phase does not list that connected tool. Fix: add it to the phase's tools in workflow.toml".into(),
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
    let joined = if path.starts_with('/') { path.to_string() } else { format!("{base}/{path}") };
    let mut parts: Vec<&str> = vec![];
    for part in joined.split('/') {
        match part {
            "" | "." => {}
            ".." => {
                parts.pop();
            }
            p => parts.push(p),
        }
    }
    format!("/{}", parts.join("/"))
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
    path == root || path.starts_with(&format!("{root}/"))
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
        let into_root = word.starts_with('/') && {
            let abs = normalise("/", word);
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
    let p = path.trim_start_matches("./");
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
    if touches_credentials(&lower) {
        return credentials_denied(text);
    }
    let mut worst = Verdict::Allow;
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
        if matches!(c, ';' | '\n' | '|' | '&') {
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

/// Folders and files under a home folder that hold logins or keys. Matched after a `/`, so
/// `~/.ssh`, `$HOME/.ssh` and `/Users/x/.ssh` all hit. A fence: it cannot see a `cd ~` first.
const CREDENTIAL_PATHS: [&str; 16] = [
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
    if before.ends_with('~') || before.ends_with("$home") || before.ends_with("${home}") || before.ends_with("/root") {
        return true;
    }
    let tail = before.rsplit(|c: char| c.is_whitespace() || c == '"' || c == '\'').next().unwrap_or("");
    let parts: Vec<&str> = tail.split('/').collect();
    parts.len() >= 3 && parts[parts.len() - 3].is_empty() && matches!(parts[parts.len() - 2], "users" | "home")
}

const SHELLS: [&str; 6] = ["bash", "sh", "zsh", "dash", "ksh", "fish"];

fn is_interpreter(program: &str) -> bool {
    ["python", "node", "perl", "ruby", "php", "deno", "bun", "lua"].iter().any(|p| program.starts_with(p))
}

fn basename(program: &str) -> &str {
    program.rsplit('/').next().unwrap_or(program)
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

fn classify_segment(policy: &GatePolicy, segment: &str, depth: u8) -> Verdict {
    let lower = segment.to_ascii_lowercase();
    let all: Vec<&str> = lower.split_whitespace().collect();
    // Skip a leading `sudo`, `env`, `time` and VAR=value words to find the program.
    let start = all
        .iter()
        .position(|w| {
            !(w.contains('=') && !w.starts_with('-'))
                && !["sudo", "env", "time", "nohup", "exec", "command", "nice", "builtin"].contains(w)
        })
        .unwrap_or(all.len());
    let words = &all[start..];
    let program = basename(words.first().copied().unwrap_or(""));
    let word = |n: usize| words.get(n).copied().unwrap_or("");
    let action = segment.to_string();
    let ask = |gate| Verdict::Ask { gate, action: action.clone() };
    let deny = |reason: &str| Verdict::Deny { gate: None, action: action.clone(), reason: reason.into() };

    // A shell reading a payload (`bash -c '...'`) or `eval`: classify the payload as shell text.
    if SHELLS.contains(&program) {
        if let Some(i) = words.iter().position(|w| w.starts_with('-') && !w.starts_with("--") && w.contains('c')) {
            let payload = words[i + 1..].join(" ");
            return restate(classify_text(policy, strip_quotes(&payload), depth + 1), &action);
        }
    }
    if program == "eval" {
        let payload = words[1..].join(" ");
        return restate(classify_text(policy, strip_quotes(&payload), depth + 1), &action);
    }
    // An interpreter with inline code (`python -c`, `node -e`): read every word of the code as a
    // possible command, and treat network libraries and URLs as outward actions.
    if is_interpreter(program) {
        if let Some(i) = words.iter().position(|w| matches!(*w, "-c" | "-e" | "-p" | "-r" | "--eval" | "-E")) {
            let payload = words[i + 1..].join(" ");
            return restate(classify_code(policy, strip_quotes(&payload), depth), &action);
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
    if RELEASE_COMMANDS.iter().any(|c| lower.contains(c)) {
        return ask(Gate::Release);
    }

    let migration = MIGRATION_TOOLS.iter().any(|t| lower.contains(t))
        || policy.migration_commands.iter().any(|c| !c.is_empty() && lower.contains(&c.to_ascii_lowercase()));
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
    if touches_credentials(&lower) {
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
