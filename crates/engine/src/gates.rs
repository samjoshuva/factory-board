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
    /// A pull request leaving draft. The founder decides.
    PullRequestReady,
    /// Publishing or deploying.
    Release,
    /// Anything that reaches outside this machine.
    OutwardAction,
}

impl Gate {
    pub fn label(self) -> &'static str {
        match self {
            Gate::PlanApproval => "Plan approval",
            Gate::MigrationOrAuth => "Migration or auth change",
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
    pub grants: Vec<Grant>,
    pub denied: Vec<DeniedAction>,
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

    let verdict = match tool {
        "Bash" => classify_bash(policy, &text("command")),
        "Edit" | "Write" | "MultiEdit" | "NotebookEdit" => {
            let path = [text("file_path"), text("notebook_path")].concat();
            classify_edit(&path)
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
        t if t.starts_with("mcp__") => {
            Verdict::Ask { gate: Gate::OutwardAction, action: format!("{t} (an external tool)") }
        }
        _ => Verdict::Allow,
    };
    apply_decisions(policy, verdict)
}

/// Run the founder's earlier decisions over an `Ask`.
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

fn classify_edit(path: &str) -> Verdict {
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
    let mut worst = Verdict::Allow;
    for segment in command.split(|c| c == ';' || c == '\n' || c == '|' || c == '&') {
        let segment = segment.trim();
        if segment.is_empty() {
            continue;
        }
        let v = classify_segment(policy, segment);
        if rank(&v) > rank(&worst) {
            worst = v;
        }
    }
    worst
}

const NO_MERGE: &str = "the agent has no merge power; only the founder merges";

fn classify_segment(policy: &GatePolicy, segment: &str) -> Verdict {
    let lower = segment.to_ascii_lowercase();
    let all: Vec<&str> = lower.split_whitespace().collect();
    // Skip a leading `sudo`, `env`, `time` and VAR=value words to find the program.
    let start = all
        .iter()
        .position(|w| !(w.contains('=') && !w.starts_with('-')) && !["sudo", "env", "time", "nohup"].contains(w))
        .unwrap_or(all.len());
    let words = &all[start..];
    let program = words.first().copied().unwrap_or("");
    let word = |n: usize| words.get(n).copied().unwrap_or("");
    let action = segment.to_string();
    let ask = |gate| Verdict::Ask { gate, action: action.clone() };
    let deny = |reason: &str| Verdict::Deny { gate: None, action: action.clone(), reason: reason.into() };

    // No merge power: the agent can never merge, whatever the founder approved before.
    if program == "gh" && word(1) == "pr" && word(2) == "merge" {
        return deny(NO_MERGE);
    }
    if program == "gh" && word(1) == "api" && lower.contains("merge") {
        return deny(NO_MERGE);
    }
    if program == "git" && word(1) == "push" {
        let base = policy.base_branch.to_ascii_lowercase();
        let own = policy.branch.to_ascii_lowercase();
        let targets: Vec<&str> =
            words[2..].iter().copied().filter(|w| !w.starts_with('-') && *w != "origin").collect();
        let hits_base = targets
            .iter()
            .any(|w| *w == base || w.ends_with(&format!(":{base}")) || *w == "master");
        if hits_base {
            return deny("the agent may push only its own card branch, never the base branch");
        }
        let only_own = !own.is_empty()
            && !targets.is_empty()
            && targets.iter().all(|w| *w == own || w.ends_with(&format!(":{own}")) || *w == "head");
        return if only_own { Verdict::Allow } else { ask(Gate::OutwardAction) };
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
        let db = policy.database.to_ascii_lowercase();
        let private = (!db.is_empty() && lower.contains(&db)) || lower.contains("factory_db_name");
        return if private { Verdict::Allow } else { ask(Gate::MigrationOrAuth) };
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
