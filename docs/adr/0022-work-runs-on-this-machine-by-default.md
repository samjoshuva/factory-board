# 0022. Work runs on this machine by default; a sandbox is a choice

Status: accepted, 2026-12-23. Changes [ADR 0009](0009-sandbox-for-agent-code.md), which put every project command in a sandbox and refused to run without one. [ADR 0012](0012-agent-runs-in-docker-sandboxes.md) stands.

Every person had to install `sandbox-runtime` before one check would run, Ubuntu also needed a security profile loosened, and on Windows it is in alpha. A first run failed for reasons that had nothing to do with the work.

We decided that agents and project commands run directly on the machine, with the person's own access. A Codebase may choose a sandbox instead:

| Choice | `[sandbox] agent` | State |
| --- | --- | --- |
| This computer | absent | Default |
| Docker | `"docker"` | Built. The agent writes in a Docker Sandbox; the project's commands run on the machine under `sandbox-runtime` |
| E2B, Daytona | none yet | Shown as coming soon. Each person brings their own account (`docs/research/remote-places.md`) |

With no sandbox chosen, the `domains`, `write`, `unix_sockets` and `unsandboxed` lists do nothing, and setup says plainly that work has the person's own access. With one chosen, a run or a command that cannot be sandboxed still does not start.

## Consequences

- Code an agent wrote runs unconfined when its checks run. It can read logins and reach any host. The guard reads an agent's tool calls, not what a script does, so it does not stop this.
- A project that had `[sandbox]` lists but no `agent` loses the limits those lists implied.
- What stays: the guard and its approvals, the short list of environment variables, `gh` signed out for agents and commands, and time limits.
- `merge_when_proved` stays available without a sandbox, off unless the file says so. ADR 0009 wanted a sandbox first; that no longer holds, so a project that turns it on without one relies on its gates, checks and reviewer.
- Windows needs no sandbox of its own to be useful.

## Later

Move the project's commands into the Docker sandbox too, so that choosing Docker no longer needs `sandbox-runtime`.
