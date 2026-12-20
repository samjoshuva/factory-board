//! The Codebase file (`project.toml`, or a root `factory.toml` from before): types, loading and plain-language validation.
//!
//! The file is versioned with the code. It never holds secret values and never points at a
//! database that is not on this machine. Every problem names its line and the fix.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

/// The Codebase file. New files are written here.
pub const CONFIG_FILE: &str = "project.toml";
/// The name the Codebase file had before; read when there is no `project.toml`.
pub const LEGACY_CONFIG_FILE: &str = "factory.toml";

/// A Codebase's file as found on disk.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Found {
    /// `project.toml` or `factory.toml`: the one in use.
    pub path: &'static str,
    pub text: String,
    /// Set when both files exist: `factory.toml` is not read.
    pub ignored: Option<&'static str>,
}

/// Read the Codebase file: `project.toml` first, else `factory.toml`; `None` when neither exists.
pub fn find(files: &dyn crate::ports::RepoFiles, repo: &str) -> Result<Option<Found>, crate::EngineError> {
    if let Some(text) = files.read(repo, CONFIG_FILE)? {
        let ignored = files.exists(repo, LEGACY_CONFIG_FILE)?.then_some(LEGACY_CONFIG_FILE);
        return Ok(Some(Found { path: CONFIG_FILE, text, ignored }));
    }
    Ok(files.read(repo, LEGACY_CONFIG_FILE)?.map(|text| Found { path: LEGACY_CONFIG_FILE, text, ignored: None }))
}

/// Where the Codebase file is (or, when there is none, will be written).
pub fn path_of(files: &dyn crate::ports::RepoFiles, repo: &str) -> Result<&'static str, crate::EngineError> {
    Ok(find(files, repo)?.map_or(CONFIG_FILE, |f| f.path))
}

/// Whether the text of a changed file is a Codebase file's name.
pub fn is_file(path: &str) -> bool {
    path == CONFIG_FILE || path == LEGACY_CONFIG_FILE
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ProjectConfig {
    pub repo: RepoSection,
    #[serde(default)]
    pub agent: AgentSection,
    #[serde(default)]
    pub worktree: WorktreeSection,
    /// What must be running on this machine before the project's commands can work, in order.
    #[serde(default)]
    pub services: Vec<Service>,
    #[serde(default)]
    pub checks: Vec<Check>,
    #[serde(default)]
    pub proof: ProofSection,
    #[serde(default)]
    pub gates: GatesSection,
    #[serde(default)]
    pub limits: LimitsSection,
    #[serde(default)]
    pub instructions: InstructionsSection,
    #[serde(default)]
    pub sandbox: SandboxSection,
    #[serde(default)]
    pub autopilot: AutopilotSection,
    #[serde(default)]
    pub review: ReviewSection,
    #[serde(default)]
    pub readiness: ReadinessSection,
}

/// Whether the board waits for the Project to be ready before a Card's first build.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(rename_all = "lowercase")]
pub enum BeforeBuild {
    /// Try the Project, and hold a Card whose needs are not ready. The default.
    #[default]
    Hold,
    /// Show the list and hold nothing.
    Tell,
    /// Try nothing unless a person asks.
    Off,
}

/// `[readiness]`: what the board does about a Project that is not ready.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ReadinessSection {
    /// Absent: what the board's own default is (`hold` in the app).
    #[serde(default)]
    pub before_build: Option<BeforeBuild>,
}

/// What the reviewer of a checks phase with `review` is given besides the diff.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ReviewSection {
    /// The project's agentic end-to-end suite. The board runs it in the card's worktree before
    /// the reviewer starts; its exit status alone says whether it passed. May use `{db}` and `{card}`.
    pub e2e: Option<String>,
    /// The model of the judge, the checklist scorer and the reviewer. They read and answer, so a
    /// small one does: absent means `haiku`, not the model that builds.
    #[serde(default)]
    pub model: Option<String>,
    /// Their effort. Absent: `low`.
    #[serde(default)]
    pub effort: Option<Effort>,
    /// How many times the reviewer may look at one card. Each Proving run asks again, so a card
    /// the Worker keeps reworking would otherwise be reviewed without end. After this many, Proving
    /// runs without the reviewer and says so; the founder still reviews at the gate. Absent: 2.
    #[serde(default)]
    pub max_reviews: Option<u32>,
}

impl ReviewSection {
    /// The model the reviewing agents run on.
    pub fn model(&self) -> &str {
        self.model.as_deref().map(str::trim).filter(|m| !m.is_empty()).unwrap_or("haiku")
    }
    pub fn effort(&self) -> Effort {
        self.effort.unwrap_or(Effort::Low)
    }
    pub fn max_reviews(&self) -> u32 {
        self.max_reviews.unwrap_or(2)
    }
}

/// How far the Orchestrator goes on its own in this project. Everything is off unless the file
/// says so. Merging is never the Orchestrator's: `merge_when_proved` lets the board do it.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct AutopilotSection {
    /// An issue or Task carrying the ready label (`ready_label`) with acceptance criteria is built
    /// as written, with no plan to approve. Labelling it is the founder's planning.
    #[serde(default)]
    pub build_ready_issues: bool,
    /// The label that marks work ready to build as written. Unset or empty: `ready-for-agent`.
    /// Compared without case, on GitHub issues and dpaperwork Tasks alike.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ready_label: Option<String>,
    /// When Proving passes, the Orchestrator may send the card to review and open the draft pull request.
    #[serde(default)]
    pub open_pull_request: bool,
    /// The board itself merges what is fully proved, with no click: every check, proof and
    /// criterion passed, a reviewer cleared it, no gated path or rule file changed, and on GitHub
    /// nothing has failed, is running, or was asked for. Anything else waits for a person. Needs
    /// the Orchestrator on. Absent: off, and merging is always the founder's.
    #[serde(default)]
    pub merge_when_proved: bool,
    /// The routine moves are made by the board's own rules, not by an Orchestrator turn: a Worker
    /// that finished is proved, a failed Proving sends the Worker back with the failure, a Card
    /// that may start as written starts when a slot is free. The Orchestrator is woken only for
    /// what needs judgement: a plan to draft, a path to choose, a question, the founder's words.
    /// Needs the Orchestrator on. Absent: off.
    #[serde(default)]
    pub routine_by_rules: bool,
}

/// The ready label when a project file names none.
pub const DEFAULT_READY_LABEL: &str = "ready-for-agent";

impl AutopilotSection {
    /// The label that marks work ready to build as written.
    pub fn ready_label(&self) -> &str {
        self.ready_label.as_deref().map(str::trim).filter(|l| !l.is_empty()).unwrap_or(DEFAULT_READY_LABEL)
    }
}

/// The sandboxes an agent run can be put in.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(rename_all = "lowercase")]
pub enum AgentSandbox {
    Docker,
}

/// What the project's commands may reach beyond the sandbox's defaults.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct SandboxSection {
    /// Where the agent's writing runs happen. Absent: on this machine. `"docker"`: in a Docker
    /// Sandbox (ADR 0012).
    #[serde(default)]
    pub agent: Option<AgentSandbox>,
    /// Setup to run inside the agent's sandbox in place of `[worktree] setup`, for when that
    /// needs something only this machine has, such as a database. Absent: the same commands.
    #[serde(default)]
    pub setup: Option<Vec<String>>,
    /// Hosts they may reach, besides localhost.
    #[serde(default)]
    pub domains: Vec<String>,
    /// Folders they may write besides the Card's own, such as package caches.
    #[serde(default)]
    pub write: Vec<String>,
    /// Unix sockets they may connect to, such as a database's.
    #[serde(default)]
    pub unix_sockets: Vec<String>,
    /// Commands, written exactly as above, that run with no sandbox because they cannot work in one.
    #[serde(default)]
    pub unsandboxed: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct RepoSection {
    pub base_branch: String,
    /// Merge method per target branch: "squash", "merge" or "rebase".
    #[serde(default)]
    pub merge_method: BTreeMap<String, MergeMethod>,
}

impl RepoSection {
    /// The merge method for a target branch; squash when the branch is not listed.
    pub fn merge_method_for(&self, branch: &str) -> &'static str {
        self.merge_method_of(branch).as_str()
    }

    /// The same, as a value.
    pub fn merge_method_of(&self, branch: &str) -> MergeMethod {
        self.merge_method.get(branch).copied().unwrap_or(MergeMethod::Squash)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum MergeMethod {
    Squash,
    Merge,
    Rebase,
}

impl MergeMethod {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Squash => "squash",
            Self::Merge => "merge",
            Self::Rebase => "rebase",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum AgentKind {
    #[default]
    Claude,
}

/// How hard the agent thinks before it acts. More costs more and takes longer.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(rename_all = "lowercase")]
pub enum Effort {
    Low,
    Medium,
    High,
    Xhigh,
    Max,
}

impl Effort {
    pub const ALL: [Self; 5] = [Self::Low, Self::Medium, Self::High, Self::Xhigh, Self::Max];

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Low => "low",
            Self::Medium => "medium",
            Self::High => "high",
            Self::Xhigh => "xhigh",
            Self::Max => "max",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct AgentSection {
    #[serde(default)]
    pub agent: AgentKind,
    pub model: Option<String>,
    /// No entry: the agent's own default for the model.
    pub effort: Option<Effort>,
    /// Gone: a phase names the Project's skills instead (`skills` in `blueprint.toml`).
    #[serde(default, skip_serializing)]
    #[schemars(skip)]
    pub build_skill: Option<crate::blueprint::Retired>,
    /// Fall back to an API key instead of the local login. The key itself is never in the file.
    #[serde(default)]
    pub api_key_switch: bool,
    /// Names (not values) of the environment variables the agent and the project's commands may see.
    #[serde(default)]
    pub allowed_env: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct WorktreeSection {
    #[serde(default)]
    pub setup: Vec<String>,
    #[serde(default)]
    pub teardown: Vec<String>,
}

/// Something the project's commands need running on this machine, such as a database. Shared by
/// every Card and left running.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Service {
    pub name: String,
    /// Command that succeeds only when the service answers, for example `pg_isready -h localhost`.
    pub ready: String,
    /// Command that starts it, run in the project's folder when `ready` fails. It may return
    /// (`docker start ...`) or stay in the foreground. It runs outside the sandbox.
    pub start: String,
    /// Seconds to wait for `ready` after `start` (default 120).
    #[serde(default = "default_service_secs")]
    pub ready_timeout_secs: u64,
}

/// Long enough for a first start that downloads an image.
fn default_service_secs() -> u64 {
    120
}

/// An ordered, named done-check.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Check {
    pub name: String,
    pub command: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ProofSection {
    #[serde(default)]
    pub screenshot: Vec<ScreenshotRecipe>,
    pub performance: Option<PerformanceRecipe>,
    /// Behaviour or data proof: a failing-first test plus a query or record count.
    pub behaviour: Option<BehaviourRecipe>,
}

/// Recipe for behaviour or data proof.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct BehaviourRecipe {
    /// The test command. It runs against the base branch with the card's new test files on top
    /// (it must fail), then in the card's worktree (it must pass). May use `{db}`, `{card}` and
    /// `{files}`: the changed files matching `test_paths`, shell-quoted and space separated.
    /// Without `{files}` the command runs as written.
    pub test: String,
    /// Globs of test files; the card's changed files matching them are the failing-first tests.
    pub test_paths: Vec<String>,
    /// A query or record count run on the card's private database after the test passes.
    pub query: Option<String>,
    /// Unused, accepted so older files still load: the approved plan links criteria to Proof.
    #[serde(default)]
    pub criteria: Vec<u32>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ScreenshotRecipe {
    pub name: String,
    pub url: String,
    /// Command that starts the app for the shot.
    pub serve: Option<String>,
    /// Command that loads seed data.
    pub seed: Option<String>,
    #[serde(default = "default_viewport")]
    pub viewport: String,
    #[serde(default = "default_themes")]
    pub themes: Vec<String>,
    #[serde(default = "default_role")]
    pub role: String,
    /// Command that takes one screenshot (for example a Playwright script). It gets
    /// FACTORY_SHOT_OUT (PNG path), FACTORY_SHOT_URL, FACTORY_SHOT_VIEWPORT, FACTORY_SHOT_THEME,
    /// FACTORY_SHOT_ROLE, and FACTORY_SHOT_SERVE / FACTORY_SHOT_SEED when set.
    pub capture: Option<String>,
    /// Without `capture`: a URL on this machine that answers once `serve` is ready. The board
    /// waits for it, then opens `url` in its own browser.
    pub ready_url: Option<String>,
    /// Seconds to wait for `ready_url` (default 60).
    pub ready_timeout_secs: Option<u64>,
    /// Without `capture`: how to sign in before the page is opened. Database statements first,
    /// then requests; the browser keeps the cookies the requests set.
    #[serde(default)]
    pub login: Vec<LoginStep>,
    /// Unused, accepted so older files still load: the approved plan links criteria to Proof.
    #[serde(default)]
    pub criteria: Vec<u32>,
}

/// One step of a login: either `sql` (run with psql on the card's database) or `request` (an
/// HTTP request to a page on this machine, `body` as JSON, `method` POST unless named).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct LoginStep {
    pub sql: Option<String>,
    pub request: Option<String>,
    pub method: Option<String>,
    pub body: Option<String>,
}

/// Whether `url` is an http page on this machine (`localhost` or `127.0.0.1`).
pub fn is_local_url(url: &str) -> bool {
    // `{port}` becomes the card's own port before anything is opened.
    let url = url.replacen(":{port}", ":1", 1);
    let Some(rest) = url.strip_prefix("http://") else { return false };
    let host = rest.split(['/', '?', '#']).next().unwrap_or("");
    let host = host.rsplit_once(':').map_or(host, |(h, port)| if port.chars().all(|c| c.is_ascii_digit()) { h } else { host });
    host == "localhost" || host == "127.0.0.1"
}

fn default_viewport() -> String {
    "390x844".into()
}
fn default_themes() -> Vec<String> {
    vec!["light".into(), "dark".into()]
}
fn default_role() -> String {
    "member".into()
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct PerformanceRecipe {
    /// A production build.
    pub build: String,
    pub run: String,
    #[serde(default = "default_warmup")]
    pub warmup: u32,
    #[serde(default = "default_runs")]
    pub runs: u32,
    /// Unused, accepted so older files still load: the approved plan links criteria to Proof.
    #[serde(default)]
    pub criteria: Vec<u32>,
}

fn default_warmup() -> u32 {
    1
}
fn default_runs() -> u32 {
    5
}

#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct GatesSection {
    #[serde(default)]
    pub migration_paths: Vec<String>,
    #[serde(default)]
    pub migration_commands: Vec<String>,
    #[serde(default)]
    pub auth_paths: Vec<String>,
    /// Hosts the agent may reach without asking (outward actions are asked about otherwise).
    #[serde(default)]
    pub outward_allow: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct LimitsSection {
    #[serde(default = "default_concurrency")]
    pub concurrency: u32,
    /// How often a failing check sends the card back to Building before it stops as needs you.
    #[serde(default = "default_retries")]
    pub retries: u32,
    /// Minutes one project command (setup, a Check, a Proof command) may run before it is stopped
    /// and the card waits for the founder.
    #[serde(default = "default_command_minutes")]
    pub command_minutes: u32,
    /// Cost cap per card, in US dollars.
    pub cost_usd_per_card: Option<f64>,
    /// Agent turn cap per card. Defaults to `DEFAULT_MAX_TURNS`; raise it in the Codebase file for longer work.
    #[serde(default = "default_max_turns")]
    pub max_turns_per_card: Option<u32>,
    /// Accepted so project files written for the old Autopilot still load. It no longer starts
    /// anything: the Orchestrator's switch is the founder's and is off until they turn it on.
    #[serde(default)]
    pub autopilot: Option<bool>,
}

impl Default for LimitsSection {
    fn default() -> Self {
        Self { concurrency: 1, retries: 2, command_minutes: default_command_minutes(), cost_usd_per_card: None, max_turns_per_card: default_max_turns(), autopilot: None }
    }
}

/// A generous ceiling so a runaway agent stops as Needs you instead of running unbounded.
pub const DEFAULT_MAX_TURNS: u32 = 200;

fn default_max_turns() -> Option<u32> {
    Some(DEFAULT_MAX_TURNS)
}

/// Long enough for a slow build and test run; short enough that a hang is seen the same day.
fn default_command_minutes() -> u32 {
    30
}

impl LimitsSection {
    pub fn command_time(&self) -> std::time::Duration {
        std::time::Duration::from_secs(u64::from(self.command_minutes) * 60)
    }
}

fn default_concurrency() -> u32 {
    1
}
pub(crate) fn default_retries() -> u32 {
    2
}

#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct InstructionsSection {
    /// Rules files the agent reads, relative to the repo root (CLAUDE.md, AGENTS.md).
    #[serde(default)]
    pub files: Vec<String>,
}

/// One validation problem: where it is and how to fix it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ConfigProblem {
    pub line: Option<usize>,
    pub message: String,
}

impl std::fmt::Display for ConfigProblem {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self.line {
            Some(n) => write!(f, "line {n}: {}", self.message),
            None => write!(f, "{}", self.message),
        }
    }
}

fn problem(line: Option<usize>, message: impl Into<String>) -> ConfigProblem {
    ConfigProblem { line, message: message.into() }
}

/// Parse and validate the file text. Every problem found is returned, not just the first.
pub fn parse(text: &str) -> Result<ProjectConfig, Vec<ConfigProblem>> {
    // Safety scan first: a file with a secret must be rejected whatever else it says.
    let mut problems = Vec::new();
    for (i, line) in text.lines().enumerate() {
        for message in line_problems(line) {
            problems.push(problem(Some(i + 1), message));
        }
    }

    let text = &*crate::schema::without_extensions(text);
    let config: ProjectConfig = match toml::from_str(text) {
        Ok(c) => c,
        Err(e) => {
            let line = e.span().map(|s| text[..s.start.min(text.len())].matches('\n').count() + 1);
            // Name the setting on that line, so a wrong type points at the key.
            let key = line
                .and_then(|l| text.lines().nth(l - 1))
                .and_then(|l| l.split('=').next())
                .map(|k| k.trim().to_string())
                .filter(|k| !k.is_empty() && !k.starts_with('[') && !k.starts_with('#'));
            let at = key.map(|k| format!(" (setting `{k}`)")).unwrap_or_default();
            problems.push(problem(
                line,
                format!(
                    "{}{at}. Fix: check the spelling and type of this entry against the example in the Factory repo's own project.toml.",
                    e.message().trim_end_matches('.')
                ),
            ));
            return Err(problems);
        }
    };
    problems.extend(check_values(&config, text));
    if problems.is_empty() {
        Ok(config)
    } else {
        problems.sort_by_key(|p| p.line.unwrap_or(0));
        Err(problems)
    }
}

/// Join problems into one message, a line each.
pub fn describe(problems: &[ConfigProblem]) -> String {
    problems.iter().map(|p| p.to_string()).collect::<Vec<_>>().join("\n")
}

/// A recipe the board's own browser takes: only pages on this machine, a ready URL when the
/// app is started, and a login that is one of two steps and in order.
fn browser_recipe_problems(r: &ScreenshotRecipe, text: &str) -> Vec<ConfigProblem> {
    let mut out = vec![];
    let name = &r.name;
    let line = locate(text, &[&format!("\"{name}\"")]);
    let local = |what: &str, url: &str| {
        (!is_local_url(url)).then(|| {
            problem(line, format!("{what} \"{url}\" of the recipe \"{name}\" is not a page on this machine. Fix: use an http://localhost or http://127.0.0.1 address; the board's browser opens nothing else."))
        })
    };
    out.extend(local("url", &r.url));
    if let Some(u) = &r.ready_url {
        out.extend(local("ready_url", u));
    }
    if r.serve.is_some() && r.ready_url.is_none() {
        out.push(problem(line, format!("the recipe \"{name}\" starts the app with `serve` but has no `ready_url`. Fix: add a localhost address that answers when the app is ready, for example http://localhost:3000/.")));
    }
    let mut seen_request = false;
    for step in &r.login {
        match (&step.sql, &step.request) {
            (Some(_), None) => {
                if seen_request {
                    out.push(problem(line, format!("a login `sql` step of \"{name}\" comes after a request. Fix: put every sql step before the requests.")));
                }
            }
            (None, Some(url)) => {
                seen_request = true;
                out.extend(local("login request", url));
                if let Some(m) = &step.method {
                    if !matches!(m.as_str(), "GET" | "POST" | "PUT" | "PATCH" | "DELETE") {
                        out.push(problem(line, format!("the login method \"{m}\" of \"{name}\" is not GET, POST, PUT, PATCH or DELETE.")));
                    }
                }
                if let Some(b) = &step.body {
                    if serde_json::from_str::<serde_json::Value>(b).is_err() {
                        out.push(problem(line, format!("the login body of \"{name}\" is not valid JSON. Fix: write the body as a JSON text, for example '{{\"email\":\"a@b.c\"}}'.")));
                    }
                }
            }
            _ => out.push(problem(line, format!("a login step of \"{name}\" needs either `sql` or `request`, not both and not neither."))),
        }
    }
    out
}

fn locate(text: &str, needles: &[&str]) -> Option<usize> {
    text.lines().position(|l| needles.iter().all(|n| l.contains(n))).map(|i| i + 1)
}

fn check_values(c: &ProjectConfig, text: &str) -> Vec<ConfigProblem> {
    let mut out = Vec::new();
    if c.repo.base_branch.trim().is_empty() {
        out.push(problem(
            locate(text, &["base_branch"]),
            "base_branch is empty. Fix: set it to the branch pull requests merge into, for example \"main\".",
        ));
    }
    if c.agent.build_skill.is_some() {
        out.push(problem(
            locate(text, &["build_skill"]),
            "build_skill is no longer a setting. Fix: remove the line, write or copy the skill in on the Skills page, then name it in `skills` on the phase in blueprint.toml.",
        ));
    }
    if c.limits.command_minutes == 0 {
        out.push(problem(
            locate(text, &["command_minutes"]),
            "command_minutes must be at least 1. Fix: set it to 1 or more, or remove the line to use 30.",
        ));
    }
    if c.limits.concurrency == 0 {
        out.push(problem(
            locate(text, &["concurrency"]),
            "concurrency must be at least 1. Fix: set it to 1 or more, or remove the line to use 1.",
        ));
    }
    if let Some(cost) = c.limits.cost_usd_per_card {
        if cost <= 0.0 {
            out.push(problem(
                locate(text, &["cost_usd_per_card"]),
                "cost_usd_per_card must be above 0. Fix: set a dollar amount, or remove the line for no cap.",
            ));
        }
    }
    let mut seen = Vec::new();
    for check in &c.checks {
        let quoted = format!("\"{}\"", check.name);
        let line = text
            .lines()
            .enumerate()
            .filter(|(_, l)| l.trim_start().starts_with("name") && l.contains(&quoted))
            .map(|(i, _)| i + 1)
            .nth(usize::from(seen.contains(&check.name)));
        if check.name.trim().is_empty() || check.command.trim().is_empty() {
            out.push(problem(line, "a check needs both a name and a command. Fix: fill in both."));
        }
        if seen.contains(&check.name) {
            out.push(problem(
                line,
                format!(
                    "two checks are named \"{}\". Fix: give each check its own name; they run in the order listed.",
                    check.name
                ),
            ));
        }
        seen.push(check.name.clone());
    }
    for (i, service) in c.services.iter().enumerate() {
        let line = locate(text, &[&format!("\"{}\"", service.name)]);
        if [&service.name, &service.ready, &service.start].iter().any(|v| v.trim().is_empty()) {
            out.push(problem(line, "a service needs a name, a `ready` command and a `start` command. Fix: fill in all three."));
        }
        if c.services[..i].iter().any(|s| s.name == service.name) {
            out.push(problem(line, format!("two services are named \"{}\". Fix: give each its own name.", service.name)));
        }
    }
    if c.review.e2e.as_deref().is_some_and(|c| c.trim().is_empty()) {
        out.push(problem(
            locate(text, &["e2e"]),
            "the e2e command in [review] is empty. Fix: give the command that runs your end-to-end suite, or remove the line to skip it.",
        ));
    }
    for name in &c.agent.allowed_env {
        let ok = !name.is_empty()
            && name.chars().all(|ch| ch.is_ascii_uppercase() || ch.is_ascii_digit() || ch == '_')
            && !name.starts_with(|ch: char| ch.is_ascii_digit());
        if !ok {
            out.push(problem(
                locate(text, &[&format!("\"{name}\"")]),
                format!(
                    "allowed_env must hold variable names such as \"PATH\", not \"{name}\". Fix: list only names, never values."
                ),
            ));
        }
    }
    if let Some(p) = &c.proof.performance {
        if p.runs < 3 {
            out.push(problem(
                locate(text, &["runs"]),
                "performance proof needs at least 3 runs to report a median and spread. Fix: set runs to 3 or more.",
            ));
        }
        out.extend(performance_problems(p, text));
    }
    if let Some(b) = &c.proof.behaviour {
        if b.test.trim().is_empty() {
            out.push(problem(locate(text, &["test"]), "behaviour proof needs a test command. Fix: set `test` in [proof.behaviour]."));
        }
        if b.test_paths.is_empty() {
            out.push(problem(
                locate(text, &["[proof.behaviour]"]),
                "behaviour proof needs test_paths. Fix: list the globs of your test files, for example [\"tests/**\"].",
            ));
        }
        if b.query.as_deref().is_some_and(|q| q.contains("{files}")) {
            out.push(problem(
                locate(text, &["query"]),
                "{files} only works in `test`, where it stands for the changed test files. Fix: remove it from `query`.",
            ));
        }
        if b.criteria.contains(&0) {
            out.push(problem(locate(text, &["criteria"]), "criteria numbers start at 1. Fix: use the numbers shown on the card page."));
        }
    }
    for recipe in c.proof.screenshot.iter().filter(|r| r.capture.is_none()) {
        out.extend(browser_recipe_problems(recipe, text));
    }
    for file in &c.instructions.files {
        if file.starts_with('/') || file.split('/').any(|p| p == "..") {
            out.push(problem(
                locate(text, &[&format!("\"{file}\"")]),
                format!(
                    "\"{file}\" is outside the repo. Fix: point at a rules file inside the repo, such as \"CLAUDE.md\"."
                ),
            ));
        }
    }
    out
}

/// Words that start a dev server or a watcher: a measurement of those says nothing about production.
fn is_dev_server_word(w: &str) -> bool {
    matches!(w, "dev" | "serve" | "watch" | "--watch" | "-w" | "runserver" | "start:dev")
        || w.starts_with("dev:")
        || w.ends_with(":dev")
}

/// Why a command must not be measured, in plain words, or None.
fn measuring_problem(command: &str) -> Option<&'static str> {
    let words = command.split(|c: char| c.is_whitespace() || c == '&' || c == ';' || c == '|');
    if words.filter(|w| !w.is_empty()).any(is_dev_server_word) {
        return Some(
            "uses a dev server, which is not what ships. Fix: measure the production build (for example `pnpm build`, then run the built output).",
        );
    }
    let lower = command.to_lowercase();
    let has_url = ["postgres://", "postgresql://", "mysql://", "mongodb://", "mongodb+srv://", "redis://"]
        .iter()
        .any(|s| lower.contains(s));
    let mentions_db_var = lower.contains("database_url") || lower.contains("db_url") || lower.contains("pghost");
    let private = command.contains("{db}") || command.contains("FACTORY_DB_NAME");
    let names_prod = lower
        .split(|c: char| !c.is_ascii_alphanumeric())
        .any(|w| matches!(w, "prod" | "production" | "shared" | "staging"));
    if names_prod || ((has_url || mentions_db_var) && !private) {
        return Some(
            "points at a shared or production database. Fix: use the card's private database, written as {db} (or $FACTORY_DB_NAME), for example `DATABASE_URL=postgres:///{db}`.",
        );
    }
    None
}

fn performance_problems(p: &PerformanceRecipe, text: &str) -> Vec<ConfigProblem> {
    let mut out = Vec::new();
    for (key, value) in [("build", &p.build), ("run", &p.run)] {
        let line = text
            .lines()
            .position(|l| l.trim_start().starts_with(key) && l.contains('='))
            .map(|i| i + 1);
        if value.trim().is_empty() {
            out.push(problem(line, format!("performance proof needs a `{key}` command. Fix: set `{key}` in [proof.performance].")));
        } else if let Some(why) = measuring_problem(value) {
            out.push(problem(line, format!("`{key}` in [proof.performance] {why}")));
        }
    }
    if p.warmup == 0 {
        out.push(problem(
            text.lines().position(|l| l.trim_start().starts_with("warmup")).map(|i| i + 1),
            "performance proof needs at least 1 warm-up run, so a cold start is not counted. Fix: set warmup to 1 or more.",
        ));
    }
    out
}

const SECRET_WORDS:[&str; 6] = ["secret", "token", "password", "passwd", "api_key", "private_key"];
const SECRET_PREFIXES: [&str; 6] = ["sk-", "ghp_", "gho_", "github_pat_", "xoxb-", "AKIA"];
const DB_SCHEMES: [&str; 6] = ["postgres", "postgresql", "mysql", "mongodb", "mongodb+srv", "mssql"];

fn secret_like(name: &str) -> bool {
    let n = name.to_ascii_lowercase();
    n != "api_key_switch" && SECRET_WORDS.iter().any(|w| n.contains(w))
}

/// Problems on one line of the file: secret values and non-local database pointers.
pub fn line_problems(line: &str) -> Vec<String> {
    let trimmed = line.trim();
    if trimmed.starts_with('#') {
        return Vec::new();
    }
    let mut out = Vec::new();
    // A TOML key that names a secret and holds a value.
    if let Some((key, value)) = trimmed.split_once('=') {
        let key = key.trim();
        let plain_key = !key.is_empty() && key.chars().all(|c| c.is_ascii_alphanumeric() || "_-.".contains(c));
        let value = value.trim();
        let empty = matches!(value, "" | "\"\"" | "[]" | "false" | "true");
        if plain_key && secret_like(key) && !empty {
            out.push(format!(
                "\"{key}\" looks like a secret and has a value. The file never holds secret values. Fix: remove the value; if the agent needs it, list only the variable name in allowed_env and set it in your shell."
            ));
        }
    }
    // Known key formats, as whole tokens.
    let mut tokens = Vec::new();
    let mut start = None;
    for (i, ch) in trimmed.char_indices().chain(std::iter::once((trimmed.len(), ' '))) {
        let word = ch.is_ascii_alphanumeric() || ch == '_' || ch == '-';
        match (word, start) {
            (true, None) => start = Some(i),
            (false, Some(s)) => {
                tokens.push(&trimmed[s..i]);
                start = None;
            }
            _ => {}
        }
    }
    if trimmed.contains("-----BEGIN")
        || tokens.iter().any(|t| t.len() >= 16 && SECRET_PREFIXES.iter().any(|p| t.starts_with(p)))
    {
        out.push(
            "this looks like a secret key. The file never holds secret values. Fix: remove it and keep it in your shell environment or password manager."
                .to_string(),
        );
    }
    // Inline NAME=value assignments inside a command.
    let value_part = trimmed.split_once('=').map_or(trimmed, |(_, v)| v);
    let mut rest = value_part;
    while let Some(pos) = rest.find('=') {
        let name: String = rest[..pos]
            .chars()
            .rev()
            .take_while(|c| c.is_ascii_alphanumeric() || *c == '_')
            .collect::<Vec<_>>()
            .into_iter()
            .rev()
            .collect();
        let after = rest[pos + 1..].chars().next();
        let has_value = after.is_some_and(|c| !c.is_whitespace() && c != '"' && c != '$' && c != '\'');
        if !name.is_empty() && secret_like(&name) && has_value {
            out.push(format!(
                "{name}=... puts a secret value in a command. The file never holds secret values. Fix: remove the value and let the command read {name} from the environment; list the variable name in allowed_env."
            ));
        }
        rest = &rest[pos + 1..];
    }
    // Database pointers that are not on this machine.
    let lower = trimmed.to_ascii_lowercase();
    let mut from = 0;
    while let Some(pos) = lower[from..].find("://") {
        let at = from + pos;
        let scheme: String = lower[..at]
            .chars()
            .rev()
            .take_while(|c| c.is_ascii_alphanumeric() || *c == '+')
            .collect::<Vec<_>>()
            .into_iter()
            .rev()
            .collect();
        if DB_SCHEMES.contains(&scheme.as_str()) {
            let after = &lower[at + 3..];
            let authority: &str = after
                .split(|c: char| c == '/' || c == '?' || c == '"' || c == '\'' || c.is_whitespace())
                .next()
                .unwrap_or("");
            let hostport = authority.rsplit('@').next().unwrap_or("");
            let host = if hostport.starts_with('[') {
                hostport.split(']').next().unwrap_or("").trim_start_matches('[')
            } else {
                hostport.split(':').next().unwrap_or("")
            };
            let local = host.is_empty()
                || host.starts_with('$')
                || matches!(host, "localhost" | "127.0.0.1" | "::1")
                || host.ends_with(".localhost");
            if !local {
                out.push(format!(
                    "this points at a database on \"{host}\", not on this machine. Runs must never reach a shared or production database. Fix: use a local address such as localhost, or a variable like $DATABASE_URL that each card's private database sets."
                ));
            }
        }
        from = at + 3;
    }
    out
}
