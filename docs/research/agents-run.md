# How agents run: launching Claude Code in a worktree from the factory board

Ticket: samjoshuva/factory-board#3. Researched 2026-12-09 against Anthropic's Claude Code and Agent SDK docs only (all under `code.claude.com/docs/en/`). Docs are versioned loosely; where a feature names a minimum version it is noted. Nothing here was run; these are documented behaviours, not tested ones.

## Recommendation (short)

1. **Use the TypeScript Agent SDK (`@anthropic-ai/claude-agent-sdk`) from a Bun/Node supervisor process, one `query()` per card, with `cwd` set to a per-card git worktree you create yourself with `git worktree add`.** The SDK is "a library that runs the Claude Code binary" ([overview](https://code.claude.com/docs/en/agent-sdk/overview)), so it is the same agent as `claude -p` but with typed messages, callbacks and hooks in-process.
2. **Start every run in `permissionMode: "default"` with a narrow `allowedTools` list, and enforce the human-approval gates with a `PreToolUse` hook plus `disallowedTools` deny rules, not with prompt text.** Deny rules and hooks are evaluated before the permission mode and survive even `bypassPermissions`.
3. **Treat "needs the human" as a state of the card, not a blocked process.** Use a `PreToolUse` hook returning `defer` (headless `-p` mode only, single tool call per turn) or a `canUseTool` callback that stays pending, and persist the session ID so the run can be resumed after approval.
4. **Stream with `includePartialMessages` and read `total_cost_usd` / `modelUsage` from the `result` message** for the board's progress and cost columns. Cost is a client-side estimate, so label it so.
5. **Open the draft PR and any outward action through the same gate**: allow `gh pr create --draft` explicitly, deny `gh pr merge`, migration and release commands, and let the human approve those from the board.

Open risk to settle before v1 ships: **authentication/billing** (see "Cost" and "Risks"). The docs say third-party apps built on the SDK may not offer claude.ai login; an API key is the documented path.

## 1. Headless CLI vs Agent SDK

| | `claude -p` (CLI subprocess) | Agent SDK (TypeScript or Python) |
|---|---|---|
| What it is | The same agent loop, driven from a shell command. "Add the `-p` flag to any `claude` command to run it non-interactively." ([headless](https://code.claude.com/docs/en/headless)) | "A library that runs the Claude Code binary", with built-in tools, permissions, sessions, hooks. ([overview](https://code.claude.com/docs/en/agent-sdk/overview)) |
| Output | `--output-format text \| json \| stream-json`; `--include-partial-messages` with `--verbose` for token deltas ([headless](https://code.claude.com/docs/en/headless#stream-responses)) | Async iterator of typed messages (`system`, `assistant`, `user`, `stream_event`, `result`) |
| Approvals | Allow rules, `--permission-mode`, `--permission-prompt-tool`, or a `PermissionRequest` hook. Without one, calls needing approval are denied ([headless](https://code.claude.com/docs/en/headless#auto-approve-tools)) | `canUseTool` callback that "can stay pending indefinitely" ([user-input](https://code.claude.com/docs/en/agent-sdk/user-input)) |
| Hooks | Shell/HTTP hooks from settings files (`.claude/settings.json`) | The same, plus in-process callback hooks via `options.hooks` ([sdk hooks](https://code.claude.com/docs/en/agent-sdk/hooks)) |
| Language fit | Any language, including Swift for a native Mac app. The overview says to use `claude -p` with `--output-format json` "to drive the same agent loop from a language other than Python or TypeScript." | TypeScript or Python only |
| Failure handling | Exit code 0 on success, non-zero on failure; SIGTERM exits 143 and leaves the turn unfinished; SIGINT ends the turn cleanly ([headless](https://code.claude.com/docs/en/headless#stop-a-run-with-sigterm)) | `interrupt()`, `setPermissionMode()`, `setModel()` on the query object; `maxTurns`, `maxBudgetUsd` options |

Trade-offs:

- **CLI**: smallest surface, no npm dependency, and it works from any host language. You parse NDJSON yourself, and in-process callbacks (`canUseTool`, hook functions) are unavailable, so approvals must go through settings-file hooks, `--permission-prompt-tool` (an MCP tool) or `defer`. Good fit if the board's backend is not TS/Python.
- **SDK**: typed messages, in-process approval callback, programmatic hooks, `interrupt()`, mid-run `setPermissionMode()`, cost fields already parsed. Costs you a TS/Python runtime in the app. Because it wraps the same binary, behaviour matches the CLI.

**Pick the SDK if the board's backend is TypeScript/Python** (likely for a local-first app with a web UI); pick the CLI only if the backend is native Swift/Rust and you accept parsing `stream-json`. Both are the same engine, so switching later is cheap.

### Caveats that affect either choice

- **`--bare` skips hooks.** "`--bare` ... skipping auto-discovery of your hooks, skills ... CLAUDE.md"; "Hooks still don't run in bare mode when you pass them with `--settings`", and "Agent SDK hook callbacks don't run either. Don't use bare mode for a run that needs these hooks." ([headless](https://code.claude.com/docs/en/headless#start-faster-with-bare-mode)). The gate depends on hooks, so do not use `--bare`. It also never reads OAuth/keychain credentials, so it needs `ANTHROPIC_API_KEY`.
- **A repo's own hooks and MCP servers run in `-p` without a trust prompt.** "If you omit `--bare`, `claude -p` runs the hooks in a project's `.claude/settings.json` and connects the MCP servers in its `.mcp.json`, even in a folder you've never trusted." ([headless](https://code.claude.com/docs/en/headless#start-faster-with-bare-mode)). Fine for repos the founder owns; relevant if the board ever works on untrusted repos.
- **Default mode in headless.** From Claude Code v2.1.302, `claude -p` and SDK runs with no mode set start in Manual (`default`) mode, and "calls needing approval are denied unless you approve them with an allow rule, hook, `canUseTool` callback, or `--permission-prompt-tool`" ([permission-modes](https://code.claude.com/docs/en/permission-modes#which-mode-a-non-interactive-run-starts-in)). So an agent with no allow list will fail closed. That is the right default for this board.
- **Branding.** If the board names the engine in its UI: allowed are "Claude Agent" or "{YourAgentName} Powered by Claude"; not permitted are "Claude Code" or "Claude Code Agent" ([overview](https://code.claude.com/docs/en/agent-sdk/overview#branding-guidelines)).

## 2. Worktree isolation

Two options.

**A. Board creates the worktree itself (recommended).** Run `git worktree add <path> -b <branch>` (documented in [worktrees: manage manually](https://code.claude.com/docs/en/worktrees#manage-worktrees-manually)) and launch the agent with `cwd` = that path. The board owns the path, branch name and lifecycle, which is what a card-to-worktree mapping needs. Copy `.env` and similar gitignored files in yourself; `.worktreeinclude` only applies to worktrees Claude Code creates.

**B. Let Claude Code create it** with `claude --worktree <name>`. Creates `.claude/worktrees/<name>/` on branch `worktree-<name>`, branched from the remote default branch unless `worktree.baseRef` is `"head"`; it honours `.worktreeinclude`; `claude -p --worktree` "proceeds without" the trust check ([worktrees](https://code.claude.com/docs/en/worktrees#start-claude-in-a-worktree)). Downsides for the board: "Non-interactive runs with `-p` have no exit prompt, so Claude doesn't clean up their worktrees" and the lock it takes stays until a stale-lock sweep, so you must `git worktree remove` (and `unlock` if needed) yourself anyway.

Facts to design around:

- **Isolation is enforced only when the session is "isolated"** (started with `--worktree` or moved by `EnterWorktree`). It then blocks edits and git commands that target the main checkout. The docs are explicit that this does not track shell writes: "a command that writes into the main checkout without running git there, such as `cp` or a shell redirect, isn't refused" ([worktrees: how Claude Code enforces isolation](https://code.claude.com/docs/en/worktrees#how-claude-code-enforces-isolation)). With option A, set `cwd` to the worktree and add a `PreToolUse` hook that rejects file paths outside it, and consider the sandbox ([sandboxing](https://code.claude.com/docs/en/sandboxing)).
- **Shared state**: worktrees share the repo `.git` directory, and "Yes, and don't ask again" approvals save a rule to the main checkout's `.claude/settings.local.json`, applying to every worktree of the repo ([worktrees: what worktrees share](https://code.claude.com/docs/en/worktrees#what-worktrees-share-with-the-main-checkout)). In the board's UI, do not offer "always allow" (omit `updatedPermissions` in `canUseTool`).
- **Hook paths**: in a Claude-created worktree, `${CLAUDE_PROJECT_DIR}` still points to the main checkout; the hook input's `cwd` is the worktree ([worktrees](https://code.claude.com/docs/en/worktrees)). With option A and `cwd` = worktree, hooks and `.claude/settings.json` load from the worktree checkout itself.
- **Not shared by git, so the board must handle**: `node_modules`, build output, dev-server ports and local DBs. The docs say "A worktree is a fresh checkout, so initialize your development environment there" ([worktrees](https://code.claude.com/docs/en/worktrees#set-up-the-worktree-environment)). Parallel runs that start dev servers (for screenshots) need distinct ports; that is a board-side concern the docs do not solve.
- **Resume into a worktree**: SDK and `-p` resumes re-enter the worktree if it still exists and was Claude-created; they stop with an error for most refusals, and the stream-json `result` carries `startup_failure_reason` (`worktree_unverified`, `worktree_resume_refused`) ([worktrees](https://code.claude.com/docs/en/worktrees#the-session-resumes-outside-its-worktree)). With option A, pass the same `cwd` on resume.

## 3. Permission modes

Modes ([permission-modes](https://code.claude.com/docs/en/permission-modes)):

| Mode | Runs without asking | Fit for factory board |
|---|---|---|
| `default` (alias `manual`) | Reads in working dirs and no-approval actions | **Recommended baseline** with explicit allow list |
| `acceptEdits` | Reads, file edits, `mkdir`/`touch`/`mv`/`cp` in the working dir | Good for the build phase; other shell still needs allow rules |
| `plan` | Reads, no edits; edits reach `canUseTool` | Good for a "plan" card stage that the human approves |
| `auto` | Everything, with a classifier doing background safety checks | Option later; classifier is not a guarantee and has availability requirements |
| `dontAsk` | Pre-approved tools only; anything else denied | Good for unattended runs: fails closed, no waiting |
| `bypassPermissions` | Everything | Docs: "Isolated containers and VMs only". Not for a local Mac |

Key rules for the gate design:

- **Order of evaluation** ([sdk permissions](https://code.claude.com/docs/en/agent-sdk/permissions#how-permissions-are-evaluated)): (1) hooks, (2) deny rules, (3) ask rules, (4) permission mode, (5) allow rules, (6) `canUseTool`. A hook `allow` "doesn't skip the deny-rule and ask-rule steps." Deny rules block "even in `bypassPermissions` mode and when a hook returned `allow`."
- **Allow-listing narrowly works only outside `bypassPermissions`.** "`allowed_tools` does not constrain `bypassPermissions`" ([sdk permissions](https://code.claude.com/docs/en/agent-sdk/permissions#allow-and-deny-rules)).
- **Bash rule patterns match "as written".** `disallowed_tools=["Bash(rm *)"]` denies `rm *` "as written" and `/bin/rm` falls through to the permission mode ([sdk permissions](https://code.claude.com/docs/en/agent-sdk/permissions#allow-and-deny-rules); see also [permissions: bash rule limits](https://code.claude.com/docs/en/permissions#bash-rule-limits)). Argument-pattern deny rules are therefore a fence, not a wall. A hook that parses the command (and a default-deny posture for Bash) is stronger. For the strongest guarantee, remove credentials the agent should not have (e.g. no deploy tokens, no migration `DATABASE_URL` in the worktree env) so an unblocked command cannot succeed.
- **`allowedTools` entries with a bare name skip `canUseTool`.** "Auto-approved tools never reach `canUseTool`" (same page). Put gating logic in hooks, which run for those calls too.
- **Protected paths** (`.git`, `.claude`, `.husky`, `.mcp.json`, shell rc files) prompt in `default`/`acceptEdits`, are denied in `dontAsk`, and are allowed in `bypassPermissions` ([permission-modes](https://code.claude.com/docs/en/permission-modes#protected-paths)). A reason to avoid `bypassPermissions`: it lets the agent edit its own hooks in `.claude/`. Also deny `Edit(.claude/**)` explicitly.
- **Subagents** inherit `plan`, `acceptEdits`, `auto` or `bypassPermissions` from the main session; Claude Code "never applies a `"bypassPermissions"` value" set on a subagent definition ([sdk permissions](https://code.claude.com/docs/en/agent-sdk/permissions#available-modes)).

Suggested policy for a build card:

```
permissionMode: "default"            // or "acceptEdits" once the plan is approved
allowedTools:   ["Read","Glob","Grep","Edit","Write",
                 "Bash(bun test *)","Bash(bun run lint*)","Bash(git status*)","Bash(git diff *)",
                 "Bash(git add *)","Bash(git commit *)","Bash(git push origin <card-branch>)",
                 "Bash(gh pr create --draft *)", <screenshot tool>]
disallowedTools:["Bash(gh pr merge *)","Bash(git push * main*)","Bash(git push --force*)", ...]
hooks:          PreToolUse -> board gate (below)
```

## 4. Hooks as the approval gate

`PreToolUse` runs before the permission prompt and can deny, ask, allow, or defer ([hooks](https://code.claude.com/docs/en/hooks#pretooluse)). Input has `tool_name`, `tool_input`, `tool_use_id`, `cwd`, `permission_mode`. Output (JSON on stdout, exit 0):

```json
{"hookSpecificOutput":{"hookEventName":"PreToolUse",
  "permissionDecision":"deny","permissionDecisionReason":"Migrations need approval on the board"}}
```

Facts that matter:

- **Exit code 2 blocks** and stderr is the reason; "A `PreToolUse` call stays blocked even if the JSON says `"allow"`." Other non-zero exit codes are non-blocking: "The call proceeds unless the hook sets `"onFailure": "block"`." A crashed or timed-out gate hook therefore **fails open by default**: a timed-out `command`/`http`/`mcp_tool` hook "doesn't block by default" ([hooks](https://code.claude.com/docs/en/hooks)). Set `onFailure: "block"` and write the hook to deny on any internal error.
- **A blocking hook beats allow rules**: "A hook that exits with code 2 stops the tool call before permission rules are evaluated, so the block applies even when an allow rule would otherwise let the call proceed." The docs give this exact pattern: allow `Bash`, register a PreToolUse hook rejecting specific commands ([permissions: extend with hooks](https://code.claude.com/docs/en/permissions#extend-permissions-with-hooks)).
- **Multiple hooks**: precedence is `deny` > `defer` > `ask` > `allow` ([sdk hooks](https://code.claude.com/docs/en/agent-sdk/hooks)).
- **Two ways to write it**: shell/HTTP hooks in `.claude/settings.json` (`type: "command"` or `"http"` posting to the board's local server), or in-process callbacks in `options.hooks` (SDK). Matchers filter by tool name (`"Bash"`, `"Edit|Write"`, `mcp__x__.*`) and `if` takes permission-rule syntax such as `"Bash(git *)"`. The HTTP hook type is a neat fit: the board's server decides and the hook is a one-line config.
- **`defer`** is built for exactly this board: "an integration that runs `claude -p` as a subprocess ... a custom UI built on top of Claude Code. It lets that calling process pause Claude at a tool call, collect input through its own interface, and resume where it left off." The turn ends with `stop_reason: "tool_deferred"` and a `deferred_tool_use` in the result; you resume with `claude -p --resume <session-id>`, the hook fires again and returns `allow`. Limits: only in `-p`/SDK non-interactive mode, "only when Claude makes a single tool call in the turn" (otherwise ignored with a warning and the call goes through the normal permission flow, which is a fail-open risk if your allow rules cover the tool), no timeout, session kept on disk until `cleanupPeriodDays` (30 days default), and you must re-pass `--permission-mode` on resume ([hooks: defer](https://code.claude.com/docs/en/hooks#defer-a-tool-call-for-later); requires v2.1.246+). **Do not rely on `defer` alone; use `deny` as the fallback** and have the agent report "blocked: needs approval" so the card moves to "Awaiting approval".
- **`canUseTool` alternative**: the callback "can stay pending indefinitely"; the docs suggest `defer` if the human may take longer than the process can stay alive ([user-input](https://code.claude.com/docs/en/agent-sdk/user-input)). For one local approver who may be away for hours or overnight, `defer`/deny-then-resume is more robust than holding a process open (a Mac sleeping or the app restarting would lose it).
- **`PermissionRequest` hook** fires when a call needs a decision, with output `decision.behavior` `allow`/`deny`; exit code 2 is not read as a decision there. Useful to push a notification to the board ([hooks](https://code.claude.com/docs/en/hooks#permissionrequest)).
- **Other gaps**: `@file` mentions in the prompt include file contents with no tool call, so `PreToolUse` does not see them ([common-workflows](https://code.claude.com/docs/en/common-workflows#reference-files-and-directories)); do not interpolate `@path` for sensitive files. `EndConversation` skips PreToolUse. A hook `allow` cannot approve recognised critical-path `rm`.
- **Plan mode caveat**: in plan mode, a hook `allow` has no effect on edits ([permissions](https://code.claude.com/docs/en/permissions#hook-approvals-in-plan-mode)).

Gate matrix for the board's blocked actions (all enforced in the hook, with deny rules as belt-and-braces):

| Action | Detect | Decision |
|---|---|---|
| Migration (`drizzle-kit migrate`, `prisma migrate`, `psql`, any file under `migrations/` written to a real DB) | Bash command match, plus Edit/Write path under migrations dir | defer, else deny; creating the migration file in the worktree can be allowed, *running* it is the gated step |
| Merge (`gh pr merge`, `git merge` into main, `git push` to main/protected branches) | Bash command parse | deny |
| Release/deploy (`gh release`, `vercel --prod`, `npm publish`, tags) | Bash command parse | deny |
| Outward actions (email, Slack, posting, webhooks, `curl -X POST` to non-allow-listed hosts, WebFetch to unknown domains) | Bash/WebFetch/MCP tool name and URL | defer/deny |
| Draft PR | `gh pr create --draft` | allow (reject if no `--draft`) |

Bash parsing is the weak spot (quoting, subshells, env-var indirection). Prefer an allow-list of exact commands over a deny-list, and give the agent no credentials for the gated systems.

## 5. Session resume

- Session = the conversation (not the filesystem). Persisted automatically as JSONL under `~/.claude/projects/<encoded-cwd>/*.jsonl` ([sessions](https://code.claude.com/docs/en/agent-sdk/sessions)).
- Capture `session_id` from the `result` message (present on success and error), and in TS also from the init `system` message. Store it on the card.
- Resume with `options.resume = id` (SDK) or `claude -p --resume <id>`; `continue: true` / `--continue` takes the most recent session in the directory (fine only when one conversation runs per directory). Per-card worktrees make `cwd` unique, so `continue` is workable, but explicit `resume` is safer.
- `forkSession: true` creates a new session with copied history; "Forking branches the conversation history, not the filesystem."
- Resume works "from any working directory" on the same machine; to resume across machines use a `SessionStore` adapter ([sessions](https://code.claude.com/docs/en/agent-sdk/sessions#resume-across-hosts)). Local-first v1 needs none of that.
- Resuming after a limit: runs that end with `error_max_turns` or `error_max_budget_usd` can be resumed with a higher limit.
- Resuming a deferred call: see section 4. Resume without a prompt until the hook returns `allow` or `deny`.
- Hygiene: sessions are cleaned up after `cleanupPeriodDays` (default 30). Worktrees and sessions are separate; a deleted worktree makes the resume continue in the launch directory ("Deleted worktree" in the worktrees page), so verify the path exists before resuming.
- `persistSession: false` (TS) avoids writing transcripts, but then nothing can be resumed. Do not use it.

## 6. Background and parallel runs

- **Parallel = N independent processes, one per card/worktree.** The SDK/CLI have no scheduler; the board is the supervisor (queue, concurrency cap, per-run process handle). Each `query()` spawns its own Claude Code process.
- `claude -p` rejects `--bg` ("Claude Code rejects `--bg`" with `-p`); the built-in background sessions/agent view are an interactive feature ([agent-view](https://code.claude.com/docs/en/agent-view)) and not an API for a custom board. Do not build on them.
- **Within a run**: `-p` waits for background work Claude itself started (background commands, subagents, Monitor watches) after the turn, with a 10-minute idle cap (`CLAUDE_CODE_PRINT_BG_WAIT_CEILING_MS` to change or `0` for none). A long dev server started by the agent for screenshots counts as background work and holds the run open until it exits; instruct the agent to stop it, or have the board supervise the dev server itself ([headless: background tasks at exit](https://code.claude.com/docs/en/headless#background-tasks-at-exit)). A long Bash command can move to the background at timeout and the run can exit 0 before it finishes; raise `BASH_DEFAULT_TIMEOUT_MS` for long test suites.
- **Subagents** can split work inside one run and can use `isolation: worktree` ([worktrees](https://code.claude.com/docs/en/worktrees#isolate-subagents-with-worktrees)). For v1 prefer one agent per card; subagent cost and `usage` accounting are more complicated (see section 8). `AskUserQuestion` is not available in subagents.
- **Concurrency limits**: the docs do not state a per-machine run limit; the practical limits are API rate limits, CPU/RAM per Claude Code process plus per-run dev servers/test runs, and ports. Start with a small cap (e.g. 2 to 3) and measure.
- **Stopping**: SIGINT or `interrupt()` ends the turn cleanly; SIGTERM exits 143, runs only `SessionEnd` hooks, and leaves the turn unfinished with no result recorded. Use `interrupt()` for the board's "stop" button, and the SDK's resume to continue. Orphaned process trees are a board concern: on SIGTERM Claude Code kills the Bash process tree, but test runners and dev servers the agent detached may linger.

## 7. Streaming progress to the UI

- **SDK**: set `includePartialMessages: true`. You get raw API `stream_event`s (`message_start`, `content_block_start`, `content_block_delta` with `text_delta` or `input_json_delta`, `content_block_stop`, `message_stop`) interleaved with complete `assistant` messages and a final `result` ([streaming-output](https://code.claude.com/docs/en/agent-sdk/streaming-output)).
- **CLI**: `--output-format stream-json --verbose --include-partial-messages` yields NDJSON of the same events; find the `result` message by `type` because "a message such as a task notification can follow a result and start another turn" ([headless](https://code.claude.com/docs/en/headless#stream-responses)). A slow reader gets up to 30 seconds to drain before the process exits.
- **What a board needs, and where it comes from**:
  - Current activity ("Running tests", "Editing src/x.ts"): `content_block_start` with `tool_use` name, or the complete `assistant` message's `tool_use` block (name plus `input`); the `user` message carries the `tool_result`.
  - Live text: `text_delta`.
  - Retry/backoff: `system/api_retry` event with `attempt`, `max_retries`, `retry_delay_ms`, `error`.
  - Init metadata: `system/init` (model, tools, MCP servers, plugin and MCP errors; `mcp_server_errors` should fail the run if a needed server did not load).
  - Permission events: with stream-json, denials appear as `permission_denied` system messages and the final `result` lists them in `permission_denials` ([headless](https://code.claude.com/docs/en/headless#turn-off-permission-prompts-in-unattended-runs)). That is the board's "blocked, needs approval" signal if you use deny.
  - Per-subagent attribution: `parent_tool_use_id` on complete messages (`null` for main). "Stream events are emitted for the main session only; token-level deltas from subagents aren't forwarded" ([streaming-output](https://code.claude.com/docs/en/agent-sdk/streaming-output#streamevent-reference)). Use `--forward-subagent-text` on the CLI for subagent text.
- **Limitations**: a cut-off stream may lack `content_block_stop`/`message_delta` but still ends with `message_stop`; treat an open `tool_use` block at `message_stop` as incomplete input. Structured-output JSON streams as unvalidated `input_json_delta`. Fixed in v2.1.290+ (bundled with TS SDK 0.3.290+ and Python SDK 0.2.164+).
- **Screenshots**: no built-in streaming of images; the agent writes files (via Playwright or similar) into the worktree and the board reads them from disk and attaches them to the card. A tool for screenshots is an MCP server or a Bash command, both of which need to be allowed explicitly.
- **Hook events as progress**: hooks fire `PostToolUse`, `SubagentStop`, `Stop`, etc. ([sdk hooks](https://code.claude.com/docs/en/agent-sdk/hooks)). An HTTP hook posting each event to the board's server is an alternative to parsing the stream, and it also works for the CLI.

## 8. Cost and usage reporting

- The `result` message carries `total_cost_usd`, cumulative `usage`, and `modelUsage` (per model: `costUSD`, token counts, cache read/creation tokens). Both success and error results carry them, so read them from every result ([cost-tracking](https://code.claude.com/docs/en/agent-sdk/cost-tracking)). CLI: `--output-format json` includes `total_cost_usd` and a per-model breakdown ([headless](https://code.claude.com/docs/en/headless#pipe-data-through-claude)).
- **They are estimates**: "client-side estimates, not authoritative billing data ... computed locally from a price table bundled at build time ... Don't bill end users or trigger financial decisions from these fields." Label board numbers "est.".
- **Resumed sessions report the whole session's spend**, so for a card with several resumes, read the latest result; "summing results double-counts" (since v2.1.277). Independent calls (no resume) are additive.
- **Subagents**: `usage` excludes them; `total_cost_usd` and `modelUsage` include them. "Use `modelUsage` ... for whole-tree token accounting; the `usage` field undercounts as soon as nesting occurs." Where possible, account from `total_cost_usd`/`modelUsage`.
- **Per-step usage** exists on assistant messages but parallel tool calls share a message ID (deduplicate), and per-step `output_tokens` is a placeholder; take output tokens from the result.
- **Budget guard**: `maxBudgetUsd` (SDK) / `--max-budget-usd` (CLI) stops a run; it counts only that call's own spend (restored totals from a resume don't count), the result subtype is `error_max_budget_usd`, and the run can be resumed with a higher limit. Also `maxTurns`. Use both as a per-card cap so a loop cannot burn money unattended. With a budget cap, background work is stopped rather than awaited ([headless](https://code.claude.com/docs/en/headless#background-tasks-at-exit)).
- **After a crash** the final `error_during_execution` result may be zeroed; keep the last non-zero running total from earlier messages.
- **Prompt caching** is automatic; the default cache TTL is 5 minutes on API-key auth, and `ENABLE_PROMPT_CACHING_1H` raises writes to 1 hour at a higher write price ([cost-tracking](https://code.claude.com/docs/en/agent-sdk/cost-tracking#extend-the-prompt-cache-ttl-to-one-hour)). A card that pauses for human approval for longer than 5 minutes will pay full input price again on resume; one cost of the human-gate design.
- **Authoritative spend** lives on the Console/usage dashboard ([costs](https://code.claude.com/docs/en/costs)).

## 9. Risks and open questions

1. **Authentication/billing for a board app.** The SDK overview says: "Unless previously approved, Anthropic does not allow third party developers to offer claude.ai login or rate limits for their products, including agents built on the Claude Agent SDK. Use the API key authentication methods described in the Quickstart instead." For a personal single-user local tool, the docs do not say whether running with the user's own subscription login is acceptable; `claude -p` as the user's own installed CLI uses their normal login, whereas `--bare` never reads OAuth/keychain. This needs a decision (API key vs the founder's own CLI login) and probably a check with Anthropic. Not answered by the docs.
2. **Fail-open gate.** Non-2 exit codes and timeouts do not block by default; `defer` is ignored when the turn has several tool calls. Mitigate with `onFailure: "block"`, deny-by-default allow lists, and not giving the agent credentials for gated systems. The docs do not describe any hard guarantee that a hook runs for every tool call (e.g. `@file` mentions bypass it).
3. **Bash command parsing** is inherently leaky (pattern matching "as written"). Use allow-lists of exact commands, and the OS sandbox ([sandboxing](https://code.claude.com/docs/en/sandboxing)) for filesystem and network restriction if v1 can afford it. The sandbox's effect on `git commit` in worktrees has caveats (index.lock in subdirectories).
4. **Version drift.** Several features are version-gated (defer v2.1.246+, default-to-Manual v2.1.302+, session cost restore v2.1.277+, worktree resume errors v2.1.260+). Pin the SDK/CLI version and read its changelog (TS: github.com/anthropics/claude-agent-sdk-typescript/blob/main/CHANGELOG.md).
5. **Not answered by the docs**: maximum safe parallel runs per machine; whether the agent can take screenshots without an MCP/Playwright setup (it can run any allowed Bash command, so the answer is "via tools you provide"); exact rate limits per account.

## Sources

All first-party Anthropic documentation:

- Run Claude Code programmatically (headless / `-p`): https://code.claude.com/docs/en/headless
- Agent SDK overview: https://code.claude.com/docs/en/agent-sdk/overview
- Agent SDK permissions: https://code.claude.com/docs/en/agent-sdk/permissions
- Agent SDK hooks: https://code.claude.com/docs/en/agent-sdk/hooks
- Agent SDK handle approvals and user input (`canUseTool`): https://code.claude.com/docs/en/agent-sdk/user-input
- Agent SDK sessions: https://code.claude.com/docs/en/agent-sdk/sessions
- Agent SDK streaming output: https://code.claude.com/docs/en/agent-sdk/streaming-output
- Agent SDK cost tracking: https://code.claude.com/docs/en/agent-sdk/cost-tracking
- Claude Code permission modes: https://code.claude.com/docs/en/permission-modes
- Claude Code permissions (rules, hooks precedence): https://code.claude.com/docs/en/permissions
- Claude Code hooks reference: https://code.claude.com/docs/en/hooks
- Worktrees: https://code.claude.com/docs/en/worktrees
- Common workflows (worktrees, `@` mention caveat): https://code.claude.com/docs/en/common-workflows
