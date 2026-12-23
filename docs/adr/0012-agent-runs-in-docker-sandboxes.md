# 0012. Agent runs in Docker Sandboxes

Status: proposed. Chosen by the founder; steps 2 to 5 are built. A project turns it on with `[sandbox] agent = "docker"`. Changes step 4 of
[ADR 0009](0009-sandbox-for-agent-code.md); the rest of 0009 stands.

## Decision

The agent runs inside a local Docker Sandbox (`sbx`, a small virtual machine), not on the host under Claude Code's own
sandbox. Checks and Proof stay under `sandbox-runtime` until a later ticket moves them, as does the setup of the worktree they run
in.

## What was tried (macOS 27, `sbx` 0.38.0, global network policy `balanced`)

| Tried | Result |
|---|---|
| Piped stdin and exit code through `sbx exec -i` | Both passed through |
| The VM | Linux aarch64, user `agent`, its own `claude` 2.1.306 (the host has 2.1.346) |
| Write inside the mounted folder | Appears on the host |
| Host home, `~/.ssh`, a write outside the mount | Not there |
| `example.com` / `registry.npmjs.org` | Refused / reached |
| A host server at `host.docker.internal:<port>` | Refused until a rule allowed `localhost:<port>` for that sandbox |
| git in a mounted worktree | Fails: its `.git` points outside the mount |
| git in a mounted plain clone | Status and commit work, and the host sees the commit |
| Claude login | One stored login, shared by new sandboxes. It had expired: `auth status` still said signed in, and `claude -p` failed |
| After signing in once with `/login` | A sandbox created afterwards ran `claude -p` with no sign-in of its own |
| `--permission-mode default`, no hook, nothing allowed | A write was denied, though the image's own settings say `bypassPermissions` |
| A `PreToolUse` hook that allows, exits 2, or is missing (`onFailure: block`) | Allowed, blocked, blocked |

So each Card gets a plain clone, not a worktree. The run check must make a real call, not ask `auth status`. A full
agent run with the board's own gate hook is not tried yet. How long a stored login lasts is not known.

## What the documentation says (read, not tried)

- The workspace is mounted at the same absolute path. Extra folders can be mounted, optionally read-only.
- `--clone` gives the agent a private clone in the VM. It is rejected from a git worktree.
- The host's `~/.claude`, settings and hooks are not imported. Claude signs in inside the sandbox (`/login`) or with
  an API key.
- The sandbox starts `claude --dangerously-skip-permissions` by default. `sbx exec` starts a command of our own.
- The sandbox shares no network with the host; host services are reached through a policy.

## What has to change

| Part | Today | In a sandbox |
|---|---|---|
| Gate hook (approvals, blocked actions) | The board's macOS binary | A Linux build of the hook, mounted read-only, with its policy |
| Board tools (`factory_board`) | A Unix socket | MCP over HTTP on a host port the sandbox policy allows |
| Card folder | A git worktree of the founder's repo | A plain clone per Card; commits travel to the worktree as git bundles |
| Claude login | The founder's login on the host | A login inside the sandbox, or an API key |
| Setup | Run on the host | Run in the sandbox: packages installed on macOS include binaries Linux cannot run |

The board must keep the fail-closed rule of the gate hook, and pass its own permission mode, never the sandbox's
default.

The board never runs `git` in that clone, which the agent can write: it syncs from inside the sandbox and reads only a
bundle. Checks, Proof and review run in the worktree as before.

Stopping a run sends the signal inside the sandbox too; interrupting `sbx exec` on the host does not reach the agent.

Projects that build only on macOS cannot be built or tested by the agent inside the Linux VM.

## Steps

1. Spike: done above.
2. Linux build of the gate hook, with its canary run inside the sandbox: done (`crates/gate-hook`, checked in a
   real sandbox).
3. Board tools over a host port, with a per-run token, since any local program can reach a port: done (`HttpBridge`,
   MCP over HTTP). A headless agent in a real sandbox called a board tool through the gate hook. Each run's port needs
   its own network rule on the sandbox; step 4 adds it and removes it.
4. The runner starts agent runs through `sbx`; a run does not start if the sandbox cannot: done for runs that write.
   One sandbox per Card, removed at teardown. One sample Ticket ran through the app to Proving.
5. Setup inside the sandbox: done. It runs once per sandbox, in the clone, and what it installs or rewrites is not
   committed. `[sandbox] setup` replaces `[worktree] setup` inside, for projects whose setup needs the host, such as a
   database. A real sandbox installed a local npm package this way; an install from a registry is not tried.

The release build ships the Linux hook for Apple silicon Macs. Also not built: planning, review and Orchestrator runs
stay on the host, and `[sandbox] domains` does not yet add network rules for the agent. Stop pressed before the agent exists keeps it from
starting; while setup runs it stops the sandbox, which ends the command.

Auto-merge still waits (0009, step 6).
