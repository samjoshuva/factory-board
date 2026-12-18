# Agent Client Protocol (ACP): one way to drive many agents

Researched 2026-12-18 from `agentclientprotocol.com` (protocol version 1) and web search results. Nothing here was run: no agent was installed and no ACP session was started. Tickets it informs: #198 (harness contract), #81 (Codex), #82 (Grok), #212 and #211 (harness per phase), and the Roadmap line "Another agent provider".

## Short answer

ACP is a JSON-RPC 2.0 protocol between a client (Factory) and an agent subprocess. It covers sessions, streamed updates, MCP servers handed to the agent, model and effort options, resume, permission requests, cancel and usage. Claude Code, Codex, OpenCode, Pi and Grok each have an ACP entry point, so one `AcpRunner` could replace one runner per agent. It does **not** give Factory its guard: the guard is the one requirement ACP leaves to each agent.

## What ACP gives, against the harness contract (#198)

| Requirement | ACP | Fit |
| --- | --- | --- |
| Streamed events | `session/update`: `agent_message_chunk`, `agent_thought_chunk`, `tool_call`, `tool_call_update`, `plan`, `usage_update`, and more | Good |
| Choose model and effort | `session/set_config_option` with options of category `model`, `thought_level`, `speed`, `mode`; initial values can be sent on `session/new`. The older `set_mode` is being replaced | Good, but each agent chooses which options it offers. Grok is reported not to change them reliably inside a session (third-party note, unverified) |
| Resume | `session/load` (flag `loadSession`, replays history) or `session/resume` (flag `sessionCapabilities.resume`, no replay) | Good where flagged; check per agent |
| MCP board tools | `mcpServers` on `session/new`, `load`, `resume`. Stdio is required of every agent; HTTP and SSE are optional | Good. Our board MCP server is stdio already |
| Block a tool call before it runs | Only `session/request_permission`, and the agent MAY ask. The client answers allow or reject | **Gap.** No interception for tools the agent runs without asking |
| Read images | `promptCapabilities.image` | Good, per agent flag. Maps to `can_read_images` |
| Usage and cost | `usage_update`: `used` and `size` in tokens, optional `cost {amount, currency}`. No input, output or cache split | **Thin.** Roadmap wants input, output and cache per run |
| Stop cleanly | `session/cancel`; agent must answer the prompt with `stopReason: cancelled`. `session/close` frees the session | Good |
| Turn and dollar caps | None in the protocol | **Gap.** `max_turns` and `max_budget_usd` cannot be handed over; Factory would count and cancel itself |

## The guard is the real question

Today the guard is Claude Code's own `PreToolUse` hook (`src-tauri/src/gate_hook.rs`), and `gate_canary` proves it denies a harmless test action before a run starts. ACP changes this in three ways:

1. A permission request is only as strong as the agent's willingness to ask. A headless client that answers `reject` to everything not on its allow list is safe **only if** the agent asks before every write, command and network call. That has to be shown per agent, by the canary, not assumed from the protocol.
2. For Claude Code the adapter wraps the Claude Agent SDK, so project hooks and `settings.json` may still apply inside it. Unverified: whether the adapter loads them, and whether a hook denial surfaces as a failed `tool_call_update`.
3. For the others, the canary becomes: run the harmless forbidden action in a throwaway worktree, with the permission handler set to reject, and require both a `request_permission` that Factory rejected **and** no change on disk. An agent that performs the action without asking fails the canary and may only run read-only work, or is refused. This is the "cannot build, read-only only, or refused" ladder #198 already asks for.

A second guard is available and does not depend on the agent: run the agent in the Docker Sandbox (ADR 0012) with only the card's worktree mounted. ACP does not change that, and it is the stronger story for agents whose permission flow is weak.

## Agents (launch commands from the ACP agents page; verify each before use)

| Agent | Entry | Notes |
| --- | --- | --- |
| Claude Code | `claude-agent-acp` adapter (repo owner listed differently on two ACP pages: check) | Adapter over the Agent SDK, not the `claude` binary's own mode. Billing: the existing note in `agents-run.md` about SDK sign-in still applies |
| Codex | `codex-acp` adapter | Adapter. Ticket #81 still needs the real run |
| OpenCode | `opencode acp` | Built in. No ticket exists yet |
| Pi | `pi-acp` (community, `svkozak/pi-acp`) | Adapter built around Zed; its README says other clients may vary. Pi has no built-in ACP; a request is open in its repo |
| Grok | `grok agent stdio` (Zed's listing) | Whether `--acp` also works is unconfirmed. Ticket #82 still needs the real run |

Others on the same pages: Gemini (`gemini --acp`), Copilot (`copilot --acp --stdio`), Kiro. The registry lists about 50 agents, curated, with authentication required. Machine-readable list: `https://cdn.agentclientprotocol.com/registry/v1/latest/registry.json` (not read).

## Fit with the engine

- `AgentRunner` already has the right shape for an ACP runner: `run` with a sink, `gate_canary`, `can_read_images`, `starting`/`finished`, `agents`, `agent_status`. `RunRequest` fields map: `cwd` to `session/new.cwd`, `resume_session` to `resume`/`load`, `model`/`effort` to config options, `tools` to `mcpServers`, `lean` to starting with no extra options, `allowed_env` and `env` to the subprocess environment. `max_turns` and `max_budget_usd` have no ACP field.
- It belongs in `src-tauri` as a second adapter next to `claude_runner.rs`; the engine learns nothing new except that `AgentInfo` may need a per-agent capability list (resume, image, usage, guard result) so #212 can refuse a phase honestly.
- The official Rust crate is `agent-client-protocol` (types in `agent-client-protocol-schema`); version not checked. Other SDKs: TypeScript, Python, Kotlin, Java. Apache-2.0, no CLA.
- Initialize with no `fs` and no `terminal` client capabilities, so every agent uses its own tools in the worktree. Factory then needs no file or terminal handlers.
- Keep the Claude runner as is. Moving it to ACP would lose the hook-based guard, `defer`, exact cost fields and `--bare` control that `agents-run.md` relies on. ACP is for the other agents, with Claude on ACP only as a later experiment.

## Risks and unknowns

- Spec pages carry no date; features gated by optional capabilities are many (`session/options`, `close`, `list`, `compaction`, `plan`). The RFD index returned 404, so which parts are draft is unconfirmed. Pin the protocol version and the adapter versions.
- Adapters for Claude, Codex and Pi are separate projects and change names (Claude's package name differs between two sources). A Project that picks an agent depends on that adapter's release.
- "Same protocol" does not mean "same behaviour": model lists, effort values, resume support, and permission completeness all differ by agent. The harness contract is the part that stays ours.
- Account terms for running each agent unattended through an adapter are unchecked (acceptance criteria of #81, #82).

## Proposed changes to tickets (not done)

- **#198**: add an "ACP mapping" column to the contract, from the table above, and say the canary is run through `request_permission` plus a disk check.
- **#81, #82**: add "through ACP (`codex-acp`, `grok agent stdio`)" as the way to run, and record whether the agent asks before each forbidden action.
- **New spike**: "Can one ACP client run a Card on OpenCode and Pi, and pass the guard canary?" (neither has a ticket).
- **New decide ticket**: "Decide: ACP as the way to add agents, with Claude staying on its own runner." Settle after #198 and the first real canary.
- **#211, #212**: no change; the harness shape (agent, model, effort, auth by name) already fits ACP config options.
