//! Agent runs in a Docker Sandbox (ADR 0012). One sandbox per card, kept until the card is torn
//! down so its session can be resumed.
//!
//! The agent works on its own plain clone, not the card's worktree: git cannot work in a mounted
//! worktree. Commits travel as git bundles, and the board never runs git inside the clone, whose
//! settings the agent can write.

use std::ffi::OsString;
use std::path::PathBuf;
use std::process::{Command, Output, Stdio};

use factory_board_engine::{CardId, EngineError};

pub struct DockerSandbox {
    sbx: OsString,
    root: PathBuf,
    /// The Linux build of the gate hook.
    hook: PathBuf,
}

/// A card's sandbox, ready for a run.
#[derive(Debug, Clone)]
pub struct Prepared {
    pub name: String,
    pub branch: String,
    /// The agent's clone, at the same path on the host and in the sandbox.
    pub clone: PathBuf,
    /// Read-only in the sandbox: the hook, its policy and the run's settings.
    pub gate: PathBuf,
    card_dir: PathBuf,
}

impl DockerSandbox {
    pub fn new(sbx: impl Into<OsString>, root: PathBuf, hook: PathBuf) -> Self {
        DockerSandbox { sbx: sbx.into(), root, hook }
    }

    /// The sandboxes under `root`, with `sbx` and the hook found as the app finds them:
    /// `FACTORY_BOARD_SBX` and `FACTORY_BOARD_SANDBOX_HOOK`, else `sbx` on the PATH and
    /// `factory-gate-hook-linux` among the app's `resources`, where a release puts it.
    pub fn from_env(root: PathBuf, resources: Option<PathBuf>) -> Self {
        let sbx = std::env::var_os("FACTORY_BOARD_SBX").unwrap_or_else(|| "sbx".into());
        let shipped = || resources.map(|d| d.join("factory-gate-hook-linux"));
        let hook = std::env::var_os("FACTORY_BOARD_SANDBOX_HOOK").map(PathBuf::from).or_else(shipped);
        Self::new(sbx, root, hook.unwrap_or_else(|| "factory-gate-hook-linux".into()))
    }

    /// Make the card's clone and sandbox if they are not there, and bring the clone up to the
    /// card's branch as `worktree` has it.
    pub fn prepare(&self, card: CardId, worktree: &str) -> Result<Prepared, EngineError> {
        let card_dir = self.card_dir(card);
        let prep = Prepared {
            name: self.name(card),
            branch: host_git(worktree, &["symbolic-ref", "--short", "HEAD"])?,
            clone: card_dir.join("repo"),
            gate: card_dir.join("gate"),
            card_dir,
        };
        std::fs::create_dir_all(&prep.gate).map_err(failed("could not make the sandbox's folders"))?;
        std::fs::copy(&self.hook, prep.gate.join(HOOK_NAME)).map_err(|e| {
            EngineError::Agent(format!(
                "the Linux gate hook is not at {} ({e}). Fix: cargo build -p factory-board-gate-hook --release --target aarch64-unknown-linux-musl, then set FACTORY_BOARD_SANDBOX_HOOK to that file.",
                self.hook.display()
            ))
        })?;
        // Ask first: with no `sbx` there is nothing to clone for.
        let listed = self.sbx_output(&["ls"])?;
        if !prep.clone.join(".git").exists() {
            // Before any agent has touched it, so this is the only host git that runs in there.
            // No hard links: the agent must not be able to write the repo's own objects.
            let clone = prep.clone.to_string_lossy().into_owned();
            host_git(worktree, &["clone", "--quiet", "--no-hardlinks", worktree, &clone])?;
            for (key, fallback) in [("user.name", "Factory agent"), ("user.email", "agent@factory.local")] {
                let value = host_git(worktree, &["config", key]).unwrap_or_else(|_| fallback.into());
                host_git(&clone, &["config", key, &value])?;
            }
        }
        if !listed.lines().any(|l| l.split_whitespace().next() == Some(prep.name.as_str())) {
            let gate = format!("{}:ro", prep.gate.display());
            self.sbx_output(&["create", "--name", &prep.name, "claude", &prep.clone.to_string_lossy(), &gate])?;
            let _ = std::fs::remove_file(prep.card_dir.join(SETUP_DONE));
        }
        let bundle = prep.gate.join("in.bundle").to_string_lossy().into_owned();
        host_git(worktree, &["bundle", "create", "--quiet", &bundle, &prep.branch])?;
        self.inside(
            &prep,
            "git fetch --quiet \"$0\" \"$1\" && git checkout --quiet \"$1\" && git merge --quiet --ff-only FETCH_HEAD",
            &[&bundle, &prep.branch],
        )
        .map_err(|e| EngineError::Agent(format!("the sandbox's copy could not be brought up to {}: {e}", prep.branch)))?;
        Ok(prep)
    }

    /// Run the project's setup commands in the clone, once per sandbox. Once `stopped` says so,
    /// no further command starts and the setup counts as not done.
    pub fn set_up(
        &self,
        prep: &Prepared,
        env: &[(String, String)],
        commands: &[String],
        stopped: &dyn Fn() -> bool,
    ) -> Result<(), EngineError> {
        let done = prep.card_dir.join(SETUP_DONE);
        let wanted = commands.join("\n");
        if commands.is_empty() || std::fs::read_to_string(&done).is_ok_and(|d| d == wanted) {
            return Ok(());
        }
        // Work a crashed run left uncommitted must survive, so only a clean tree is tidied.
        let clean = self.inside(prep, "git status --porcelain", &[])?.is_empty();
        let ran = commands.iter().try_for_each(|command| {
            if stopped() {
                return Err(EngineError::Agent("setup was stopped".into()));
            }
            let args = ["-c".to_string(), command.clone()];
            let out = self.command(prep, env, "sh", &args)?.stdin(Stdio::null()).output().map_err(sbx_missing)?;
            succeeded(&out).map(|_| ()).map_err(|e| {
                EngineError::Agent(format!("Setup step `{command}` failed in the sandbox: {e}"))
            })
        });
        // What setup installed or rewrote is the sandbox's own, not the agent's work. Also after
        // a failed step, or its leftovers would be committed later.
        if clean {
            self.inside(
                prep,
                "git reset --quiet --hard && mkdir -p .git/info && git ls-files --others --exclude-standard | sed 's|^|/|' >> .git/info/exclude",
                &[],
            )?;
        }
        ran?;
        std::fs::write(done, wanted).map_err(failed("could not record that the sandbox is set up"))
    }

    /// `program args` in the sandbox, in the clone, seeing only `env`.
    pub fn command(&self, prep: &Prepared, env: &[(String, String)], program: &str, args: &[String]) -> Result<Command, EngineError> {
        let mut command = Command::new(&self.sbx);
        command.args(["exec", "-i", "-w"]).arg(&prep.clone);
        // A file rather than arguments, which any program on the host can list. It is outside
        // what the sandbox mounts.
        if !env.is_empty() {
            let file = prep.card_dir.join("env");
            let text: String = env.iter().filter(|(_, v)| !v.contains('\n')).map(|(k, v)| format!("{k}={v}\n")).collect();
            std::fs::write(&file, text).map_err(failed("could not write the run's environment"))?;
            command.arg("--env-file").arg(file);
        }
        command.arg(&prep.name).arg(program).args(args);
        Ok(command)
    }

    /// Commit anything left over and put the sandbox's commits on the worktree's branch.
    pub fn collect(&self, prep: &Prepared, worktree: &str) -> Result<(), EngineError> {
        const OUT: &str = ".git/factory-out.bundle";
        self.inside(
            prep,
            "git add -A && { git diff --cached --quiet || git commit --quiet -m 'Work left uncommitted by the agent'; } && git bundle create --quiet \"$0\" \"$1\"",
            &[OUT, &prep.branch],
        )?;
        let bundle = prep.clone.join(OUT).to_string_lossy().into_owned();
        host_git(worktree, &["fetch", "--quiet", &bundle, &prep.branch])?;
        host_git(worktree, &["merge", "--quiet", "--ff-only", "FETCH_HEAD"])?;
        Ok(())
    }

    /// Let the sandbox reach a port on this machine, until [`Self::close_port`].
    pub fn open_port(&self, prep: &Prepared, port: u16) -> Result<(), EngineError> {
        self.sbx_output(&["policy", "allow", "network", "--sandbox", &prep.name, &format!("localhost:{port}")]).map(|_| ())
    }

    pub fn close_port(&self, prep: &Prepared, port: u16) {
        let _ = self.sbx_output(&["policy", "rm", "network", "--sandbox", &prep.name, "--resource", &format!("localhost:{port}")]);
    }

    /// The command prefix that runs a shell command in the sandbox, for the gate canary.
    pub fn launch(&self, prep: &Prepared) -> Vec<String> {
        let sbx = self.sbx.to_string_lossy().into_owned();
        vec![sbx, "exec".into(), "-i".into(), prep.name.clone(), "sh".into(), "-c".into()]
    }

    /// Stop the agent. Interrupting `sbx exec` on the host does not reach into the sandbox.
    pub fn interrupt(&self, card: CardId) {
        let _ = self.sbx_output(&["exec", &self.name(card), "pkill", "-INT", "-x", "claude"]);
    }

    /// Stop the card's sandbox, ending whatever runs in it. It starts again when next used.
    pub fn abort(&self, card: CardId) {
        let _ = self.sbx_output(&["stop", &self.name(card)]);
    }

    /// Remove the card's sandbox and clone, if it ever had one.
    pub fn release(&self, card: CardId) {
        let card_dir = self.card_dir(card);
        if card_dir.exists() {
            let _ = self.sbx_output(&["rm", "--force", &self.name(card)]);
            let _ = std::fs::remove_dir_all(card_dir);
        }
    }

    fn card_dir(&self, card: CardId) -> PathBuf {
        self.root.join(format!("card-{card}"))
    }

    /// Told apart by the root folder, so two apps on one machine do not share sandboxes.
    pub fn name(&self, card: CardId) -> String {
        // FNV-1a: the same in every build, unlike the standard library's hasher.
        let hash = self.root.to_string_lossy().bytes().fold(0x811c_9dc5u32, |h, b| (h ^ u32::from(b)).wrapping_mul(0x0100_0193));
        format!("factory-{hash:08x}-card-{card}")
    }

    fn inside(&self, prep: &Prepared, shell: &str, args: &[&str]) -> Result<String, EngineError> {
        let mut all = vec!["-c".to_string(), shell.to_string()];
        all.extend(args.iter().map(|a| a.to_string()));
        let out = self.command(prep, &[], "sh", &all)?.output().map_err(sbx_missing)?;
        succeeded(&out)
    }

    fn sbx_output(&self, args: &[&str]) -> Result<String, EngineError> {
        let out = Command::new(&self.sbx).args(args).stdin(Stdio::null()).output().map_err(sbx_missing)?;
        succeeded(&out)
    }
}

const HOOK_NAME: &str = "factory-gate-hook";
/// Beside the clone, not in the sandbox's mounts: the setup commands this sandbox has run.
const SETUP_DONE: &str = "setup-done";

fn succeeded(out: &Output) -> Result<String, EngineError> {
    if out.status.success() {
        return Ok(String::from_utf8_lossy(&out.stdout).trim().to_string());
    }
    let text = String::from_utf8_lossy(&out.stderr);
    Err(EngineError::Agent(if text.trim().is_empty() { out.status.to_string() } else { text.trim().to_string() }))
}

fn failed(what: &str) -> impl FnOnce(std::io::Error) -> EngineError + '_ {
    move |e| EngineError::Agent(format!("{what}: {e}"))
}

fn sbx_missing(e: std::io::Error) -> EngineError {
    EngineError::Agent(format!(
        "Docker Sandboxes (`sbx`) could not be started: {e}. Fix: install it, then run `sbx login`."
    ))
}

/// git on this machine. Never in a clone an agent has worked in.
fn host_git(dir: &str, args: &[&str]) -> Result<String, EngineError> {
    let out = Command::new("git").arg("-C").arg(dir).args(args).stdin(Stdio::null()).output().map_err(failed("could not run git"))?;
    succeeded(&out).map_err(|e| EngineError::Agent(format!("git {} failed: {e}", args.first().unwrap_or(&""))))
}

#[cfg(all(test, unix))]
pub(crate) mod tests {
    use super::*;
    use std::os::unix::fs::PermissionsExt;
    use std::path::Path;

    /// A stand-in for `sbx` that keeps a list of sandboxes and runs `exec` on this machine. A
    /// `claude` script beside it stands in for the agent.
    pub(crate) const FAKE_SBX: &str = r#"#!/bin/sh
state=$(dirname "$0")
echo "$@" >> "$state/calls"
case "$1" in
  ls) echo "SANDBOX AGENT"; cat "$state/list" 2>/dev/null; true ;;
  create) echo "$3 claude" >> "$state/list" ;;
  rm) grep -v "^$3 " "$state/list" > "$state/list2"; mv "$state/list2" "$state/list" ;;
  policy) ;;
  exec)
    shift; dir=.
    while :; do
      case "$1" in
        -i) shift ;;
        -w) dir="$2"; shift 2 ;;
        --env-file) while IFS= read -r line; do export "$line"; done < "$2"; shift 2 ;;
        *) break ;;
      esac
    done
    shift; cd "$dir" || exit 1
    if [ "$1" = claude ]; then shift; exec "$state/claude" "$@"; fi
    exec "$@" ;;
esac
"#;

    pub(crate) fn script(path: &Path, text: &str) {
        std::fs::write(path, text).unwrap();
        std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o755)).unwrap();
    }

    pub(crate) fn git(dir: &Path, args: &[&str]) -> String {
        let out = Command::new("git").args(["-c", "user.name=t", "-c", "user.email=t@t"]).arg("-C").arg(dir).args(args).output().unwrap();
        assert!(out.status.success(), "git {args:?}: {}", String::from_utf8_lossy(&out.stderr));
        String::from_utf8_lossy(&out.stdout).trim().to_string()
    }

    /// A repo with a card's worktree, a stand-in `sbx` and a sandbox root, with a space in the
    /// path as the app's data folder has.
    pub(crate) struct Fixture {
        pub dir: PathBuf,
        pub worktree: PathBuf,
        pub sandbox: DockerSandbox,
    }

    pub(crate) fn fixture(name: &str) -> Fixture {
        let dir = std::env::temp_dir().join(format!("fb sbx {name} {}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let (repo, worktree) = (dir.join("repo"), dir.join("wt"));
        std::fs::create_dir_all(&repo).unwrap();
        git(&repo, &["init", "-q", "-b", "main"]);
        git(&repo, &["commit", "-q", "--allow-empty", "-m", "init"]);
        git(&repo, &["worktree", "add", "-q", "-b", "factory/card-7", worktree.to_str().unwrap()]);
        script(&dir.join("sbx"), FAKE_SBX);
        std::fs::write(dir.join("hook"), "linux hook").unwrap();
        let sandbox = DockerSandbox::new(dir.join("sbx"), dir.join("sandboxes"), dir.join("hook"));
        Fixture { dir, worktree, sandbox }
    }

    impl Fixture {
        fn run_inside(&self, prep: &Prepared, shell: &str) {
            let out = self.sandbox.command(prep, &[], "sh", &["-c".into(), shell.into()]).unwrap().output().unwrap();
            assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
        }
        fn calls(&self) -> String {
            std::fs::read_to_string(self.dir.join("calls")).unwrap_or_default()
        }
    }

    #[test]
    fn the_agent_works_on_a_clone_and_its_commits_reach_the_cards_branch() {
        let f = fixture("collect");
        let wt = f.worktree.to_str().unwrap();
        let prep = f.sandbox.prepare(7, wt).unwrap();
        assert!(prep.clone.join(".git").is_dir(), "a plain clone, not a worktree");
        assert_eq!(std::fs::read_to_string(prep.gate.join("factory-gate-hook")).unwrap(), "linux hook");
        assert!(f.calls().contains(&format!("create --name {} claude {} {}:ro", prep.name, prep.clone.display(), prep.gate.display())));

        f.run_inside(&prep, "echo a > committed && git add committed && git commit -qm agent && echo b > left-over");
        f.sandbox.collect(&prep, wt).unwrap();

        assert_eq!(std::fs::read_to_string(f.worktree.join("committed")).unwrap(), "a\n");
        assert_eq!(std::fs::read_to_string(f.worktree.join("left-over")).unwrap(), "b\n");
        assert_eq!(git(&f.worktree, &["status", "--porcelain"]), "");
        assert!(git(&f.worktree, &["log", "--format=%s"]).contains("agent"));
    }

    #[test]
    fn a_later_run_keeps_the_sandbox_and_starts_from_what_the_branch_has_now() {
        let f = fixture("again");
        let wt = f.worktree.to_str().unwrap();
        let first = f.sandbox.prepare(7, wt).unwrap();
        std::fs::write(f.worktree.join("from-host"), "x").unwrap();
        git(&f.worktree, &["add", "from-host"]);
        git(&f.worktree, &["commit", "-qm", "host"]);

        let second = f.sandbox.prepare(7, wt).unwrap();

        assert_eq!(first.name, second.name);
        assert!(second.clone.join("from-host").exists());
        assert_eq!(f.calls().lines().filter(|l| l.starts_with("create ")).count(), 1);
    }

    #[test]
    fn releasing_a_card_removes_its_sandbox_and_clone() {
        let f = fixture("release");
        let prep = f.sandbox.prepare(7, f.worktree.to_str().unwrap()).unwrap();
        f.sandbox.release(7);
        assert!(!prep.clone.exists());
        assert!(f.calls().contains(&format!("rm --force {}", prep.name)));
    }

    #[test]
    fn a_missing_sbx_or_linux_hook_says_what_to_do() {
        let f = fixture("missing");
        let wt = f.worktree.to_str().unwrap();
        let no_sbx = DockerSandbox::new("/no/such/sbx", f.dir.join("s2"), f.dir.join("hook"));
        assert!(no_sbx.prepare(7, wt).unwrap_err().to_string().contains("sbx login"));
        let no_hook = DockerSandbox::new(f.dir.join("sbx"), f.dir.join("s3"), f.dir.join("nope"));
        assert!(no_hook.prepare(7, wt).unwrap_err().to_string().contains("cargo build -p factory-board-gate-hook"));
    }

    #[test]
    fn setup_runs_in_the_clone_once_and_what_it_makes_is_not_committed() {
        let f = fixture("setup");
        std::fs::write(f.worktree.join("lock"), "host\n").unwrap();
        git(&f.worktree, &["add", "lock"]);
        git(&f.worktree, &["commit", "-qm", "lock"]);
        let wt = f.worktree.to_str().unwrap();
        let commands = vec![
            "mkdir -p deps && echo \"$FACTORY_CARD\" >> deps/installed".to_string(),
            "echo rewritten > lock".to_string(),
        ];
        let env = vec![("FACTORY_CARD".to_string(), "7".to_string())];

        let prep = f.sandbox.prepare(7, wt).unwrap();
        f.sandbox.set_up(&prep, &env, &commands, &|| false).unwrap();
        f.sandbox.set_up(&prep, &env, &commands, &|| false).unwrap();

        assert_eq!(std::fs::read_to_string(prep.clone.join("deps/installed")).unwrap(), "7\n", "ran once");
        f.run_inside(&prep, "echo work > made");
        f.sandbox.collect(&prep, wt).unwrap();
        assert!(f.worktree.join("made").exists());
        assert!(!f.worktree.join("deps").exists(), "what setup installed stays in the sandbox");
        assert_eq!(std::fs::read_to_string(f.worktree.join("lock")).unwrap(), "host\n", "nor its edits");
    }

    #[test]
    fn a_failed_setup_names_the_command_and_is_tried_again() {
        let f = fixture("setup-fails");
        let prep = f.sandbox.prepare(7, f.worktree.to_str().unwrap()).unwrap();
        let commands = vec!["test -e ready || { echo nothing to install from >&2; exit 3; }".to_string()];
        let why = f.sandbox.set_up(&prep, &[], &commands, &|| false).unwrap_err().to_string();
        assert!(why.contains("test -e ready") && why.contains("nothing to install from"), "{why}");
        std::fs::write(prep.clone.join("ready"), "").unwrap();
        f.sandbox.set_up(&prep, &[], &commands, &|| false).unwrap();
    }

    #[test]
    fn a_sandbox_made_again_is_set_up_again() {
        let f = fixture("setup-again");
        let wt = f.worktree.to_str().unwrap();
        let commands = vec!["echo x >> ../runs".to_string()];
        let prep = f.sandbox.prepare(7, wt).unwrap();
        f.sandbox.set_up(&prep, &[], &commands, &|| false).unwrap();
        // Someone removed the sandbox by hand.
        std::fs::remove_file(f.dir.join("list")).unwrap();
        let prep = f.sandbox.prepare(7, wt).unwrap();
        f.sandbox.set_up(&prep, &[], &commands, &|| false).unwrap();
        assert_eq!(std::fs::read_to_string(prep.clone.join("../runs")).unwrap(), "x\nx\n");
    }

    /// By hand: `FB_SBX_DIR=<empty folder> FB_SBX_HOOK=<linux hook> cargo test -p factory-board --lib
    /// real_sandbox_setup -- --ignored`. Makes a sandbox and removes it again.
    #[test]
    #[ignore = "needs sbx and a signed-in Docker account"]
    fn real_sandbox_setup_installs_packages_that_stay_inside() {
        let dir = PathBuf::from(std::env::var("FB_SBX_DIR").unwrap());
        let (repo, worktree) = (dir.join("repo"), dir.join("wt"));
        std::fs::create_dir_all(repo.join("dep")).unwrap();
        git(&repo, &["init", "-q", "-b", "main"]);
        std::fs::write(repo.join("package.json"), r#"{"name":"t","version":"1.0.0","dependencies":{"dep":"file:dep"}}"#).unwrap();
        std::fs::write(repo.join("dep/package.json"), r#"{"name":"dep","version":"1.0.0","scripts":{"postinstall":"uname -s > built-on"}}"#).unwrap();
        git(&repo, &["add", "-A"]);
        git(&repo, &["commit", "-qm", "init"]);
        git(&repo, &["worktree", "add", "-q", "-b", "factory/card-7", worktree.to_str().unwrap()]);
        let sandbox = DockerSandbox::new("sbx", dir.join("sandboxes"), PathBuf::from(std::env::var("FB_SBX_HOOK").unwrap()));
        let wt = worktree.to_str().unwrap();

        let checked = (|| -> Result<(), EngineError> {
            let prep = sandbox.prepare(7, wt)?;
            sandbox.set_up(&prep, &[], &["npm install --no-audit --no-fund".to_string()], &|| false)?;
            let args = ["-c".to_string(), "cat node_modules/dep/built-on && echo agent > made".to_string()];
            let out = sandbox.command(&prep, &[], "sh", &args)?.output().unwrap();
            assert_eq!(succeeded(&out)?, "Linux", "installed by and for the sandbox");
            sandbox.collect(&prep, wt)
        })();
        sandbox.release(7);
        checked.unwrap();
        assert!(worktree.join("made").exists());
        let tracked = git(&worktree, &["ls-files"]);
        assert_eq!(tracked, "dep/package.json\nmade\npackage.json", "nothing setup made was committed");
    }

    /// By hand, like the test above: `real_sandbox_stop -- --ignored`.
    #[test]
    #[ignore = "needs sbx and a signed-in Docker account"]
    fn real_sandbox_stop_ends_a_setup_command_and_the_sandbox_works_again() {
        let dir = PathBuf::from(std::env::var("FB_SBX_DIR").unwrap());
        let (repo, worktree) = (dir.join("repo"), dir.join("wt"));
        std::fs::create_dir_all(&repo).unwrap();
        git(&repo, &["init", "-q", "-b", "main"]);
        git(&repo, &["commit", "-q", "--allow-empty", "-m", "init"]);
        git(&repo, &["worktree", "add", "-q", "-b", "factory/card-8", worktree.to_str().unwrap()]);
        let sandbox = DockerSandbox::new("sbx", dir.join("sandboxes"), PathBuf::from(std::env::var("FB_SBX_HOOK").unwrap()));

        let checked = (|| -> Result<(), EngineError> {
            let prep = sandbox.prepare(8, worktree.to_str().unwrap())?;
            let long = ["touch ../started; sleep 90".to_string()];
            let (ended, took) = std::thread::scope(|scope| {
                let setup = scope.spawn(|| sandbox.set_up(&prep, &[], &long, &|| false));
                std::thread::sleep(std::time::Duration::from_secs(10));
                let at = std::time::Instant::now();
                sandbox.abort(8);
                (setup.join().unwrap(), at.elapsed())
            });
            assert!(ended.is_err(), "the command was cut short");
            assert!(took.as_secs() < 30, "took {took:?}");
            sandbox.set_up(&prep, &[], &["true".to_string()], &|| false)
        })();
        sandbox.release(8);
        checked.unwrap();
    }
}
