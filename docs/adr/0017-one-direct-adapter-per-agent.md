# One direct adapter per agent

Status: accepted, 2026-12-18. Only the Claude adapter is built. Background: `docs/research/harness-contract.md`, `codex-spike.md`, `acp.md`.

Factory should run on whatever coding agent the person already has, and they choose the one that orchestrates during setup. The one interface for that is the engine's `AgentRunner`. Each agent gets its own adapter behind it, in `src-tauri`, speaking that agent's own protocol to the program the person has installed:

| Agent | Adapter speaks |
| --- | --- |
| Claude Code | `claude -p` streamed JSON, with the gate hook (`claude_runner.rs`, today) |
| Codex | `codex app-server` |
| OpenCode | OpenCode's own interface, `opencode serve` or `opencode acp`, whichever a spike shows asks before every action |

Nothing outside an adapter knows which agent is running.

## Why not ACP as the one interface

The Agent Client Protocol would be a second interface behind the first one.

- Claude Code and Codex do not speak it, so each would need a translator or a published adapter in front of a protocol Factory can already drive directly.
- It carries less: one token total with no input, output or cache split, and no turn or dollar caps.
- The published adapters bring their own copies of Claude's SDK and Codex, and the Claude one is built on the Agent SDK, whose terms do not let a third party offer claude.ai login without approval (`docs/research/claude-terms.md`, not legal advice). Neither adapter was run.

Vendor SDKs were not taken either: they are TypeScript or Python, and would need a helper process beside the Rust app.

The price is that every new agent needs a new adapter. If several agents that speak ACP are wanted later, one ACP adapter can sit behind `AgentRunner` beside these without changing this.

## What every adapter does

- **The guard stays in the engine.** The adapter hands each action to `gates::guard` and passes the answer back in the agent's own way. No answer must mean no action, proved per agent by the canary before a build (`harness-contract.md`).
- **Stop kills the agent's whole process tree.** Interrupting a Codex turn left its command running.
- **Caps** the agent cannot take are counted by the board. A cost nobody reports shows as unknown, never zero.
- **`AgentInfo` reports what the agent can do** (resume, images, usage, board tools, canary result), so a phase can be refused with the reason.
- **Codex** needs what `codex-spike.md` found: approval policy `untrusted`, reviewer `user`, shell input and web search off, its own `CODEX_HOME`.

## Still open

- Whether a non-Claude agent may build only inside the Docker Sandbox (ADR 0012).
- OpenCode's guard: only its ACP `initialize` has been tried.
- How Codex signs in from its own `CODEX_HOME`, and its account terms for unattended runs.
