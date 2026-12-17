# Factory

A local-first board that gets work done the way you do it. You say how you work, Claude Code does the work, and you are asked only where you said you want to be. It handles software (planned, built in isolated git worktrees, proven with before/after screenshots or metrics, opened as a pull request) and work that has nothing to do with code, in any folder. A retro loop feeds lessons back into the rules.

Factory is in beta, for Macs with Apple silicon. [Download it](https://factory.dpaperwork.in/#download), or read [the docs](https://factory.dpaperwork.in/docs).

## Start

1. **Say where the work is.** A folder on this computer, with or without Git, or a GitHub repo. GitHub is optional.
2. **Say how you work**, in your own words: "Anything bigger than a typo gets a short plan I read first. It is done when the tests pass. I look at it before it is merged." Claude Code reads the project and drafts the steps, the checks, the skills and where it stops for you. That is one agent run. The ready-made ones, Software and SEO article, cost nothing.
3. **Read it back** in plain sentences and say what is wrong, until it is right. Nothing is written to your project before you press **Use this**. Then it is a few files in the project: `workflow.toml`, `factory.toml` (Git projects) and `.claude/skills`. They are not committed for you.
4. **Write down the first piece of work.** It goes through those steps.

**How you work** in the sidebar shows the same summary later, with a box to change it in words. The text of `workflow.toml` is there too, and it can be shared and imported. Why it works this way: `docs/adr/0013-setup-is-described-in-words.md`.

The work on Factory itself is charted as a Wayfinder map in this repo's issues (label `wayfinder:map`).

The board's own `factory.toml` has an empty `[worktree] teardown` because this repo has no database: there is no per-card database to drop, so a finished card removes only its worktree. A project with a database sets `setup = ["createdb {db}"]` and `teardown = ["dropdb --if-exists {db}"]` (see `crates/engine/README.md`).

Design lineage: the phase and gate model is borrowed from Mastra Factory (resting / working / terminal phases, human gates, one skill per column). No Mastra code is used.

## Sign in with GitHub

Choosing a GitHub repo first signs the board in to GitHub with OAuth, using the **Device Flow** (RFC 8628): the app shows a one-time code, you type it on GitHub and approve, and the board gets a token. A desktop app cannot keep a client secret, and the Device Flow needs none: only a public Client ID. The board never ships one, so you register your own OAuth App once. If you skip it, connecting still works with your `gh` login exactly as before.

### One-time setup (about two minutes)

1. On GitHub open **Settings > Developer settings > OAuth Apps > New OAuth App** (direct link: https://github.com/settings/developers).
2. Application name: anything, for example `Factory (mine)`. Homepage URL: any URL (for example this repo's). Authorization callback URL: any URL (for example `http://localhost`); the Device Flow does not use it.
3. Tick **Enable Device Flow**, then **Register application**.
4. Copy the **Client ID**. It is public. Do not generate a client secret; none is used.
5. Give the Client ID to the board in one of three ways (first match wins; an empty value counts as not set):
   - the environment variable `FACTORY_BOARD_GITHUB_CLIENT_ID`;
   - a `.env` file at the repo root: copy `.env.example` to `.env` and fill in the value. `pnpm tauri dev` reads it (a real environment variable wins over `.env`). `.env` is git-ignored, never commit it;
   - paste it into Settings, under Project and GitHub, which saves it as an app setting (the Client ID is not a secret).
6. Restart `pnpm tauri dev` if you set it in the environment or `.env`, open **Settings**, then **Project and GitHub**, press **Choose a repo** and **Sign in with GitHub**, press **Open GitHub**, type the code, and approve. The page says `Signed in as @you via OAuth`.

### What the token can do, and where it lives

- Scope: `repo`, which is read and write on your repositories (issues, branches, pull requests, merges). The board asks for nothing else.
- Storage: the macOS Keychain, service `app.factoryboard.desktop`, account `github-oauth`. It is never written to the board file, events, timelines, logs or error messages.
- Expiry: if your OAuth App issues expiring tokens (they last 8 hours), the board keeps the refresh token in the same Keychain entry and renews the token by itself. If GitHub refuses the refresh token, the board signs out and you sign in again. A token saved before this was added has no refresh token, so sign in once more.
- Use: when a token exists, the board passes it as `GH_TOKEN` to the `gh` and `git` commands it runs for you (opening and merging pull requests, issues, sync, pushing a card's branch). The `gh` CLI must still be installed. With no token it falls back to the `gh` login.
- The agent never sees it. The agent's environment is built from a short allow list, `GH_TOKEN`, `GITHUB_TOKEN` and friends are always removed, and its `gh` is pointed at an empty config folder. Tests assert this with an OAuth token present.

### Sign out and revoke

- **Sign out** in Settings, under Project and GitHub, deletes the token from the Keychain. Your `gh` login is untouched and becomes the fallback.
- To revoke it on GitHub as well, open https://github.com/settings/applications, find your OAuth App, and press **Revoke**.

## Which GitHub issues become cards

By default the board imports only issues labelled `inbox` (and removes that label). If your repo does not use it, open the sync popover in the sidebar and choose "Choose which issues to import": issues with labels you pick, or all open issues, optionally including closed ones. Those modes never change anything on GitHub. The sidebar shows when sync last worked and, if it failed, why. Ideas captured before a repo was connected show as `L-1`, `L-2`, ... and are not sent to GitHub.

## Choosing a repo

After signing in there are up to three more steps. Nothing is written to the repo.

1. **Choose a repo.** A searchable list of the repos you can see on GitHub: yours, ones you collaborate on, and your organizations' (up to the 300 most recently pushed; search narrows by name and description). Private repos show a lock. A repo you cannot push to, or an archived one, is listed but cannot be picked, and the row says why: the board pushes branches and opens pull requests as you, so it needs write access.
2. **Find it on this computer.** The board looks for existing copies in `~/Desktop`, `~/Documents`, `~/Developer`, `~/dev`, `~/code`, `~/src`, `~/Projects`, its own `~/factory-board/repos`, and the folders under your home folder, up to three levels deep (skipping hidden folders, `node_modules`, `target` and `Library`; it stops after a few seconds). It only reads each repo's `.git/config` and never follows symlinks. A copy found is pre-selected. **Choose folder...** opens the macOS folder picker for any other folder; the board checks it is a git repo whose `origin` is the repo you picked, and explains in plain words if it is not. There is no typed path.
3. **Clone (optional).** **Clone to ~/factory-board/repos** makes a fresh copy with `gh repo clone`, using your sign-in (the OAuth token goes to the child process environment only, never into a command line, log or error). The destination is `<folder>/<repo name>`; **Change clone folder...** picks another parent. It refuses a destination that already has files in it, shows progress, can be cancelled (the partial folder is removed) or retried, and connects when it finishes.

Then the board connects the repo, syncs its issues and asks how you work, unless the repo already says so. The sidebar shows the repo as `owner/name`; **Change project** starts over.

### Where clones go

`~/factory-board/repos/<name>` unless you pick another folder. The board's card worktrees are separate and live beside the repo, as before.

### Permissions needed

- OAuth scope `repo` (the only scope the board asks for): lists your repos including private ones, clones them, and later pushes and opens pull requests. With only a `gh` login, the same list and clone work if `gh` has access.
- Write (push) access to the repo itself. Read-only repos are shown but not connectable.
- The folder picker is opened by the app, so the window needs no extra permission.

In a plain browser (`pnpm dev`) the whole flow runs on demo data, with a small fake folder list in place of the macOS picker.

## Sandbox for project commands

Setup, checks and proof commands run inside [`sandbox-runtime`](https://github.com/anthropics/sandbox-runtime). Install it once, or no check will run:

```bash
npm install -g @anthropic-ai/sandbox-runtime@0.0.83
```

If the project needs something running, such as a database, say how to start it in its `factory.toml` and the board does so before a build and before proving. `ready` must succeed only when it answers:

```toml
[[services]]
name = "postgres"
ready = "pg_isready -h localhost -p 5432"
start = "docker start app-postgres || docker run -d --name app-postgres -e POSTGRES_HOST_AUTH_METHOD=trust -p 127.0.0.1:5432:5432 postgres:17"
```

What a project's commands may reach is set in `[sandbox]` in its `factory.toml`; see `crates/engine/README.md`.

## Licence

[Apache License 2.0](LICENSE).

## Release a version

Installed apps update themselves from `https://factory.dpaperwork.in/download/latest.json`.

1. Raise `version` in `src-tauri/tauri.conf.json`.
2. Run `NOTES="What changed" scripts/release.sh`. The first run makes the signing key at `~/.tauri/factory-update.key`, asks for its password and writes the public half into `tauri.conf.json`; commit that. Keep the key and password somewhere safe: without them no installed app accepts another update.
3. Publish with `cd site && vercel deploy --prod`.

A copy installed before the updater existed has to be downloaded from the website once. The build covers the Mac architecture you build on.
