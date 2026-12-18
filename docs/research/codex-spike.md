# Spike: can Codex run Factory's work?

Ticket: #81. Run 2026-12-18 on the founder's Mac with `codex-cli 0.179.0-alpha.5.1` (the copy inside ChatGPT.app, `Contents/Resources/codex-cli/bin/codex`), signed in with ChatGPT, model `gpt-6-luna` by default. All runs were in a throwaway repo, through `codex exec --json` with `--ignore-user-config`. Requirements are those of `harness-contract.md`. Each result is from one run unless said otherwise.

## Verdict

**Possible as a builder through `codex app-server`, not through `codex exec` with hooks.** Stop and secrets pass only with work in the adapter (see "Remaining items"). Whether that is enough for an adapter ticket is open: the account-terms question is not settled. Codex gets a direct adapter (ADR 0017).

With `exec` and `PreToolUse` hooks the guard passes the canary but fails open. With `app-server` and every action sent to the client for approval, the guard failed closed in every case tried (see "App-server approvals"). The table below is the `exec` run; requirement 1 is answered again there.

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
| 10 | Stop cleanly | See "Remaining items" |
| 11 | No founder secrets | See "Remaining items". Sign-in lives in `~/.codex/auth.json`; what a sandboxed run would use is open. The sandbox's read access to the home folder was not checked |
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

## App-server approvals

`codex app-server` speaks JSON-RPC over stdio and asks the client before an action with `item/commandExecution/requestApproval`, `item/fileChange/requestApproval` and `mcpServer/elicitation/request`. The client answers `accept` or `decline`. Run with `--disable unified_exec --disable unified_exec_tty`; the thread set `approvalsReviewer: "user"` and `ephemeral: true`. The schema says eligible sessions otherwise default to `auto_review`, where a Codex subagent approves in place of the board.

A shell write needing escalation (`approvalPolicy: on-request`, sandbox `read-only`):

| What the client did | File changed? |
| --- | --- |
| `accept` (control) | Yes |
| `decline` (also for `apply_patch`) | No |
| Never answered (watched 45 s) | No |
| Answered with a JSON-RPC error | No |
| Answered with a malformed result | No |
| Process killed while the request was open | No |
| stdin closed | No |

Which actions ask at all, with the client declining:

| Action | `on-request` | `untrusted` |
| --- | --- | --- |
| Command that only reads (`pwd`, `cat` outside the workspace) | **Runs, no request** | Asks |
| Shell write inside a `workspace-write` sandbox | **Runs, no request** | Asks |
| `apply_patch` inside `workspace-write` | not tried | Asks |
| MCP tool call | Asks | not tried |
| Web search | not tried | **Runs, no request** |
| Image view tool | not tried | **Runs, no request** |

So the setting for a builder is `approvalPolicy: untrusted`. The client then hands each request to `gates::guard` and accepts or declines. An accepted command may run outside the sandbox: an accepted `git commit` in a linked worktree succeeded after a second request, which clears the commit problem above. It also means the guard, not the sandbox, is the fence once it says yes.

What the adapter would have to do:

- Set `approvalPolicy: untrusted` and `approvalsReviewer: user`; treat any other value in the thread's answer as a failed canary.
- Disable `unified_exec` and `unified_exec_tty`, and `web_search` (`web_search="disabled"` was checked on `exec` only).
- Use its own `CODEX_HOME`, so a user's saved rules, project trust or MCP approval settings cannot auto-allow anything. **Not tried**; `app-server` loaded the user's config in these runs.
- Join a file-change request to its `item/started` by `itemId`: the request itself carries no path.
- Expect the image view tool to read any image without asking. A readable proof folder would need the sandbox or a mount to protect it.

## Remaining items

Run on `app-server` after the tables above, with the settings listed there.

| Item | Result |
| --- | --- |
| Stop with `turn/interrupt` | **The running command is not stopped.** The turn reports `interrupted`; the command finished 40 s later and wrote its file |
| Stop by killing `app-server` | **The command survives** and still writes its file |
| Stop by killing the whole process tree | Works. Commands run in their own process groups, so killing the server's group would not be enough; the runner has to walk the descendants. One run |
| Separate `CODEX_HOME` | Works. Guard settings held. Signed in by a symlink to the user's `auth.json`, removed afterwards |
| Signed out | `account/read` returns `account: null`, a clean check. A turn retries with 401 errors before failing |
| Environment | Only what `app-server` is started with reaches commands; a variable in the parent alone did not. **What it is started with does reach commands**, so an API key would too; `-c 'shell_environment_policy.exclude=[...]'` removed it (with a dummy name) |
| Sign-in file | `$CODEX_HOME/auth.json` is readable by a command once accepted. The guard must refuse it, and the image view tool reads without asking |
| Resume (`thread/resume`) | Context, approval policy, reviewer and effort were kept, and `pwd` still asked. The thread must not be `ephemeral` |
| Effort | `effort: "low"` on a turn showed as the thread's effort on resume |
| Board tool accepted | The MCP call ran and reached our server |
| Network | Declined: nothing ran. Accepted: the command fails in the sandbox, asks again, then has network |

Requirements 10 and 11 therefore pass only if the adapter kills the process tree on stop, gives Codex its own `CODEX_HOME`, keeps secrets out of the command environment, and the guard refuses the sign-in file. How the runner would sign in without the user's own `auth.json` (an API key) was not tried.

## Running through ACP

Not tried. `@agentclientprotocol/codex-acp` (2.16.1 on npm) drives `app-server`. It depends on `@openai/codex ^0.178.0`, a download of about 380 MB unpacked, plus small packages. To check: whether it lets the client set the approval policy and reviewer, pass the `--disable` flags and config, and whether its cancel leaves commands running as `turn/interrupt` does.

## Not tried

- ACP, as above.
- Out of usage, subagents, the Docker Sandbox, API-key sign-in.
