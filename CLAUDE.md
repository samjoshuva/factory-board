# Factory

Desktop board (Tauri v2 + React + Tailwind + shadcn, Rust engine). Words are fixed in `GLOSSARY.md`; tracker conventions in `docs/agents/issue-tracker.md`.

## Commands

- `pnpm install` then `pnpm tauri dev`: start the app (one command, starts Vite and the shell).
- `.env` (copy `.env.example`, git-ignored): `FACTORY_BOARD_GITHUB_CLIENT_ID=` enables Sign in with GitHub in `pnpm tauri dev`; a real env var wins, empty means not set. Setup steps are in `README.md`.
- `pnpm build`: type-check and build the frontend.
- Releasing (a tag builds, signs and publishes the update files) and the updater key: `docs/releasing.md`. The app's version is written only in `package.json`. The shell's `updates.rs` checks the public release and installs; the engine has no part in it.
- `node scripts/build-docs.mjs`: rebuild the website's docs (`docs/guide/*.md` into `site/docs/`) after changing a page, or the header or footer of `site/index.html`. Update the guide when a change alters what people see or press.
- The website deploys from GitHub through Vercel (`vercel.json` at the root): a push to `main` goes live, a pull request gets a preview. The build makes `site/demo`; `site/docs` is committed, not built there.
- `cargo test`: engine scenarios (Rust needs `$HOME/.cargo/bin` on PATH).

## Architecture

- `crates/engine`: all behaviour. One interface: `Engine::dispatch(Command) -> Vec<Event>` and `Engine::state() -> &BoardState`. Agent runner, GitHub, store, clock and proof folder are adapter traits (`ports.rs`) with in-memory fakes (`fakes/`). Details in `crates/engine/README.md`.
- `src-tauri`: thin shell. Holds one `Engine` (`host.rs`), exposes it as Tauri commands (`commands/`), runs long work in the background (`jobs.rs`: takes a `Job` from the engine, executes it without the engine, records it and runs what the engine says follows; it decides nothing about order) and the clocks (`sync.rs` and the Orchestrator's wakes in `orchestrator.rs`; the sync pass also dispatches `CheckWaits`); the rest are adapters. No behaviour here. Never hold the engine across slow work (take a Job, execute it without the engine, finish it), and mark commands that touch it, disk or network `async` so they stay off the UI thread.
- `src`: React UI. A thin client; it never decides board rules. In a plain browser (`pnpm dev`, no Tauri) `src/lib/engine.ts` swaps in `src/lib/mock/`, a seeded in-memory board with the same `engine` surface, so the whole UI can be exercised without the shell (`?demo=empty` is a first visit: it opens the new-factory flow in the whole window (`src/components/newfactory/`, mock in `src/lib/mock/factories.ts`), `?demo=newfactory` the same with a draft part way, `?demo=noagent|agentsignedout` a first visit where Claude Code is not ready and turns up after some seconds, `?demo=setuperror` makes the first draft of a Codebase's setup in words fail, `?demo=noclient|denied|expired|signedout` exercise the GitHub sign-in states, `?demo=norepos` shows an account with no repos, `?demo=cloneerror` makes a clone stop part way with a plain error (the repo list, local clones, folder picker and clone are all simulated; the folder picker is a small list of pretend folders); `?demo=blueprints` adds a second Blueprint (switcher) and a card with conflicting labels, `?demo=folder` keeps a version of the Card's folder after each simulated run (the Earlier versions panel), `?demo=usagelimit` shows the board paused at Claude's usage limit, `?demo=dpaperwork` takes work from a pretend Project's Tasks (the Source panel, the Task filter, a gone and a same-name question on two cards, results on finished ones; token `wrong` is refused), `?demo=updateavailable|updatewaiting|updatefailed` exercise the app's own updates (a newer version out, the install waiting for work to finish, a failed check; the default is up to date), `?demo=codebases` shows one Factory with two Codebases (the Codebase on each card and board tile, changeable in the card's header until its first run; the API fails its Readiness, so only its own Cards wait), `?demo=error` makes every read fail, `?demo=syncerror|syncing|notconnected` exercise the sidebar sync row; the demo also simulates Orchestrator turns and the activity figures). Keep its types in step with the engine's. Every setting is reached from the Settings page (`src/components/settings/`, `#/settings/<section>`); add a new one to a section there, not as a new door.
- Test only through `dispatch` and the engine's documented read accessors (`state`, `card_page`, `timeline`, `morning_review`, ...) with the fakes. See `crates/engine/README.md`.

## Reference: Open Factory

Before planning, ticketing or building other agents and models, Places (sandboxes), scoring or judging, comparing models, or changes to the Blueprint and project file formats, read `docs/research/open-factory-adaptation.md` (how Warp's Open Factory builds each part, what we adopt, change or delete, and what we leave) and `docs/roadmap.md`. Wrap existing agents and carry each step in skills and Project files; do not write an agent loop of our own.

## Design rules

The design system is Northlight, snapshotted once from dpaperwork. Read `docs/design-system.md` and `DESIGN.md` before touching UI. Not synced afterwards; edit the local copies.

- Style with semantic tokens only (`bg-background`, `text-muted-foreground`, `border`, `bg-status-success-muted`, ...). Tokens live in `design-tokens/tokens.css`; the Tailwind preset in `design-tokens/tailwind-preset.ts`.
- No raw colours: no hex, rgb, hsl, and no Tailwind palette classes (`bg-gray-100`, `text-red-500`). No `dark:` overrides; tokens switch with the `.dark` class.
- Use shadcn components from `src/components/ui`. Add new ones in the same style (Radix + cva + `cn`) before hand-rolling markup.
- Icons come from `lucide-react`. No emoji anywhere: UI, code, docs, commits.
- Fonts are Geist (sans) and Geist Mono (small uppercase labels and figures), bundled via `@fontsource-variable`.
- Light and dark are both first-class; check both.

## Sync status and import filter

`BoardState.github.sync_status` (last attempt, last success, result, issues seen, imported, queued writes) is written by every `Sync`, including a 304 and a failure; the shell's 60s loop and the `sync_now` command share one path (`run_sync_pass` in `src-tauri/src/sync.rs`) and emit `sync-status`. The loop sends the ETag; `sync_now` reads every issue and pull request again. Both follow pull requests merged, closed or reopened on GitHub. `github.import_filter` (`inbox` default, `labels`, `all_open`, plus `include_closed`) decides what becomes a card; only inbox mode removes the label on GitHub. Cards captured before a repo is connected have ids at or above `LOCAL_ID_BASE` (shown `L-n`) and are never matched with an issue. UI: `SyncRow.tsx`, `ImportFilterPanel.tsx`, `src/lib/syncStatus.ts`. Details in `crates/engine/README.md`.
