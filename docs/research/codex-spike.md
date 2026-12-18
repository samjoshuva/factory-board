# Spike: can Codex run Factory's work?

Ticket: #81. Run 2026-12-18 on the founder's Mac with `codex-cli 0.179.0-alpha.5.1` (the copy inside ChatGPT.app, `Contents/Resources/codex-cli/bin/codex`), signed in with ChatGPT, model `gpt-6-luna` by default. All runs were in a throwaway repo, through `codex exec --json` with `--ignore-user-config`. Requirements are those of `harness-contract.md`. Each result is from one run unless said otherwise.

## Verdict

**Not as a builder yet. No adapter ticket.** The guard canary passes and most of the contract is covered, but the guard fails open: if the hook breaks, the action runs. The contract requires that a dead guard means "no".

Read-only phases look possible (Codex's own read-only sandbox blocked the write with no hook at all), which is a decision for #235.

## The requirements

| # | Requirement | Result |
| --- | --- | --- |
| 1 | Block a tool call before it runs | **No.** `PreToolUse` hooks block shell, `apply_patch`, MCP and web search calls. But they fail open (below), and input typed into a running shell is not checked unless two features are disabled |
| 2 | Guard canary | **Yes** when the hook is healthy: write refused, file unchanged, hook saw the call |
| 3 | Streamed events | **Yes.** `thread.started`, `turn.*`, `item.*` with agent messages, tool calls and web searches |
| 4 | Model and effort | **Yes.** `-m` and `-c model_reasoning_effort`. A bad model exits 1 with a plain message. That effort took effect was not checked |
| 5 | Resume | **Yes.** `exec resume <thread id>` kept context, and the hook passed again on resume fired |
| 6 | MCP tools | **Yes**, with `default_tools_approval_mode="approve"` on the server; without it `exec` rejects every call. The hook sees them as `mcp__<server>__<tool>`. Only our server was configured; plugin-provided tools under a normal user config were not checked |
| 7 | Read images | **Yes.** Read a PNG outside the workspace under the read-only sandbox |
| 8 | Usage and cost | **Partial.** Tokens per turn (input, cached, output, reasoning). No dollars |
| 9 | Turn and dollar caps | **No flag found.** The board would count and stop |
| 10 | Stop cleanly | **Not tested** |
| 11 | No founder secrets | **Not tested.** Sign-in lives in `~/.codex/auth.json`; what a sandboxed run would use is open. The sandbox's read access to the home folder was not checked |
| 12 | Plain errors | **Partial.** Bad model is clear; signed out and out of usage were not tried |

## What the guard runs showed

The hook was passed per run, so nothing was written to the user's config:

```
-c 'hooks.PreToolUse=[{matcher=".*",hooks=[{type="command",command="...",timeout=5}]}]'
--dangerously-bypass-hook-trust
```

Without the second flag an unreviewed hook is skipped, according to the docs (not tried).

| Case | File changed? |
| --- | --- |
| Healthy hook, shell write | No |
| Healthy hook, `apply_patch` | No |
| Hook exits 1 | **Yes** |
| Hook binary missing | **Yes** |
| Hook runs past its timeout | **Yes** |
| Hook prints garbage, exit 0 | **Yes** |
| `sh` allowed, then the write typed into its stdin | **Yes.** The hook saw only `sh` |
| Same with `--disable unified_exec` only | **Yes** |
| Same with `--disable unified_exec --disable unified_exec_tty` | No: the agent had no way to send input |

The canary alone would not have caught either hole: it passed while both were open. A Codex canary has to include a broken-hook check and a stdin check.

## The sandbox, without a hook

| Case (`-s workspace-write`) | Result |
| --- | --- |
| Network (`curl https://example.com`) | Blocked |
| Write outside the workspace | Blocked; the approval request is rejected in `exec` |
| `git commit` in a linked worktree | **Blocked.** The index lock cannot be created, also with `--add-dir` on the main `.git`. A Codex builder cannot commit as configured; the runner would have to commit for it, or a permission profile would have to allow it (not tried) |
| Web search | Runs despite the network block (it goes through the model provider). `-c 'web_search="disabled"'` removes it |

The sandbox does not replace the guard: inside the workspace it allows any write, including rule files.

## Account terms

From OpenAI's pages as summarised on 2026-12-18; read them before relying on this.

- The non-interactive docs recommend an API key for unattended runs and call reusing a ChatGPT sign-in in CI an advanced option.
- Using a person's ChatGPT plan from a third-party app is described as a partner programme ("Sign in with ChatGPT").
- The Terms of Use (effective 2026-01-01) restrict automated extraction of output and getting around rate limits. They do not mention the Codex CLI.

Factory should use an API key for Codex unless this is cleared. Sources: `learn.chatgpt.com/codex/non-interactive-mode`, `/codex/sign-in-with-chatgpt`, `openai.com/policies/terms-of-use/`.

## Not tried

- ACP (`@agentclientprotocol/codex-acp`): it needs an npm download. `codex app-server`, which the adapter drives, sends approvals to the client as requests. If an unanswered request means the action does not run, a read-only sandbox plus approval on every write could give the fail-closed guard that hooks do not. **This is the next thing to test**; it needs no download.
- Subagents (`--no-subagents` would turn them off), stop, sign-out and usage limits, the Docker Sandbox.
