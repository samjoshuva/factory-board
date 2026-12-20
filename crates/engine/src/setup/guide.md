# The two files

## blueprint.toml: the phases work passes through

```toml
version = 1
default = "main"            # the Blueprint a Card takes when no label picks another

[blueprints.main]
labels = ["docs"]           # optional: a Card with one of these labels takes this Blueprint
# optional: where a Card enters; the first condition that fits is taken, the last has none
inbox = [ { to = "Build", when = "the change is small and fully spelled out" }, { to = "Plan" } ]

[[blueprints.main.phases]]
name = "Build"
step = "agent"
```

Every phase has a `name` and a `step`. A Card waits in Inbox before the first phase and is Done after the last; never declare those two. The steps and the settings each may have:

- `agent`: Claude does the work. `goal` (what this phase is for), `done_when` (how to tell it is done), `skills` (names of skills), `tools` (connected tools it may use), `wait = true` (the person reads the result and says yes before the Card goes on), `question = { ask = "...", when = "..." }` (ask the person only when this holds; leave `when` out to always ask), `paths`. A first phase that is an agent phase with `wait = true` is the plan phase: it only reads and writes a plan, and no phase may lead back to it.
- `checks`: the board judges the work. At least one of `project_checks = true` (the checks in the Codebase file), `checklist = """- item"""` (a fresh agent scores the work against each line) or `commands = ["..."]`. Also `judge_criteria = true` (a fresh agent judges whether the evidence proves each acceptance criterion), `review = true` (a fresh agent reads the diff; Git projects only), `on_fail = { back_to = "Build", retries = 2 }`. A checks phase never has `wait`. `on_fail` may not name the plan phase.
- `approval`: the person decides. `prompt` (what to look at), `changes = "Build"` (where it goes when they ask for changes).
- `task`: the person does something themself and marks it done. `prompt` says what.
- `wait`: waits for something from outside. `prompt` says what; `file = "name"` ends the wait when that file appears in the Card's folder.
- `deliver`: the work leaves the board. Exactly one of `pull_request = true` (Git projects; it opens and merges a pull request, or merges locally when there is no GitHub), `save_to_folder = true` (copies the Card's files to a folder the person picks) or `commands = ["..."]` with `secrets = ["NAME"]` for names of secrets the person enters later. A deliver phase must be last and the phase right before it must be an `approval`.

`paths = [ { to = "Phase or Done", when = "..." }, { to = "..." } ]` on an agent, checks, task or wait phase chooses where a Card goes next; only the last may have no `when`. Leave it out to go to the next phase. Every route to a deliver phase must pass an approval after the last agent phase.

No other keys exist. There is no way to turn off the guard, let an agent deliver, or skip the person before a delivery; do not look for one.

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

[sandbox]                   # commands write only the Card's folder and reach only localhost, plus:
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

A skill is how one kind of work is done here, step by step, in a file an agent phase names. Write one when the person described *how* they do something, in `.claude/skills/<name>/SKILL.md` (lowercase letters, digits and dashes):

```markdown
---
name: write-release-note
description: Write the release note for a finished change. Use when a card is in Release note.
---

# Write a release note

1. ...
```

`.claude/orchestrator/<blueprint>.md` is optional: how the Orchestrator should run that Blueprint when the person said something no phase can hold, such as what to do first, when to send work back or when to ask them.
