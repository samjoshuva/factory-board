# The two files

## blueprint.toml: the steps work passes through

```toml
version = 2

[blueprints.main]
deliver = "pull request"    # how approved work leaves the board; leave it out to deliver nothing

[[blueprints.main.steps]]
name = "Build"
do = "Build what the card asks for in small tested steps and commit it on this branch."
check = ["The change holds only what the card asked for"]
```

A Card waits in Inbox, goes through the steps in order, stops in Review for the person, and is Done. The board adds these itself, so never write a step for them:

- Checks, after the last step that builds, when `deliver = "pull request"`: the project's own checks, a fresh agent that judges each acceptance criterion, and a fresh agent that reviews the change. Work that falls short goes back to be fixed, up to the retry limit.
- Review, always: the person reads the result and approves it before anything is delivered.

What a step may have:

- `name` and `do`: what it is called and what the agent does there.
- `skills`: names of skills the agent follows.
- `check`: a list of what must be true of the result. A fresh agent judges it, and work that falls short is done again. Only what can be judged by reading the work.
- `approve = true`: the person approves the result before the next step. When the first step has it and a later step builds, that first step writes a plan and builds nothing, so it takes no `check`.
- `when`: do this step only when this holds, in words. Leave it out to always do it.
- `end_when`: end the Card here, delivering nothing, when this holds, such as "the bug cannot be reproduced". Not together with `approve`.
- `provider` and `model`: the agent that does the step (`claude`) and its model, only when the person asks for a particular one. `checker = { model = "..." }` on the Blueprint does the same for its checks.
- `who = "you"`: the person does this step themself and marks it done. It takes only `name`, `do` and `when`.
- `tools`: connected tools the agent may use.

What a Blueprint may have:

- `deliver`: `"pull request"` (Git projects; merged once the person approves, locally when there is no GitHub), `"folder"` (copies the Card's files to a folder the person picks) or `{ commands = ["..."], secrets = ["NAME"] }` (runs these once the person approves; `secrets` names what the person enters later).
- `labels`: a Card with one of these labels takes this Blueprint. With several Blueprints, write `default = "main"` at the top for the Card no label picks.

No other keys exist. There is no way to turn off the guard, let an agent deliver, or skip Review; do not look for one.

## project.toml: the Codebase file (a Git project must have it; a folder without Git rarely needs it)

```toml
[repo]
base_branch = "main"

[repo.merge_method]
main = "squash"             # squash, merge or rebase

[agent]
agent = "claude"
# model = "sonnet"          # only if the person names one; left out, the agent picks its own
# effort = "high"           # low, medium, high, xhigh or max; only if the person asks
allowed_env = ["PATH", "HOME"]   # names of environment variables, never values

[worktree]
setup = ["pnpm install"]    # run once in each Card's copy of the repo

[[services]]                # only if the project's commands need something running, such as a database
name = "postgres"
ready = "pg_isready -h localhost -p 5432"   # succeeds only when it answers
start = "docker start app-postgres || docker run -d --name app-postgres -e POSTGRES_HOST_AUTH_METHOD=trust -p 127.0.0.1:5432:5432 postgres:17"

[[checks]]                  # what "done" means; run in this order, each must exit 0
name = "test"
command = "pnpm run test"

[[proof.screenshot]]        # how to run the app, for work with a screen; the plan names the pages to open
name = "app"
url = "http://localhost:{port}/"         # {port} is a port of the Card's own
serve = "pnpm exec vite --port {port} --strictPort"
ready_url = "http://localhost:{port}/"

[proof.behaviour]           # a new test must fail without the change and pass with it
test = "pnpm exec vitest run {files}"    # {files} is the Card's changed test files
test_paths = ["src/**/*.test.ts"]

[sandbox]                   # work runs directly on this machine; the lists below apply only with a sandbox
# agent = "docker"          # agents write in a Docker sandbox; only when the person asks for it
domains = ["registry.npmjs.org"]
write = ["~/.npm"]
unsandboxed = []            # commands that cannot work in the sandbox, exactly as written above

[gates]                     # changes here always ask the person first
migration_paths = ["db/migrations/**"]
auth_paths = ["src/auth/**"]
outward_allow = []          # hosts an agent may reach without asking

[limits]
concurrency = 1             # Cards worked on at the same time
retries = 2                 # failed tries before a Card stops and asks
# cost_usd_per_card = 5.0

[autopilot]                 # how far it goes without the person
build_ready_issues = false  # build an issue labelled ready-for-agent with no plan to approve
open_pull_request = false   # open the draft pull request once the checks pass
merge_when_proved = false   # merge with no click; true only when the person asks for exactly that

[instructions]
files = ["CLAUDE.md"]       # rules files every agent reads
```

The board runs the project to prove each Card, so work out from the repo how it runs: its dev script, the port flag it takes, and what it needs up first (a compose file, CI `services:`, a database address in an example env file). Write `[[services]]` for what must be up, `[[proof.screenshot]]` if it has a web page, and `[proof.behaviour]` if it has tests. The address in `ready` and `start` must be the one the project's commands use. Leave out any you cannot work out, and say so in the summary. A service `start` runs on the person's machine outside the sandbox, so use only what the repo or its docs already use.

# Skills and instructions

A skill is how one kind of work is done here, step by step, in a file a step names. Write one when the person described *how* they do something, in `.claude/skills/<name>/SKILL.md` (lowercase letters, digits and dashes):

```markdown
---
name: write-release-note
description: Write the release note for a finished change. Use in the Release note step.
---

# Write a release note

1. ...
```

`.claude/orchestrator/<blueprint>.md` is optional: how the Orchestrator should run that Blueprint when the person said something no step can hold, such as what to do first, when to send work back or when to ask them.
