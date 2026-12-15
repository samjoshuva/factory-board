# Rust desktop stack for the factory board (ticket #11)

Researched 2026-12-09 from primary sources only (official docs, repo READMEs, GitHub releases API). Release dates below are the latest non-prerelease I saw on that date.

## Question

Tauri (web UI in a Rust shell) or a native Rust UI (egui, iced, Slint, GPUI) for a local-first macOS kanban board that renders markdown, diffs and before/after screenshots, streams logs from several `claude` CLI child processes, keeps state in SQLite, talks to GitHub, stores secrets in the keychain, ships as a signed macOS app, is reusable across projects, and is maintainable by one non-Rust-expert founder.

## Recommendation

**Tauri v2 with a TypeScript web UI. Keep the Rust side thin.**

- Rust owns only what the browser cannot: spawning and supervising `claude` processes, SQLite, keychain, GitHub calls, file access.
- The UI (board, markdown, diffs, screenshots, log view) is ordinary web code. Markdown, diff and image rendering are solved problems on the web. None of the native Rust toolkits ships a diff view, and markdown support there is uneven (see table).
- A founder who already works in TypeScript (the dpaperwork stack) spends most of the time in familiar code. Rust is a small, stable backend of commands and a process supervisor.
- Reuse for other projects: the Rust core can be a separate crate with no UI dependency, and the web UI is a normal package.

Runner-up: **GPUI (via gpui-component)** if the goal were an editor-grade native feel, but it is pre-1.0 with breaking changes between versions, so it is the wrong risk for a non-Rust-expert maintainer.

## Options compared

| | Tauri v2 | egui | iced | Slint | GPUI |
|---|---|---|---|---|---|
| Latest release seen | tauri-v2.13.0, 2026-11-28 | 0.38.0, 2026-12-01 | 0.14.0, 2025-12-07 | v1.19.1, 2026-11-24 | Zed v1.31.0, 2026-12-02 (gpui crate itself is pre-1.0) |
| Maturity signal | v2 stable line, 113k stars, daily commits | 0.x, 32k stars, active | README: "currently experimental software"; no release in the year before today | 1.x, 24k stars, active | README: "still pre-1.0. There will often be breaking changes between versions" |
| UI language | Web (HTML/CSS/JS) on WKWebView | Rust, immediate mode | Rust, Elm-style | Rust/JS plus `.slint` DSL | Rust |
| Markdown | Any web library | Separate community crate (`egui_commonmark`, not verified here) | `markdown` widget exists in the iced repo (`widget/src/markdown.rs`) | Not found in README | gpui-component README lists native Markdown and HTML rendering, code editor with tree-sitter highlighting (gpui-component v0.13.0, 2026-12-07) |
| Diff view | Any web diff library | Build yourself | Build yourself | Build yourself | Build yourself (editor component helps) |
| Images | Native `<img>` | Needs image loaders | `image` widget | Built in | Supported |
| Licence | Apache-2.0/MIT | MIT/Apache-2.0 | MIT | Royalty-free licence for proprietary desktop apps, GPLv3, or commercial | Apache-2.0 (gpui) |
| One-person maintainability | High if you know TS | Medium; every UI widget is Rust | Medium-low; experimental | Medium; extra DSL | Low; pre-1.0 churn |

### Tauri v2

- Renders with the system webview: WKWebView on macOS, via `tao` (windowing) and WRY (webview). No localhost server; it uses a native webview protocol. Source: https://github.com/tauri-apps/tauri (README).
- Child processes: the docs describe the shell plugin sidecar API, where Rust calls `app.shell().sidecar(..).spawn()`, gets an event receiver and child handle, reads stdout in an async task, forwards with `app.emit`, and writes stdin with `child.write`. Capabilities must grant `shell:allow-spawn` / `shell:allow-execute` for JS callers. The page does not say whether plain `std::process` / `tokio::process` is supported, so I did not verify it from docs; it is ordinary Rust inside a Tauri command, but treat it as an assumption and prototype it. Source: https://v2.tauri.app/develop/sidecar/
- Signing and notarization: Developer ID Application certificate (paid Apple Developer account, $99/year, Account Holder creates it). Set `bundle > macOS > signingIdentity` or `APPLE_SIGNING_IDENTITY`; CI uses `APPLE_CERTIFICATE`, `APPLE_CERTIFICATE_PASSWORD`; notarize via App Store Connect API key (`APPLE_API_ISSUER`, `APPLE_API_KEY`, `APPLE_API_KEY_PATH`) or Apple ID (`APPLE_ID`, `APPLE_PASSWORD`, `APPLE_TEAM_ID`). The page does not cover entitlements (relevant for hardened runtime; check separately). Source: https://v2.tauri.app/distribute/sign/macos/
- Auto-update (optional): updater plugin requires signed artifacts with a Tauri-generated key pair; losing the private key means you cannot update existing installs. Source: https://v2.tauri.app/plugin/updater/
- Cost: two languages and a webview whose version is the OS's, not yours.

### egui / eframe

- "Simple, fast, highly portable immediate mode GUI"; eframe targets web and desktop; accessibility via AccessKit. Good for tools and debug UIs; rich text documents (markdown, diffs) are not its strength. Source: https://github.com/emilk/egui (README).

### iced

- Elm-style, batteries-included widgets including text inputs, scrollables, and a markdown widget in-repo. README states it is experimental software. Source: https://github.com/iced-rs/iced (README); widget list at https://github.com/iced-rs/iced/tree/master/widget/src

### Slint

- Triple licensing: royalty-free licence for proprietary desktop/mobile/web apps, GPLv3, or commercial. Actively released. The royalty-free licence has its own terms; read https://slint.dev/pricing and `LICENSES/LicenseRef-Slint-Royalty-free-2.0.md` before depending on it. Source: https://github.com/slint-ui/slint (README).

### GPUI

- GPU-accelerated hybrid immediate/retained UI from the Zed team, "pre-1.0 ... often breaking changes", needs latest stable Rust. Source: https://github.com/zed-industries/zed/blob/main/crates/gpui/README.md
- `gpui-component` adds virtual lists, a 200K-line code editor with tree-sitter highlighting, native Markdown/HTML rendering. Source: https://github.com/longbridge/gpui-component (README, release v0.13.0, 2026-12-07).

## Backend pieces (same for any option)

- **`claude` CLI streaming**: `claude -p ... --output-format stream-json --verbose --include-partial-messages` emits newline-delimited JSON, one event per line; a `result` message is identified by `type`; `system/init` carries session metadata; `session_id` supports `--resume`; SIGINT ends a turn cleanly while SIGTERM exits 143 with no result recorded; `--bare` skips hooks/CLAUDE.md/keychain discovery and needs `ANTHROPIC_API_KEY`. One supervised child per card, read stdout line by line, store each event as a row, push to the UI. Source: https://code.claude.com/docs/en/headless
- **SQLite**: `rusqlite` v0.43.0 (2026-11-15), synchronous and simple, which suits a single-user local app. `sqlx` (latest tag I saw v0.9.1) adds async and compile-time-checked queries but more setup. Prefer rusqlite for a non-expert. Sources: https://github.com/rusqlite/rusqlite, https://github.com/launchbadge/sqlx
- **GitHub**: `octocrab` v0.55.4 (2026-12-08) is the typed API client; the alternative is shelling out to `gh`, which reuses the user's existing auth and needs no token handling. Suggest `gh` first (least code, no secret to store), octocrab if you need webhooks-free polling at volume. Source: https://github.com/XAMPPRocky/octocrab
- **Keychain**: `keyring` crate v4.2.0 (2026-08-29) wraps the macOS native secure store; the crate now splits API (`keyring-core`) from per-platform stores, and its README says apps that want full control should depend on `keyring-core` plus a chosen store. Source: https://github.com/open-source-cooperative/keyring-rs (README).

## Risks and open items

1. Prototype `tokio::process` supervising 3 to 5 concurrent `claude` children inside a Tauri command and streaming through `app.emit` or a Tauri channel before committing (not verified from docs).
2. Confirm hardened-runtime entitlements for an app that spawns child processes and reads the keychain (Tauri's signing page omits entitlements).
3. WKWebView is the only macOS renderer; test large log streams (virtualise the log list) and diff rendering on big files.
4. Slint's royalty-free licence terms and the egui markdown crate were not verified in depth.
5. `claude` CLI flags change between versions; pin a minimum version and read `system/init` capabilities.
