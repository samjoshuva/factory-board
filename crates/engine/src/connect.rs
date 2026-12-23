//! The connect wizard: drafts a project file from a repo's scripts, CI config and rules
//! files. It only reads; the draft is written when the founder approves it.

use crate::config::{self, line_problems};
use crate::ports::RepoFiles;
use crate::EngineError;

/// A drafted project file, and what its reader should know about it.
pub struct Draft {
    pub text: String,
    pub notes: Vec<String>,
}

fn quote(s: &str) -> String {
    format!("\"{}\"", s.replace('\\', "\\\\").replace('"', "\\\""))
}

fn list(items: &[String]) -> String {
    format!("[{}]", items.iter().map(|i| quote(i)).collect::<Vec<_>>().join(", "))
}

fn slug(command: &str) -> String {
    let s: String = command
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() { c.to_ascii_lowercase() } else { '-' })
        .collect();
    s.split('-').filter(|p| !p.is_empty()).take(4).collect::<Vec<_>>().join("-")
}

pub fn draft(files: &dyn RepoFiles, repo: &str, branch: &str) -> Result<Draft, EngineError> {
    if let Some(found) = config::find(files, repo)? {
        return Err(EngineError::Invalid(format!(
            "{} already exists in this repo. Edit it directly; the connect wizard only drafts a new one.",
            found.path
        )));
    }
    let mut notes = vec![format!("Work starts from {branch} and is merged into it with a squash merge. Change it if the repo differs.")];
    let mut setup: Vec<String> = Vec::new();
    let mut checks: Vec<(String, String)> = Vec::new();
    // Root scripts that became checks, and whether each is a plain `turbo run`.
    let mut scripts: Vec<(&str, bool)> = Vec::new();

    let mut serve: Option<String> = None;

    // package.json scripts.
    if let Some(pkg) = files.read(repo, "package.json")? {
        let pm = if files.exists(repo, "bun.lock")? || files.exists(repo, "bun.lockb")? {
            "bun"
        } else if files.exists(repo, "pnpm-lock.yaml")? {
            "pnpm"
        } else if files.exists(repo, "yarn.lock")? {
            "yarn"
        } else {
            "npm"
        };
        setup.push(format!("{pm} install"));
        match serde_json::from_str::<serde_json::Value>(&pkg) {
            Ok(v) => {
                serve = v["scripts"]["dev"].as_str().and_then(|script| serve_command(pm, script));
                for name in ["typecheck", "lint", "test", "build"] {
                    if let Some(script) = v["scripts"].get(name) {
                        checks.push((name.to_string(), format!("{pm} run {name}")));
                        let turbo = script.as_str().is_some_and(|s| s.trim() == format!("turbo run {name}"));
                        scripts.push((name, turbo));
                    }
                }
            }
            Err(_) => notes.push("package.json could not be read as JSON, so its scripts were skipped.".into()),
        }
    }
    if files.exists(repo, "Cargo.toml")? {
        checks.push(("rust".into(), "cargo test".into()));
    }

    // CI blueprints: carry over check-like commands not already present.
    let mut blueprints = files.list(repo, ".github/workflows")?;
    blueprints.sort();
    for wf in blueprints.iter().filter(|w| w.ends_with(".yml") || w.ends_with(".yaml")) {
        let Some(text) = files.read(repo, &format!(".github/workflows/{wf}"))? else { continue };
        for step in ci_steps(&text) {
            let cmd = step.run.as_str();
            if cmd.is_empty() || cmd.starts_with('|') || cmd.starts_with('>') {
                continue;
            }
            let looks_like_check = ["test", "lint", "build", "check", "clippy", "fmt", "typecheck"]
                .iter()
                .any(|w| cmd.contains(w));
            let is_install = cmd.contains("install") || cmd.starts_with("npm ci");
            if !looks_like_check || is_install || checks.iter().any(|(_, c)| c == cmd) {
                continue;
            }
            // Running the same thing twice only makes Proving slower.
            if let Some(name) = covered_by_script(cmd, &scripts) {
                notes.push(format!("Left out \"{cmd}\" from {wf}: the {name} check already runs it."));
                continue;
            }
            if let Some(why) = line_problems(cmd).first() {
                notes.push(format!("Skipped a CI command in {wf}: {why}"));
                continue;
            }
            if step.needs_service {
                notes.push(format!("Left out \"{cmd}\" from {wf}: its CI job starts a database or other service."));
                continue;
            }
            if cmd.contains("${{") {
                notes.push(format!("Left out \"{cmd}\" from {wf}: it uses a value only CI has."));
                continue;
            }
            // Run it the way CI does: from the step's folder, with the step's plain values.
            let mut full: String = step.env.iter().map(|(k, v)| format!("{k}={v} ")).collect();
            full.push_str(cmd);
            if let Some(dir) = &step.dir {
                full = format!("cd {dir} && {full}");
            }
            let name = match &step.dir {
                Some(dir) => slug(&format!("{cmd} {dir}")),
                None => slug(cmd),
            };
            notes.push(format!("Added check \"{full}\" from {wf}."));
            checks.push((name, full));
        }
    }
    // A CI line that was skipped for a secret must not make the draft invalid, and a
    // repeated command by a different spelling is already covered above.
    let mut seen = Vec::new();
    checks.retain(|(n, _)| {
        let fresh = !seen.contains(n);
        seen.push(n.clone());
        fresh
    });

    // Rules files.
    let mut rules = Vec::new();
    for f in ["CLAUDE.md", "AGENTS.md"] {
        if files.exists(repo, f)? {
            rules.push(f.to_string());
        }
    }

    // Gate paths.
    let mut migrations = Vec::new();
    for d in ["supabase/migrations", "prisma/migrations", "db/migrations", "migrations", "drizzle"] {
        if files.exists(repo, d)? {
            migrations.push(format!("{d}/**"));
        }
    }
    let mut auth = Vec::new();
    for d in ["src/auth", "app/auth", "src/lib/auth", "lib/auth"] {
        if files.exists(repo, d)? {
            auth.push(format!("{d}/**"));
        }
    }
    if migrations.is_empty() {
        notes.push("No migrations folder was found; add migration paths if the repo has any.".into());
    }
    if auth.is_empty() {
        notes.push("No auth folder was found; add auth and permission paths if the repo has any.".into());
    }
    if serve.is_some() {
        notes.push("The board starts the dev script to take screenshots. If the app needs a sign-in, a database or settings first, add them to the recipe.".into());
    }
    for f in ["compose.yaml", "compose.yml", "docker-compose.yaml", "docker-compose.yml"] {
        if files.exists(repo, f)? {
            notes.push(format!("{f} starts services. If a check, test or the app needs one, add it under [[services]] so the board starts it before the Checks."));
        }
    }
    if checks.is_empty() {
        notes.push("No test, lint or build commands were found; add the checks that define done.".into());
    }

    let mut t = String::new();
    t.push_str("# Factory project file. Never put secret values or production database addresses here.\n\n");
    t.push_str(&format!("[repo]\nbase_branch = {0}\n\n[repo.merge_method]\n{0} = \"squash\"\n\n", quote(branch)));
    t.push_str("[agent]\nagent = \"claude\"\napi_key_switch = false\nallowed_env = [\"PATH\", \"HOME\"]\n\n");
    t.push_str(&format!("[worktree]\nsetup = {}\nteardown = []\n\n", list(&setup)));
    t.push_str("# What must be running before the commands below can work. The board starts what is down and\n");
    t.push_str("# leaves it running. `ready` succeeds only when it answers.\n");
    t.push_str("# [[services]]\n# name = \"postgres\"\n# ready = \"pg_isready -h localhost -p 5432\"\n# start = \"docker start my-postgres\"\n\n");
    for (name, command) in &checks {
        t.push_str(&format!("[[checks]]\nname = {}\ncommand = {}\n\n", quote(name), quote(command)));
    }
    // Written even though nothing is sandboxed yet, so that choosing Docker later just works.
    let (mut domains, mut caches) = (Vec::new(), Vec::new());
    if files.exists(repo, "package.json")? {
        domains.push("registry.npmjs.org".to_string());
        caches.extend(["~/.npm", "~/Library/pnpm/store"].map(String::from));
    }
    if files.exists(repo, "Cargo.toml")? {
        domains.extend(["index.crates.io", "static.crates.io"].map(String::from));
        caches.extend(["~/.cargo/registry", "~/.cargo/git"].map(String::from));
    }
    t.push_str("# Work runs directly on this computer. Add `agent = \"docker\"` to have agents write in a Docker\n");
    t.push_str("# sandbox. Only then do these lists apply: setup and checks write only the card's folder and\n");
    t.push_str("# `write`, and reach only localhost and `domains`; `unsandboxed` names commands that cannot.\n");
    t.push_str(&format!("[sandbox]\ndomains = {}\nwrite = {}\nunsandboxed = []\n\n", list(&domains), list(&caches)));
    t.push_str("# How the board runs the app to prove a change. A plan names the pages to open; {port} is a port of the\n");
    t.push_str("# card's own.\n");
    let hash = if serve.is_some() { "" } else { "# " };
    let serve = serve.unwrap_or_else(|| "npm run dev -- --port {port}".into());
    t.push_str(&format!(
        "{hash}[[proof.screenshot]]\n{hash}name = \"app\"\n{hash}url = \"http://localhost:{{port}}/\"\n{hash}serve = {}\n{hash}ready_url = \"http://localhost:{{port}}/\"\n\n",
        quote(&serve)
    ));
    t.push_str(&format!(
        "[gates]\nmigration_paths = {}\nauth_paths = {}\n\n",
        list(&migrations),
        list(&auth)
    ));
    t.push_str("[limits]\nconcurrency = 1\nretries = 2\n\n");
    t.push_str("# How far the Orchestrator goes on its own. Merging always stays yours.\n");
    t.push_str("[autopilot]\n# Build an issue labelled ready-for-agent with acceptance criteria, with no plan to approve.\nbuild_ready_issues = false\n# The label that marks work ready to build as written.\n# ready_label = \"ready-for-agent\"\n");
    t.push_str("# When the Checks pass, open the draft pull request without waiting for you.\nopen_pull_request = false\n# Factory itself merges what is fully proved, reviewed and clear. Off: merging is yours.\nmerge_when_proved = false\n\n");
    t.push_str(&format!("[instructions]\nfiles = {}\n", list(&rules)));

    config::parse(&t).map_err(|p| EngineError::Invalid(config::describe(&p)))?;
    Ok(Draft { text: t, notes })
}

/// How to start a dev script on the card's own port, when the script is one whose port flag is known.
fn serve_command(pm: &str, script: &str) -> Option<String> {
    let flags = match script.split_whitespace().collect::<Vec<_>>().as_slice() {
        ["vite", ..] => "--port {port} --strictPort",
        ["next", "dev", ..] | ["astro", "dev", ..] => "--port {port}",
        _ => return None,
    };
    // Anything chained after it would be given the flag instead.
    if script.contains(['&', '|', ';']) || script.contains("--port") || script.contains(" -p") {
        return None;
    }
    let dashes = if pm == "npm" { "-- " } else { "" };
    Some(format!("{pm} run dev {dashes}{flags}"))
}

/// The root script that already runs a CI command: the script itself under any package
/// manager, or a filtered `turbo run` of a script that runs turbo over the whole repo.
fn covered_by_script<'a>(command: &str, scripts: &[(&'a str, bool)]) -> Option<&'a str> {
    let words: Vec<&str> = command.split_whitespace().collect();
    let (name, via_turbo, extra) = match words.as_slice() {
        ["npm" | "pnpm" | "yarn" | "bun", "run", name, extra @ ..] => (*name, false, extra),
        ["bunx" | "npx", "turbo", "run", name, extra @ ..] | ["turbo", "run", name, extra @ ..] => {
            (*name, true, extra)
        }
        _ => return None,
    };
    // Only flags that narrow or schedule a turbo run leave it a subset of the whole one.
    let narrowing = |a: &&str| a.starts_with("--filter=") || a.starts_with("--concurrency=") || *a == "--continue";
    scripts
        .iter()
        .find(|(script, turbo)| *script == name && if via_turbo { *turbo && extra.iter().all(narrowing) } else { extra.is_empty() })
        .map(|(script, _)| *script)
}

/// A `run:` step of a CI file, with what decides how it runs.
struct CiStep {
    run: String,
    dir: Option<String>,
    /// The step's literal environment values. Expressions and secret-looking names are left out.
    env: Vec<(String, String)>,
    needs_service: bool,
}

/// The one-line `run:` steps of a CI file. This reads indentation, not YAML: enough for the
/// usual `jobs / steps` layout.
fn ci_steps(text: &str) -> Vec<CiStep> {
    let indent = |l: &str| l.len() - l.trim_start().len();
    let lines: Vec<&str> = text.lines().filter(|l| !l.trim().is_empty() && !l.trim_start().starts_with('#')).collect();
    let mut out = vec![];
    for (i, line) in lines.iter().enumerate() {
        let Some(run) = line.trim_start().trim_start_matches("- ").strip_prefix("run:") else { continue };
        // The step starts at the nearest line above (or here) that opens a list item.
        let key = indent(line) + if line.trim_start().starts_with("- ") { 2 } else { 0 };
        let opens = |l: &str| l.trim_start().starts_with("- ") && indent(l) + 2 == key;
        let start = (0..=i).rev().find(|&j| opens(lines[j])).unwrap_or(i);
        let end = (i + 1..lines.len()).find(|&j| indent(lines[j]) < key).unwrap_or(lines.len());
        let step = &lines[start..end];
        let value = |l: &str, name: &str| {
            l.trim_start().trim_start_matches("- ").strip_prefix(name).map(|v| unwrap_quotes(v.trim()).to_string())
        };
        let dir = step.iter().find_map(|l| value(l, "working-directory:")).filter(|d| !d.contains("${{"));
        let mut env = vec![];
        if let Some(at) = step.iter().position(|l| l.trim_start().trim_start_matches("- ") == "env:") {
            for l in step[at + 1..].iter().take_while(|l| indent(l) > key) {
                let Some((k, v)) = l.trim().split_once(':') else { continue };
                let v = unwrap_quotes(v.trim());
                let plain = !v.is_empty() && v.chars().all(|c| c.is_ascii_alphanumeric() || "-_./:@".contains(c));
                let secret = ["TOKEN", "SECRET", "KEY", "PASSWORD", "CREDENTIAL"].iter().any(|w| k.to_uppercase().contains(w));
                if plain && !secret {
                    env.push((k.to_string(), v.to_string()));
                }
            }
        }
        // The job is the nearest line above that is less indented than `steps:`.
        let steps = (0..start).rev().find(|&j| lines[j].trim() == "steps:");
        let needs_service = steps.is_some_and(|s| {
            let level = indent(lines[s]);
            let job = (0..s).rev().find(|&j| indent(lines[j]) < level);
            job.is_some_and(|job| lines[job + 1..s].iter().any(|l| l.trim() == "services:"))
        });
        out.push(CiStep { run: unwrap_quotes(run.trim()).to_string(), dir, env, needs_service });
    }
    out
}

fn unwrap_quotes(s: &str) -> &str {
    ['"', '\'']
        .iter()
        .find_map(|&q| s.strip_prefix(q).and_then(|r| r.strip_suffix(q)))
        .unwrap_or(s)
}

#[cfg(test)]
mod unwrap_tests {
    #[test]
    fn only_a_pair_around_the_whole_command_is_removed() {
        assert_eq!(super::unwrap_quotes("\"npm test\""), "npm test");
        assert_eq!(super::unwrap_quotes("turbo run lint --filter='!@a/b'"), "turbo run lint --filter='!@a/b'");
    }
}
