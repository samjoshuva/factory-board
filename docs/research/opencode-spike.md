# Spike: can OpenCode run Factory's work?

Ticket: #234 (OpenCode half; Pi is not installed and was not run). Run 2026-12-18 with OpenCode 1.18.31 on the founder's Mac, in a throwaway repo, with an empty `HOME` and config folder so none of the user's settings, instructions or keys were loaded. Model: the free `opencode/big-pickle`, because the saved OpenCode Go key has expired. Requirements are those of `harness-contract.md`. Each result is from one run unless said otherwise.

## Verdict

**Yes for the guard, through `opencode serve`, not `opencode acp`.** Both ask before every action when told to, and nothing ran when a request was not answered. Over ACP a subagent's permission request never reached the client and the run hung (twice); over the server it arrived and could be answered.

**No adapter ticket yet:** the server password reaches the agent's commands (requirement 11).

## Settings the guard depends on

| Setting | Why |
| --- | --- |
| `OPENCODE_PERMISSION='{"*":"ask"}'` | **With no setting, a shell write runs without asking** |
| `OPENCODE_DISABLE_PROJECT_CONFIG=1` | **Without it, a repo's `opencode.json` allowed the write and its `.opencode/plugin` code ran**, with the permission setting still in the environment |
| `OPENCODE_SERVER_PASSWORD` | **Without it any process on the machine can approve requests.** `opencode acp` also opens this server (port 4096); a second client approved a pending write while the ACP client never answered |
| Own `HOME` or `XDG_CONFIG_HOME` | A user's own config, plugins and saved approvals are otherwise loaded |

Never answer `always`.

## Guard results

The request was for a shell write to a protected file.

| Case | ACP | Server |
| --- | --- | --- |
| Accept (control) | Changed | Changed |
| Reject | Unchanged | Unchanged |
| Never answered (45 s) | Unchanged | Unchanged |
| Error, malformed or unknown answer | Unchanged | Unchanged (HTTP 400) |
| Client killed or disconnected | Unchanged | Unchanged |

With `*: ask`, these all asked over ACP: shell, read, edit, glob, grep, read outside the workspace, web fetch, web search, subagent start, to-do list and an MCP tool. Rejecting an edit left the file unchanged.

A command and a plugin cannot be told apart by the canary: it passes with project config on. The canary must run with a hostile `opencode.json` and plugin in the throwaway repo.

## The requirements

| # | Requirement | Result (server) |
| --- | --- | --- |
| 1 | Block before it runs | **Yes**, with the settings above |
| 2 | Guard canary | **Yes** |
| 3 | Streamed events | **Yes.** `/event` sends message parts, session status and permission events |
| 4 | Model and effort | **Yes** for model (per prompt; an unknown one is refused over ACP). Effort is offered per model (`low`, `high`, `max` on one free model); setting it was not tried |
| 5 | Resume | **Yes**, after a server restart |
| 6 | MCP tools | **Yes.** Given through `OPENCODE_CONFIG_CONTENT`; asks as `<server>_<tool>` |
| 7 | Read images | **Partial.** The read tool named the colour of a PNG (over ACP). An attached image was refused by this model |
| 8 | Usage and cost | **Yes.** Input, output, reasoning and cache tokens per message, and cost (zero on a free model). ACP reports the same split in the prompt result |
| 9 | Turn and dollar caps | **No setting tried.** The board would count and stop |
| 10 | Stop cleanly | **Yes.** `abort` (and ACP `session/cancel`) ended the running command. **Killing the server does not**: the command finished and wrote its file |
| 11 | No founder secrets | **No, as configured.** A command can read `OPENCODE_SERVER_PASSWORD`, `OPENCODE_PERMISSION` and any variable the server was started with |
| 12 | Plain errors | **Partial.** An expired key says so plainly. Out of usage not tried |

## The open problem

An approved command (a test run, which executes repo code) can read the server password from its environment and could then approve later requests itself. That it can read the password was observed; the self-approval was not tried. Options, none tried: run OpenCode in the Docker Sandbox, remove the variable from commands with a plugin hook, or block commands from reaching the server's port.

## Account terms

No terms for unattended use were found on the OpenCode Go page or elsewhere in the docs read. The Go page says it is meant for OpenCode and similar coding agents and that traffic is watched for abuse. Free models may keep prompts; do not use them on real code without checking.

## Not tried

Pi. A paid model. Effort, out of usage, the Docker Sandbox. The docs site describes a newer (V2) configuration than 1.18.31 uses, so run this again after an upgrade.
