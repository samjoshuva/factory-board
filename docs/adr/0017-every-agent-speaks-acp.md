# Every agent speaks ACP, through translators of our own

Status: accepted, 2026-12-18. Not built. Background: `docs/research/acp.md`, `harness-contract.md`, `codex-spike.md`.

Factory should run on whatever coding agent the person already has, and they choose the one that orchestrates during setup. So the board talks to every agent in one protocol, the Agent Client Protocol (ACP), Claude Code included. Nothing outside a translator knows which agent is running.

OpenCode speaks ACP itself. Claude Code and Codex do not, so Factory carries a translator for each: it speaks ACP to the board and the agent's own protocol to the installed program (`claude -p` streamed JSON with its hook; `codex app-server`). The translators are ours.

## Why not the published adapters

`claude-agent-acp` and `codex-acp` were not taken (decided without running them):

- They bring their own copies of Claude's SDK and Codex, a download of several hundred MB, where the person already has both installed.
- The Claude one is built on the Agent SDK, whose terms do not let a third party offer claude.ai login without approval (`docs/research/claude-terms.md`, which is not legal advice). Running the unmodified `claude` program keeps the sign-in people use today.
- Claude's hook guard and cost figures stay as they are.

The price is that a change in Claude Code or Codex is ours to follow.

## What follows

- **The guard stays in the engine.** A translator or agent asks with `session/request_permission`; the board answers from `gates::guard`. No answer must mean no action, proved per agent by the canary before a build (`harness-contract.md`). For Claude the hook stays, inside the translator.
- **Stop is the board's job.** It kills the agent's whole process tree: cancelling a Codex turn left its command running.
- **Caps and cost that ACP does not carry** are counted by the board or passed by the translator. A cost nobody reports shows as unknown, never zero.
- **`AgentInfo` reports what each agent can do** (resume, images, usage, board tools, canary result), so a phase can be refused with the reason.
- **The Claude runner stays until the Claude translator passes the same tests.** It is then removed.

## Still open

- Whether a non-Claude agent may build only inside the Docker Sandbox (ADR 0012).
- OpenCode's guard: only its ACP `initialize` has been tried.
- How Codex signs in from its own `CODEX_HOME`, and its account terms for unattended runs.
