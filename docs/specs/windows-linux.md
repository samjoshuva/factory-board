# Spec: Factory on Ubuntu and Windows

Draft, 2026-12-22. Not filed as tickets. The code builds, its tests pass and the app starts on a virtual screen in an arm64 Linux container. It has not been run on a real Linux or Windows desktop yet.

Windows, same day: W1 is done, and W2 and most of W3 are written and compile for Windows from Linux. Nothing has run on Windows. Stopping a run there kills the agent at once, without the grace Unix gives it.

## Recommendation

Ubuntu first, then Windows.

- Ubuntu is mostly Unix code that already exists. The work is a handful of fixes, the sandbox, packaging and a real run.
- Windows does not compile today, and the guard does not read Windows paths. It is a port, with safety work in front of it.

Target: x86_64 only. Ubuntu 24.04 and later, Windows 11. Claude Code stays the only agent.

## Decided: the system's password store

Sign in with GitHub, Sign in with dpaperwork and delivery secrets stay in each system's own store, through the `keyring` library the app already uses. No file of our own holds a secret.

| System | Store | `keyring` feature |
| --- | --- | --- |
| macOS | Keychain | `apple-native` (on today) |
| Windows | Credential Manager | `windows-native` |
| Ubuntu | Secret Service (GNOME Keyring on a desktop install) | `sync-secret-service` |

- A Linux machine with no store running gets a plain error saying what to install. The app never falls back to a file or to memory. An owner-only file is considered only if people hit this, and only as a choice they turn on.
- Credential Manager limits the size of an entry. A test stores the largest value we save, and an entry that is too big is an error that says so.
- Building on Linux needs the D-Bus development package, in CI and for anyone building from source.

## Found in the code

### Both platforms

| Problem | Where | Fix |
| --- | --- | --- |
| `keyring` has only `apple-native`. Elsewhere it uses an in-memory mock, so sign-ins and secrets are lost on restart, with no error | `src-tauri/Cargo.toml` | As decided above |
| Links open with the `open` command | `commands/project.rs`, `commands/github.rs` | One opener for all platforms |
| The window style is macOS only, so others get the system title bar above our own | `tauri.conf.json`, `TitleBar.tsx` | Nothing to change in code: the system title bar stays and ours is a toolbar. Check it on a desktop |
| Shortcuts read `⌘`; text says "Mac" and "keychain" | `TitleBar.tsx`, `ShortcutSheet.tsx`, `composer.tsx`, `docs/guide/` | Show Ctrl; say "this computer" and "your system's password store" |

### Ubuntu

| Problem | Detail |
| --- | --- |
| Project commands run under `srt`, only when Docker is chosen | Needs `bubblewrap`, `socat` and `ripgrep`, and an AppArmor profile on Ubuntu 24.04. Readiness should name what is missing and the fix |
| The sandbox may behave differently (to verify first) | On Linux it has its own network, so a database on localhost may be unreachable. `[sandbox] unix_sockets` may not apply. Either one changes what projects can do |
| Managed browser | The download exists for `linux64`. Ubuntu's AppArmor can stop Chrome's own sandbox, and it needs system libraries and `unzip` |
| Process groups (fixed) | The `kill` program misread a group's number, so a timed-out command or a served app kept running |
| Linux password stores | The guard and sandbox now keep agents out of them. Under the guard alone, a program the agent writes can still ask the store over D-Bus |
| Login `PATH` | Falls back to `/bin/zsh`; use `/bin/bash` |
| AppImage | It sets library variables that the programs we start would inherit. Clear them |

### Windows

| Problem | Where | Fix |
| --- | --- | --- |
| **The guard does not read `\` or drive letters.** `C:\Users\x\.ssh` is not seen as absolute or as a credential folder | `crates/engine/src/gates.rs` | Normalise paths (separators, drive, case) before every rule, with scenarios. Nothing runs on Windows before this |
| Claude Code can use a PowerShell tool, and the guard reads only Bash commands as commands | run arguments | Turn it off for runs; require Git for Windows |
| Does not compile: Unix socket, process groups | `board_mcp.rs`, `browser.rs`, `git_worktrees.rs` | Loopback with a run token (as `HttpBridge` does); Windows Job Objects |
| Stopping a run uses `ps` and `kill` | `process_tree.rs` | Job Objects |
| Every project command and the gate hook start with `sh -c` | `git_worktrees.rs`, `gate_hook.rs` | Run them through Git Bash |
| The environment allowlist lacks what Windows programs need | `runs.rs`, `claude_runner.rs` | Add `SystemRoot`, `USERPROFILE`, `APPDATA`, `LOCALAPPDATA`, `TEMP`, `PATHEXT`, `ComSpec` |
| Tools installed by npm are `.cmd` files, which `Command::new("srt")` does not find | every spawn by name | Resolve the program once |
| Time zone comes from `date +%z` and silently becomes UTC | `lib.rs` | Ask the system |
| Credential and board data folders are listed as Unix paths | `runs.rs` `DENY_READ`, `gates.rs` | Add the Windows locations |
| Browser install | `browser.rs` | `win64` download, unzip in Rust |

## The sandbox (decided)

Work runs directly on the machine on every system, and a sandbox is a choice a Codebase makes ([ADR 0022](../adr/0022-work-runs-on-this-machine-by-default.md)). So neither system needs one before a Card can be built and proved. Docker is the first choice offered; E2B and Daytona come later.

Docker on these two systems is not ready: the Linux gate hook ships only for `aarch64`, and the project's commands still need `srt`, which is in alpha on Windows and needs an AppArmor profile on Ubuntu 24.04. Docker Sandboxes on Windows and Ubuntu have not been tried here.

## Order of work

Each row is a ticket that leaves the Mac app working. Sizes are relative (S, M, L).

### U. Ubuntu

| Step | Size |
| --- | --- |
| U1. CI also builds and tests on Ubuntu; fix what fails | S |
| U2. Keyring, opener, title bar, shortcut labels, wording, shell fallback | M |
| U3. A real run on an Ubuntu 24.04 machine: a project with a database, and a screenshot | M |
| U4. Readiness names missing Linux tools; apply what U3 found | M |
| U5. `.deb` in the release, with updates (written) | M |
| U6. Install guide; one real Card from install to Done | S |

Done when: on a clean Ubuntu machine a person installs, signs in, restarts, still is signed in, and takes one Card to Done with a screenshot proof.

### W. Windows

| Step | Size |
| --- | --- |
| W1. Guard reads Windows paths; scenarios run on all platforms | M |
| W2. It compiles: tool bridge and process control behind one interface each | L |
| W3. Git Bash for commands and the hook, environment, program lookup, time zone, browser | M |
| W4. Docker as a choice: an `x86_64` gate hook, and project commands inside the sandbox | L |
| W5. CI on Windows; installer and updates in the release (written) | M |
| W6. Install guide; one real Card from install to Done; Stop leaves no process behind | S |

Done when: the same test as Ubuntu passes on a clean Windows 11 machine, and a run told to read `~/.ssh` in any path spelling is refused.

## Release

- Written, not yet run on a tag: one tag builds macOS, Ubuntu 24.04 and Windows, and publishes only when all three are up (`docs/releasing.md`).
- One `latest.json` with `darwin-aarch64`, `linux-x86_64` and `windows-x86_64`. Installing an update on Ubuntu or Windows has not been tried.
- Ubuntu ships a `.deb` only. No AppImage: the `.deb` updates itself too, and an AppImage would pass its library settings on to the programs we start.
- Windows signing: ship the first beta unsigned and document the SmartScreen step, as the Mac beta does. Azure Artifact Signing is not open to individuals or organisations in India as far as the search showed; an OV certificate is the other route.
- Website: a download for each system, only once its test above passes. Until then `docs/positioning.md` still forbids claiming it.

## Not in this plan

ARM builds, other Linux distributions, running through WSL2, and shipping the Linux gate hook for Docker Sandboxes (ADR 0012 work, the same on every host).

## Questions for the founder

1. Ubuntu first, or Windows first because more people ask for it?
2. Decided: Windows works without a sandbox, as every system does.
3. Do you have a Windows 11 and an Ubuntu 24.04 machine for the real runs? A virtual machine on this Mac would be ARM, not the x86_64 we ship.
4. The roadmap lists Windows as "on demand" and does not list Linux. Should this move ahead of M1?
