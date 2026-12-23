---
title: Project settings
description: Your tests, limits, proof and permissions, kept in the Codebase file (project.toml).
group: Make it yours
---
Open **Codebase file** to fill in a form, or edit the text. Both change the same file, `project.toml`, in your project.

> [!IMPORTANT]
> Never put passwords, keys or the address of a live database in this file.

## Checks

Commands that must pass before work reaches you. They run in order.

```toml
[[checks]]
name = "Tests"
command = "npm test"
```

## Setting up each copy

Each card works in a fresh copy of your project. `setup` prepares it and `teardown` cleans up. Factory removes a card's copy once its work is merged, on the board or on GitHub. A copy with changes that were never committed is kept, and the card says where it is.

```toml
[worktree]
setup = ["npm install", "createdb {db}"]
teardown = ["dropdb --if-exists {db}"]
```

`{db}` becomes a database name that belongs to that card alone. `{port}` gives the card a port of its own.

## Things that must be running

Name a database or other service your project needs. Factory tests whether it is up, and starts it if not.

```toml
[[services]]
name = "Postgres"
ready = "pg_isready -h localhost"
start = "brew services start postgresql"
```

## Limits

```toml
[limits]
concurrency = 2
retries = 2
command_minutes = 30
cost_usd_per_card = 5
max_turns_per_card = 200
```

| Setting | In the form | If you leave it out |
| --- | --- | --- |
| `concurrency` | Cards at once | 1 |
| `retries` | Retries | 2 |
| `command_minutes` | Command time limit | 30 |
| `cost_usd_per_card` | Cost per card | No limit |
| `max_turns_per_card` | Agent turns per card | 200 |

A command that runs longer than `command_minutes` is stopped, along with everything it started. This covers setup, checks, proof, delivery and teardown. A check or proof that timed out counts as neither passed nor failed: no retry is used, and the card waits for you.

## Branch and merging

```toml
[repo]
base_branch = "main"

[repo.merge_method]
main = "squash"
```

The merge method can be `squash`, `merge` or `rebase`.

## Proof

For screenshots, say how to start your app and which page to open:

```toml
[[proof.screenshot]]
name = "Home"
serve = "npm run dev -- --port {port}"
ready_url = "http://localhost:{port}/"
url = "http://localhost:{port}/"
```

The picture is phone sized unless you set `viewport`, such as `"1440x900"`.

For behaviour, say how to run one test and where your tests live:

```toml
[proof.behaviour]
test = "npm test -- {files}"
test_paths = ["**/*.test.ts"]
```

For performance, `run` must print one number as its last line:

```toml
[proof.performance]
build = "npm run build"
run = "node scripts/measure.mjs"
warmup = 1
runs = 5
```

## Files that need approval

```toml
[gates]
migration_paths = ["db/migrations/**"]
auth_paths = ["src/auth/**"]
outward_allow = ["registry.npmjs.org"]
```

A change to the first two must be approved by you before it is merged. `outward_allow` lists sites an agent may reach without asking.

## Where work runs

Work runs directly on your computer. Agents and your checks have the same access you do, so code an agent wrote can read your files when it is tested. To keep agents apart from the rest of your computer, open **Settings**, then **Codebase file**, and choose a sandbox under **Where work runs**.

| Choice | What it means |
| --- | --- |
| On this computer | The default. Nothing to set up |
| In a Docker sandbox | The agent writes in a small virtual machine with its own copy of the project |
| E2B, Daytona | Coming soon |

### Use Docker

Your project must be in Git.

1. Install [Docker Sandboxes](https://docs.docker.com/ai/sandboxes/), then run `sbx login`.
2. Run `sbx policy init balanced` to set what sandboxes may reach.
3. Run `sbx run claude` once, type `/login`, and sign in to Claude.
4. Install the sandbox your checks run in: `npm install -g @anthropic-ai/sandbox-runtime@0.0.83`.
5. Choose **In a Docker sandbox** and save. In the file, that is:

```toml
[sandbox]
agent = "docker"
domains = ["registry.npmjs.org"]
write = ["~/.npm"]
```

The agent works on Linux inside the sandbox, so it cannot build a project that needs a Mac. Your checks still run on your computer. With Docker chosen, they can write only to the card's folder and reach only this computer, plus the `domains` and `write` you list. `unsandboxed` lists commands that cannot work that way, such as ones that use Docker. These lists do nothing when work runs on this computer.

If the sandbox cannot start, the work does not start either, and the card says why.

## Rules files

Files every agent should read first.

```toml
[instructions]
files = ["CLAUDE.md"]
```

## The Orchestrator

These are off unless you turn them on. See [Let it go further](/docs/orchestrator#let-it-go-further).

```toml
[autopilot]
build_ready_issues = true
ready_label = "ready-for-agent"
open_pull_request = true
routine_by_rules = true
merge_when_proved = true
```

`merge_when_proved` lets Factory merge by itself. See [Let Factory merge](/docs/review#let-factory-merge).

`routine_by_rules` makes the routine moves the board's own rules, so the Orchestrator costs nothing for them: a Worker that finished is checked, a failed Checks run sends the Worker back with the failure, and a Card that may start does when a slot is free. The Orchestrator is woken only for what needs judgement: a plan to draft, a path to choose, a question, your words. The Orchestrator must be on.

The judge, the checklist scorer and the reviewer read and answer, so they run on a small model by default (`haiku`, low effort), with no skills loaded. Set them with a `[review]` table:

```toml
[review]
model = "sonnet"   # default haiku
effort = "high"    # default low
max_reviews = 2    # times the reviewer may look at one card; default 2
```

After `max_reviews` the card is proved without the reviewer, and it says so; you still review it at the gate. The end-to-end suite (`e2e`) still runs every time. If the reviewer's last look did not pass, the card does not pass without it: it waits for you. Read the findings, then press **Send to review anyway** to decide yourself.

`ready_label` is the label that marks an issue or Task ready to build as written. Leave it out to use `ready-for-agent`. Case does not matter.
