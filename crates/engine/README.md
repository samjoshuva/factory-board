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

## Tickets, Specs and dependencies

`PromoteToTicket` needs at least one non-empty criterion and writes them as a numbered list
under "Acceptance criteria" in the issue body (Idea to Ticket, Inbox to Planning).
`AddSubIssue` and `AddBlockedBy` queue outbox writes; both GitHub endpoints take the other
issue's database id, which the mirror learns on each pull (`IssueMirror.database_id`). Pulls
read parent and blockers back (local edges still in the outbox are kept). A parent of cards
is a Spec (`CardKind::Spec`): it stays out of the Morning review and `engine.specs()` gives
its shipped-of-total rollup (child closed or in Shipped). An idle card with an open blocker is
Blocked; it returns to Idle once every blocker is closed. Tests: `tests/tickets.rs`.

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

## Moves and the Kanban view

`MoveCard { card, to, by }`. The founder (`Mover::Founder`) can move a card to any other phase;
it lands idle. An agent (`Mover::Agent`) may only take Inbox to Planning, Ready to Building,
Building to Proving and Proving back to Building. The gates (Planning to Ready, Proving to
Review, Review to Shipped) and everything backwards or skipping are refused: the command
succeeds with `Event::MoveRefused`, the card stays, and the refusal is written to the card's
timeline (`engine.timeline(card)`, `BoardState.timelines`) so it is never lost. Every move is
recorded there too. `engine.kanban()` gives seven columns in order plus the need-you count;
idle Review cards also show in the Morning review (`in_review`). Tests: `tests/moves.rs`.

## Card page: criteria, timeline and comments

`engine.card_page(card)` returns the card, its numbered criteria (read from the issue body's
"Acceptance criteria" list, numbered or checkbox; state `pending`/`proved`/`unproved`/
`not_applicable` plus an evidence link, set by `SetCriterion`), the timeline, and for a Review
card the Tickets it carries (`CarryTickets`, which makes the card a `CardKind::Review`). The
timeline is `BoardState.timelines` (shared with moves): moved, move refused, captured, imported, promoted, comment, criterion updated, comments
delivered. `AddComment` records a comment; `engine.pending_comments(card)` returns those no
agent run has taken yet, and the runner dispatches `MarkCommentsDelivered` once it has them.
Tests: `tests/card_page.rs`.
