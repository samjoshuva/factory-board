# 0009. An OS sandbox for everything that runs agent-written code

Status: accepted, changed by [ADR 0022](0022-work-runs-on-this-machine-by-default.md): the sandbox applies only to a project that chooses one. Steps 2 and 3 are built.

## Problem

The guard (`crates/engine/src/gates.rs`) reads the text of the agent's tool calls. It does not see what a script, a
test or a build does when it runs. Checks, Proof commands, setup, teardown and delivery commands run through `sh -c`
(`src-tauri/src/git_worktrees.rs`, `shell`) with no guard, as the founder, with the board's whole environment minus
`ANTHROPIC_API_KEY` (until step 2). So a test the agent wrote can read `~/.ssh`, push to the base branch or rewrite
`factory.toml`. Nothing should merge without a person while that is true. This also closes the residual risk in
[ADR 0001](0001-agent-git-credential.md).

## What was tried (macOS 27, 2026-12-10)

A hand-written `sandbox-exec` profile with: network to localhost only; writes only to this repo and the temporary
folder; no reading `~/.ssh`, `~/.claude`, `~/.claude.json`, `~/.config/gh` or `~/Library/Keychains`; no keychain
service.

- `pnpm build` passed, and `cargo test --offline` passed all 534 tests.
- Writing outside the allowed folders, reading `~/.ssh` and finding the Claude keychain item were all refused.
- With the usual "allow everything else" base and no keychain rule, the keychain item could still be found.

### Spike: `sandbox-runtime` 0.0.83 (macOS 27, 2026-12-10)

| Tried | Result |
|---|---|
| `pnpm build`, `cargo test --offline` in this repo | Passed (534 tests). ripgrep was not needed on macOS |
| Write outside the allowed folders, read `~/.ssh`, reach an unlisted host | Refused |
| Open an app bundle, `launchctl submit` (both work without the sandbox) | Refused |
| Commit in a worktree with the main `.git` writable and `hooks`, `config`, `info` denied | Commit worked; the denied paths and the main repo refused writes |
| `npm install` with only `registry.npmjs.org` listed | Worked |
| Connect to a server on localhost started outside the sandbox | Worked, so a database over TCP works, and so does reaching any other local service |
| `docker info` | Refused (Unix socket) |
| Read the Claude keychain item with no read rule | **Reachable.** Refused once `~/Library/Keychains` is in `denyRead`, so that rule is mandatory |
| Headless Chromium screenshot | Failed (it may not register a Mach service). Worked with `--single-process` |
| Environment | Passed through whole, so step 2 is still needed |

### Spike: Claude Code's own sandbox, headless (`claude -p`, 2026-12-10)

Settings passed with `--settings`: `enabled`, `failIfUnavailable: true`, `allowUnsandboxedCommands: false`,
`denyRead` for `~/.ssh`, `~/.config/gh` and `~/Library/Keychains`, `denyWrite` for the main `.git/hooks`, `config`
and `info`. Inside a Bash command in a worktree:

- `git commit` worked, with no extra write rule for the main `.git`.
- Writing the denied `.git` paths, the main repo or a folder elsewhere under home, reading `~/.ssh`, finding the
  Claude keychain item, `launchctl submit` and reaching an unlisted host were all refused. The login itself still
  worked, because only the commands are sandboxed.
- The temporary folder Claude Code allows is shared by all of the user's sessions, so a test repo placed there was
  writable. Worktrees must not live under it.

Not verified: the sandbox together with the board's gate hook, `allowUnsandboxedCommands` against a real retry, a
real database server, a project's own capture script, Linux.

## Decision (proposed)

Two layers, one policy.

| What runs | Sandbox |
|---|---|
| The agent's Bash commands | Claude Code's built-in sandbox, set in the per-run settings the board already writes |
| Checks, Proof, setup, teardown, capture, base-branch runs | [`sandbox-runtime`](https://github.com/anthropics/sandbox-runtime) (`srt`), wrapping the command |
| Delivery commands | `srt` with that phase's network list; see below |
| The board's own `git` and `gh` | Not sandboxed; see "Ways out" |

`srt` over our own profile: a safe profile has to deny by default (launching other apps, Apple Events, system
services), which is a lot to maintain and get right; `srt` does that, filters network by domain and also covers
Linux. Against it: it is a beta research preview, and it needs Node and ripgrep on the machine. Pin the version.

Claude Code's sandbox covers only Bash and its children. Read, Edit, Write, WebFetch and hooks stay with the
permission rules and the guard, so the guard stays.

### Policy

The engine decides it and the shell enforces it, so it is testable with the fakes: each command method on the
`Worktrees` port takes a `CommandPolicy`.

- **Write:** the card's worktree, a temporary folder per card, and named tool caches. Not the main repo.
- **Read:** everything except the credential locations above (`~/Library/Keychains` always), the board's data folder and other cards' worktrees.
- **Network:** localhost, plus the domains in `factory.toml` (`[sandbox] domains`, for example the package
  registries).
- **Environment:** an allowlist, as the agent already has (`build_env`), not the board's environment.
- **Fails closed:** if the sandbox cannot start, the card stops as Needs you. For the agent:
  `failIfUnavailable: true` and `allowUnsandboxedCommands: false`.

A command that cannot work inside it (Docker is the known one) runs outside only if `factory.toml` names it. The
agent cannot edit that file once its writes are confined to the worktree.

### Ways out to close

- The agent commits, so it writes to the main repo's `.git`. Deny `.git/hooks`, `.git/config` and
  `.git/info` there: the board runs `git` outside the sandbox, and a hook or `core.fsmonitor` planted by the agent
  would run with it.
- The board runs `git` inside the card's worktree. Run it with hooks and `core.fsmonitor` off.
- Delivery commands need secrets and the network, and run code from the branch (a `package.json` script, say). The
  sandbox limits where they can write and which domains they reach, but cannot stop them using the secrets. Keep
  gated paths and the founder's approval for them, and later run delivery from the merged base.

## Steps

Each is a ticket and leaves the board working.

1. **Spike**: done, above, except a project with a database and its own browser capture.
2. **Environment allowlist** for project commands: done (`CommandEnv`).
3. **Project commands under `srt`**: done (`Sandbox` on `CommandEnv`, `[sandbox]` in `factory.toml`). Other cards'
   worktrees are still readable.
4. **Agent runs** with Claude Code's sandbox, the `.git` denials and a canary that proves a write outside is
   refused before the run starts (as the gate hook canary does).
5. **Delivery commands**, and the board's `git` with hooks off.
6. Only then, auto-merge.

## Confirmed

- `srt` is the dependency, not our own profile.
- Network is denied by default, with domains listed per project.
- A command that cannot run sandboxed is named in `factory.toml`.

A browser capture needs `--single-process` under `srt`; if that proves unreliable, capture needs its own profile.

## Limits

This protects the machine and the credentials. It does not make the agent's code correct or safe to ship: that is
still the Checks, the Proof, branch protection and the founder.
