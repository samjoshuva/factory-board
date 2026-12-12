# The workflow owns the phases, end to end

Status: accepted; ADR 0011 replaces the rule below that a Workflow is one line with no conditional branches. Part 1 is built: the fixed phases are gone, a Card's phase is the name of one of its Workflow's phases, and only Inbox and Done are fixed. Parts 2 to 4 are in progress or not built.

The board's phases were fixed in code and a workflow file could only change skills, instructions and a retry limit (ADR 0006). We decided a Workflow controls the whole process: the phases with their names, number and order, what runs in each, where a person approves, how work comes in, how it is delivered and where a failure returns. The Kanban columns come from the Workflow, one Workflow shown at a time with a switcher.

Phases are built from six step types: agent run, checks, approval, deliver, a person's task, and a wait for something from outside. The last two replace the limit of four in ADR 0002, because much work outside software cannot be described without them.

A Workflow is one line of phases. A failure may return to an earlier phase; there are no parallel paths or conditional branches, and different kinds of work get different Workflows picked by label. A Card keeps the version of the Workflow it started with until someone moves it to the new one.

No Workflow can let an agent deliver, turn off the guard, or change the rules without a person's approval.

It is designed against two workflows: software, and an SEO article from brief to published.

A Workflow has to be easy to use: someone who does not write code should be able to make one and change it.

- The app has a visual editor (phases as a list, added, reordered and set with a few fields). It reads and writes the same file, which can still be opened as text and shared.
- A Workflow starts from a Template or is based on another Workflow, changing only what differs.
- The editor shows problems beside the phase concerned, and can run a test Card that delivers nothing.
- Every board keeps two fixed columns, Inbox and Done. Everything between comes from the Workflow; there is no separate Ready queue, only Cards waiting inside a phase.
- A Project is a folder holding its `workflow.toml`. Git and GitHub are optional.
- A Workflow names the access its delivery needs. The secret is entered once, kept in the operating system's keychain, and never written to the file or shown to an agent.

## Running it

- Work arrives from what a person types, from GitHub issues, and on a schedule.
- A wait ends when a person marks it done or a file appears in the Card's folder. Watching outside services comes later.
- One person per computer. Teams share workflow files, not a live board (ADR 0005).
- A written checklist scored by a second agent can stop a Card; a person can override it with a note.
- The first delivery outside software saves the finished piece to a folder. Publishing comes later.

## Build order

Each part is usable on its own. Real tickets are run on today's board before part 1.

1. Custom phases and columns from the file, using the software workflow.
2. The visual editor and Templates.
3. Projects without a repository, with the SEO article workflow.
4. Person's tasks, waits, schedules and delivery that needs a secret.

## Considered options

- Fixed columns with a Workflow's steps inside them: a much smaller change, but the process would still be the board's, not the team's.
- A graph with branches: more expressive, but a shared file stops being something a person can read and trust.
