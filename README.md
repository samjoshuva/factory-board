# Factory

A local-first board that gets work done the way you do it. You say how you work, Claude Code does the work, and you are asked only where you said you want to be. It handles software (planned, built in isolated git worktrees, proven with before/after screenshots or metrics, opened as a pull request) and work that has nothing to do with code, in any folder. When the same mistake happens twice, a retro proposes one change that stops it, for you to approve.

Factory is in beta, for Macs with Apple silicon. [Download it](https://factory.dpaperwork.in/#download), or read [the docs](https://factory.dpaperwork.in/docs).

## Start

1. **Say where the work is.** A folder on this computer, with or without Git, or a GitHub repo. GitHub is optional.
2. **Say how you work**, in your own words: "Anything bigger than a typo gets a short plan I read first. It is done when the tests pass. I look at it before it is merged." Claude Code reads the project and drafts the steps, the checks, the skills and where it stops for you. That is one agent run. The ready-made one, Software, costs nothing.
3. **Read it back** in plain sentences and say what is wrong, until it is right. Nothing is written to your project before you press **Use this**. Then it is a few files in the project: `blueprint.toml`, `project.toml` (the Codebase file; Git projects) and `.claude/skills`. They are not committed for you.
4. **Write down the first piece of work.** It goes through those steps.

**Blueprint** in the sidebar shows the same summary later, with a box to change it in words. The text of `blueprint.toml` is there too. Why it works this way: `docs/adr/0013-setup-is-described-in-words.md`.

The work on Factory itself is charted as a Wayfinder map in this repo's issues (label `wayfinder:map`).

The board's own `factory.toml` (a Codebase file under its old name) has an empty `[worktree] teardown` because this repo has no database: there is no per-card database to drop, so a finished card removes only its worktree. A project with a database sets `setup = ["createdb {db}"]` and `teardown = ["dropdb --if-exists {db}"]` (see `crates/engine/README.md`).

Design lineage: the phase and gate model is borrowed from Mastra Factory (resting / working / terminal phases, human gates, one skill per column). No Mastra code is used.

## Sign in to GitHub

Factory uses the [GitHub CLI](https://cli.github.com)'s login and holds no token of its own. Install it, run `gh auth login` in a terminal, and let it sign in Git too, because pushes use Git's own credentials. The agent never sees the login: its environment is built from a short allow list, `GH_TOKEN` and `GITHUB_TOKEN` are always removed, and its `gh` is pointed at an empty config folder.

Versions up to 0.1.0-beta.15 could also sign in with a GitHub OAuth App of your own. Later versions delete the token those saved. To revoke it on GitHub as well, open https://github.com/settings/applications.

## Which GitHub issues become cards

By default the board imports only issues labelled `inbox` (and removes that label). If your repo does not use it, open the sync popover in the sidebar and choose "Choose which issues to import": issues with labels you pick, or all open issues, optionally including closed ones. Those modes never change anything on GitHub. The sidebar shows when sync last worked and, if it failed, why. Ideas captured before a repo was connected show as `L-1`, `L-2`, ... and are not sent to GitHub.

## Choosing a repo

After signing in there are up to three more steps. Nothing is written to the repo.

1. **Choose a repo.** A searchable list of the repos you can see on GitHub: yours, ones you collaborate on, and your organizations' (up to the 300 most recently pushed; search narrows by name and description). Private repos show a lock. A repo you cannot push to, or an archived one, is listed but cannot be picked, and the row says why: the board pushes branches and opens pull requests as you, so it needs write access.
2. **Find it on this computer.** The board looks for existing copies in `~/Desktop`, `~/Documents`, `~/Developer`, `~/dev`, `~/code`, `~/src`, `~/Projects`, its own `~/factory-board/repos`, and the folders under your home folder, up to three levels deep (skipping hidden folders, `node_modules`, `target` and `Library`; it stops after a few seconds). It only reads each repo's `.git/config` and never follows symlinks. A copy found is pre-selected. **Choose folder...** opens the macOS folder picker for any other folder; the board checks it is a git repo whose `origin` is the repo you picked, and explains in plain words if it is not. There is no typed path.
3. **Clone (optional).** **Clone to ~/factory-board/repos** makes a fresh copy with `gh repo clone`, using your sign-in. The destination is `<folder>/<repo name>`; **Change clone folder...** picks another parent. It refuses a destination that already has files in it, shows progress, can be cancelled (the partial folder is removed) or retried, and connects when it finishes.

Then the board connects the repo, syncs its issues and asks how you work, unless the repo already says so. The sidebar shows the repo as `owner/name`; **Change project** starts over.

### Where clones go

`~/factory-board/repos/<name>` unless you pick another folder. The board's card worktrees are separate and live beside the repo, as before.

### Permissions needed

- A `gh` login that can reach the repo: it lists your repos including private ones, clones them, and later pushes and opens pull requests.
- Write (push) access to the repo itself. Read-only repos are shown but not connectable.
- The folder picker is opened by the app, so the window needs no extra permission.

In a plain browser (`pnpm dev`) the whole flow runs on demo data, with a small fake folder list in place of the macOS picker.

## Building on Linux (in progress)

Ubuntu support is being built (`docs/specs/windows-linux.md`). From the next release on, each release has a `.deb`. Building from source needs:

```bash
sudo apt-get install libwebkit2gtk-4.1-dev libayatana-appindicator3-dev librsvg2-dev libdbus-1-dev build-essential pkg-config
```

### Trying it on Ubuntu 24.04

This is an early build from a pull request: it does not update itself, and nobody has used it on an Ubuntu desktop yet. Please report what breaks.

1. Under the repository's Actions tab, open the latest successful CI run (CI runs on pull requests), download `factory-ubuntu-deb`, unzip it and install it (x86_64 only):

```bash
sudo apt install ./Factory_*.deb
```

2. Install [Claude Code](https://claude.com/claude-code) and sign in. Install `gh` too if you use GitHub.

Known unknown: the screenshot browser may not start.

## Where work runs

Agents and the project's commands run directly on this computer, with your own access. A Codebase can choose a Docker sandbox for its agents under Settings, Codebase file, **Where work runs**; the steps are in `docs/guide/project-settings.md`. E2B and Daytona are coming soon. The decision is [ADR 0022](docs/adr/0022-work-runs-on-this-machine-by-default.md).

If the project needs something running, such as a database, say how to start it in its Codebase file (`project.toml`) and the board does so before a build and before proving. `ready` must succeed only when it answers:

```toml
[[services]]
name = "postgres"
ready = "pg_isready -h localhost -p 5432"
start = "docker start app-postgres || docker run -d --name app-postgres -e POSTGRES_HOST_AUTH_METHOD=trust -p 127.0.0.1:5432:5432 postgres:17"
```

What commands may reach once a sandbox is chosen is set in `[sandbox]` in the Codebase file (`project.toml`); see `crates/engine/README.md`.

## Licence

[Apache License 2.0](LICENSE).

## Release a version

See [docs/releasing.md](docs/releasing.md): one tag, built and signed by CI, published as a GitHub release that installed apps update from.
