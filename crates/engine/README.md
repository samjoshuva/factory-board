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

## Testing rule

Test only through `dispatch` and `state` with the fakes (see `tests/scenarios.rs`). Do not
assert on internals or adapter call order beyond what the outcome needs.
