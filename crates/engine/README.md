# factory-board-engine

All board behaviour lives here. The Tauri shell and the React UI are thin clients.

## Interface

```rust
let mut engine = Engine::new(ports)?;           // loads state from the Store
let events: Vec<Event> = engine.dispatch(cmd)?;  // command in, events out; state persisted
let state: &BoardState = engine.state();         // current board
```

- `Command` (serde-tagged enum): everything a client can ask for. Add a variant per behaviour.
- `Event`: what happened. The shell forwards them to the UI.
- `BoardState`: the whole board, serialisable.
- `dispatch` is atomic: on error nothing changes and nothing is saved.

## Adapters (`ports.rs`)

`AgentRunner`, `Worktrees`, `GitHub`, `Store`, `Clock`, `ProofFolder`, `RepoFiles` are traits, injected
through `Ports`. `fakes` has an in-memory version of each (`Fakes::new().ports(now)`); fakes are
scriptable (for example `FakeAgentRunner.scripted`). Traits are synchronous. The agent runner is
streaming through a callback: `run(request, sink)` calls the sink per message and the sink answers
carry on or stop.

## Morning review

`engine.morning_review()` derives the queue from the board: Needs you, Failed, Running (by
status, any phase), then Inbox ideas (idle in Inbox) and Ready (idle in Ready). Blocked and
other idle cards are not queued. The shell's store is a JSON file in the app data dir; the
GitHub adapter is `GhCli` (`src-tauri/src/gh_cli.rs`), which uses the `gh` login; before a repo is
connected, new Ideas get local numbers from `LocalIssues`.

## GitHub sync

`ConnectRepo` checks the `gh` login and saves the repo; `Sync` is one pull. It sends an ETag
so an unchanged repo is a 304, imports issues labelled `inbox` as Ideas (label removed through
the outbox), and merges per field: GitHub wins open or closed, labels are unioned, a body
changed on both sides keeps the board's text, holds GitHub's in `body_conflict` and emits
`BodyConflictFlagged` until `ResolveBodyConflict`. Writes in `github.outbox` go out serially,
oldest first; a failure stops the run and leaves the rest queued (`Synced.error`). The shell
runs `Sync` every minute. Tests: `tests/github_sync.rs` with `FakeGitHub`.

## Testing rule

Test only through `dispatch`, `state` and `morning_review` with the fakes (see `tests/scenarios.rs`). Do not
assert on internals or adapter call order beyond what the outcome needs.

## Project config and connect wizard

Each repo keeps `factory.toml` (this repo's own is at the root). `engine.project_config(repo)` loads
and validates it (`config.rs`); errors name the line and the fix, and the file is rejected if it
holds a secret value or a database that is not on this machine. The wizard is a command pair:
`ProposeConfig { repo }` drafts a file from `package.json`, `Cargo.toml`, CI workflows and rules files
into `BoardState.pending_configs` (writes nothing); `ApproveConfig { repo }` writes it through the
`RepoFiles` adapter. Test with `fakes.repo` (see `tests/config.rs`).

## Agent runs

`StartRun { card, repo, prompt }`, `ResumeRun { card, repo }` and `TeardownRun { card, repo }`
(`runs.rs`; tests in `tests/runs.rs` with `FakeAgentRunner` scripts and `FakeWorktrees`). `repo` is
the local checkout holding `factory.toml`.

- Start makes a worktree (`Worktrees` port, branch `factory/card-N`, folder beside the repo), runs
  `[worktree] setup` commands inside it, then the agent. Commands may use `{db}` (the card's private
  test database, `factory_card_N`) and `{card}`; the same are exported as `FACTORY_DB_NAME` and
  `FACTORY_CARD`. So `setup = ["createdb {db}"]` and `teardown = ["dropdb --if-exists {db}"]` give each
  card its own database. The fake worktree adapter understands `createdb` and `dropdb` only.
- Progress is stored on the card (`BoardState.runs[card].progress`, last 200 lines) and streamed as
  `RunProgress` events. Use `engine.dispatch_with(cmd, &mut |event| ..)` to see them live; `dispatch`
  returns the same events at the end. The card goes Ready to Building with status Running, then Idle
  (completed or stopped), Needs you (cap reached) or Failed (setup or agent failed).
- The session id is stored; `ResumeRun` continues it in the same worktree, with the spend and turns
  used so far taken off the remaining caps.
- Caps: `[limits] cost_usd_per_card` and `max_turns_per_card`. The engine stops the run itself when a
  usage update reaches a cap, and also passes the remainder to the real command. The reason is plain
  and names the setting to raise. A capped run cannot resume until the file's cap is raised.
- Teardown runs `[worktree] teardown`, then removes the worktree. The branch is kept.
- Long runs: the shell does not hold the engine during a run. It calls `prepare_run`,
  `PreparedRun::execute` (touches no engine state) and `finish_run`; the blocking commands do the same
  three steps in one. A run left Running by a crash is not recovered yet.

### Real adapters (shell)

`src-tauri/src/claude_runner.rs` starts `claude -p --output-format stream-json --verbose
--permission-mode default` (prompt on stdin, caps and `--resume` as flags) as a child in the worktree.
It never reads or stores the Claude login: the child gets a cleared environment with `PATH`, `HOME`
and similar plus the config's `allowed_env`, and finds its own login through `HOME`. Credential
variables (`ANTHROPIC_API_KEY`, `ANTHROPIC_AUTH_TOKEN`, `CLAUDE_CODE_OAUTH_TOKEN`) are stripped, except
that `api_key_switch = true` passes `ANTHROPIC_API_KEY` from the board's own environment. The
`stop_run` command sends SIGINT; the run ends as Stopped. The worktree adapter uses `git worktree` and
`sh -c`. Tauri commands: `start_run(card, repo, prompt, resume)` (events on `run-event`), `stop_run(card)`.
Hooks and approval gates are other tickets; for now the child runs in the default permission mode, so
unapproved tools are denied.

### Manual check with the real command

Not run in tests or CI; needs a signed-in `claude`.

1. In a terminal, run `claude` once and sign in (or set `api_key_switch = true` and export `ANTHROPIC_API_KEY`).
2. In a scratch repo with a `factory.toml` (`base_branch`, `setup = ["echo $FACTORY_DB_NAME"]`,
   `[limits] cost_usd_per_card = 0.5`, `max_turns_per_card = 5`), put a card in Ready.
3. `pnpm tauri dev`, then in the webview console invoke `start_run` with `{card: N, repo:
   "/path/to/scratch", prompt: "Create hello.txt", resume: false}` and listen for `run-event`.
4. Expect RunStarted, RunProgress lines, RunEnded. Check `<repo>-worktrees/card-N/hello.txt` exists.
5. Call `stop_run` mid-run, then `start_run` with `resume: true`: the same session continues.
6. Lower the caps to force a cap stop and read the reason. Then dispatch a `teardown_run` command and check the worktree folder is gone.
