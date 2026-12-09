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

`AgentRunner`, `GitHub`, `Store`, `Clock`, `ProofFolder` are traits, injected through `Ports`.
`fakes` has an in-memory version of each (`Fakes::new().ports(now)`); fakes are scriptable
(for example `FakeAgentRunner.scripted`). Traits are synchronous for now; revisit when the real
agent runner needs streaming.

## Morning review

`engine.morning_review()` derives the queue from the board: Needs you, Failed, Running (by
status, any phase), then Inbox ideas (idle in Inbox) and Ready (idle in Ready). Blocked and
other idle cards are not queued. The shell's store is a JSON file in the app data dir; the
GitHub adapter is still a local counter stand-in (`src-tauri/src/file_store.rs`).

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
