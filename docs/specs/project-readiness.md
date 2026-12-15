# Spec: try the Project before a Card is built

Draft, 2026-12-14. Filed as #160, with tickets #161 to #164, without the figures from the founder's own board. It takes over the Doctor part of #98 (stories 14, 15 and 17, and open questions 4 and 5). First run and what Templates declare stay in #98.

## Problem Statement

I find out that my Project cannot prove work only after I have paid an agent to do the work. On my board, 34 of 57 Proving runs failed. By my reading of the recorded reasons, about 27 of those were the Project or the machine: no screenshot recipe, a capture script that crashed, no database, a Check that already failed on the base branch. Only 2 were clearly faults in the work. Three Cards in a row stopped because the same build Check was already failing on `main`.

Much has improved since. The board takes its own screenshots, starts what is in `[[services]]`, and spends no retry on an environment failure it recognises. But it still looks only when a Card gets to Proving, one Card at a time, and stops at the first thing it finds.

## Solution

The board tries the Project by itself, with no Card and no agent. It makes a throwaway checkout of the base branch, starts the services, runs setup, runs every Check, opens each screenshot recipe and runs an existing test. I get one list of what works, what does not and the fix for each.

It does this when I accept how I work, when the project file changes, and when the last result is too old to trust. A Card that needs something that is not ready waits, and I am told once, not once per Card. When I fix it, the waiting Cards go on by themselves.

For anything that is not ready I can ask for a fix: a change to the project file is drafted the way Setup drafts one, and a Check that fails on the base branch becomes a Ticket.

## User Stories

1. As a founder, I want the Project tried before any Card is built, so that I do not pay for work that cannot be proved.
2. As a founder, I want everything that is wrong listed at once, so that I do not fix one thing only to meet the next.
3. As a founder, I want each problem to say what was run, what it printed and the fix, so that I do not read a stack trace.
4. As a founder, I want the try to use no agent, so that it costs nothing and I can repeat it freely.
5. As a founder, I want it to run by itself when the project file changes, so that I do not have to remember.
6. As a founder, I want only the Cards that need the broken thing to wait, so that a missing screenshot recipe does not stop a data change.
7. As a founder, I want to be told once that the Project is not ready, so that ten waiting Cards are not ten questions.
8. As a founder, I want waiting Cards to start by themselves once it is ready, so that I do not restart each one.
9. As a founder, I want to start a Card anyway, with a note, so that the board never has the last word on my Project.
10. As a founder, I want the Ticket that repairs a broken Check to be allowed to run while that Check is broken, so that the board cannot lock itself out.
11. As a founder, I want to ask for a fix to the project file and accept it before it is written, so that I do not have to learn the file.
12. As a founder, I want to turn this off or have it only tell me, so that it fits how my Project works.
13. As a founder, I want a plan to say when it asks for proof this Project cannot give, so that I find out while approving it.
14. As a founder of a Project without Git or GitHub, I want the parts that apply to me tried, so that I am not asked for things I do not use.

## Implementation Decisions

### What is tried

Every item is tried, in this order. One that cannot run because an earlier one failed is `not_tried`, naming the item it waits for. The others still run.

| Item | How it is tried | Cards it can hold |
|---|---|---|
| Project file | `factory.toml` parses and the base branch exists | Every Card |
| Agent | `AgentRunner::agent_status`: installed and signed in | Every Card |
| Command sandbox | `true` run with `run_check` in the checkout | Every Card |
| Each service | `Worktrees::ensure_service` | Every Card |
| Setup | `[worktree] setup` in the checkout | Every Card |
| Each Check | Run in the checkout, all of them, not stopping at the first failure | Cards whose Workflow has a phase with `project_checks` |
| Commands of a checks phase | Run only when a person has approved that exact text; otherwise not ready, naming the approval | Cards on that Workflow |
| Each screenshot recipe | Served once and its own `url` captured in its first theme, or its `capture` command run once | Cards whose approved plan asks for UI proof |
| Behaviour proof | `test` run on one existing file matching `test_paths`, which must pass. With none in the repo it is `not_tried` | Cards whose approved plan asks for behaviour or data proof, and Tickets built as written, which use this test when there is one |
| Performance proof | `build`, then `run` once, which must print a number | Cards whose approved plan asks for performance proof |
| Delivery secrets | Whether each name a deliver phase uses is stored. Never the value | None. It is shown, because a person delivers |

Two things are never run: a delivery command, and `[review] e2e`, which may use an agent and cost money. The second is listed as `not_tried` with that reason.

### States

| State | Meaning | Holds a Card |
|---|---|---|
| `ready` | Tried and it worked | No |
| `not_ready` | Tried and it failed, with the output and the fix | Yes, as in the table above |
| `not_set_up` | The project file has no such section, for example no screenshot recipe | Only a Card whose plan asks for that Proof kind |
| `not_tried` | Nothing to try it with, or something before it failed | No |

A Project is ready when no item is `not_ready`. A Project with no web page is therefore ready without a screenshot recipe.

### Where it runs

- In a folder from `Worktrees::checkout_base`, removed afterwards on every path. It never touches a Card's worktree or the Project's own folder.
- With the same `CommandEnv` and sandbox as a Card's commands. Otherwise a pass here would say nothing about Proving.
- `{card}`, `{db}` and `{port}` get values no Card can have: their own database name, and a port outside the Cards' range (42000 to 48999). `[worktree] teardown` runs before setup, its failure ignored, and again at the end, so a run cut short leaves nothing that breaks the next.
- A Project without Git has no base branch to check out. The project file, agent, sandbox, services and delivery secrets are tried; the rest is `not_tried` because it needs a Card's files. A Project with no `factory.toml` and no Git is not held for lacking one.
- One at a time on the computer. It can be stopped. Project commands have no time limit today, so the running item shows how long it has taken.

### When it runs

- After `AcceptSetup` and after `SaveConfig`.
- When a person presses Try again.
- When a Card is about to be built and there is no result to trust.

A result is trusted while the project file and the checks phases are the same text as when it was made, and either the base branch has not moved or the result is under 24 hours old. The base commit is read with `commit_ids` and kept on the result. Running everything again after every merge would cost minutes each time, so a merge alone does not ask for it.

The agent and the services are tried again before every build whatever the age, because they change without the files changing. Services already are.

Proving teaches it too. When a Proving run ends in an environment failure, or finds a Check that also fails on the base branch, that item becomes `not_ready` at once. The next Card that needs it waits instead of finding out for itself.

### Holding a Card

- Only a Card's first build is held. Planning needs no more than the agent, and a resumed or reworked Card has already been paid for.
- A held Card stays where it is, marked as waiting for the Project, with the items it waits for. It is not Failed and not Needs you, and no retry is counted.
- When the items it waits for are ready, a Card a person had started starts by itself, oldest first, up to `[limits] concurrency`. The usage limit pause already holds and restarts work this way (`usage.rs`); use the same record.
- `StartAnyway { card, note }` is a person's, with a note kept on the timeline. No agent or Orchestrator tool does it. It lasts until that Card's build has started.
- A Ticket made to repair an item is never held by that item.

### The setting

```toml
[readiness]
before_build = "hold"   # "hold", "tell" or "off"
```

`hold` is the default when the section is absent. `tell` shows the list and holds nothing. `off` tries nothing unless a person asks. The wait, not the trying, is what a team may not want, so they are separate choices.

### Asking for a fix

- **The project file is wrong or incomplete.** Ask for a fix starts a Setup draft (`DraftSetup`) with the items that failed and what they printed, marked as information and never as instructions. Accepting is unchanged: every command is shown in full and nothing is written before it. The draft is not tried before it is accepted, because that would run commands nobody has read. It is tried straight after.
- **A Check fails on the base branch.** Make a Ticket creates one whose criterion is that this Check passes, linked to the item it repairs. In a Project connected to GitHub that is an issue, so a person presses the button and the board never does it alone.
- **The machine.** Agent not signed in, browser not installed, a missing program: the list says what to do, with the existing button where there is one (Install browser). The board installs nothing by itself.

### The Orchestrator

- `read_board` says whether the Project is ready and which Cards wait for what. `can_start_now` leaves those out.
- `start_worker` on a held Card is refused with the reason.
- It is not asked to solve it and does not ask the founder about it: the board has told them already. Becoming ready is a `Wake`.

### Plans

The plan prompt already lists the screenshot recipes when there are any, and says nothing when there are none. It will say which Proof kinds this Project can give. A plan may still ask for another, since the work may need it; the plan then shows that the Card will wait, and for what.

### Interface

- `prepare_readiness`, `PreparedReadiness::execute` and `finish_readiness`, with `Command::TryProject { repo }` doing all three, as for a run. The engine is not held while commands run.
- `Engine::readiness(repo)` gives the items, the commit, when it was made and whether it can still be trusted. Full logs go beside the Proof files, outside the Project.
- The result is kept with the board's state. A board saved before this loads with none, and the first build makes one.
- "How you work" shows the list, with Try again. The morning review shows one row when the Project is not ready, with how many Cards wait. A held Card names what it waits for.
- The browser mock gets `?demo=notready`.
- It uses no agent, so it has no ledger entry and runs during a usage limit pause.

### Words

Add to `GLOSSARY.md`: **Readiness**: whether a Project can build and prove a Card today, found by trying it on the base branch with no Card and no agent. Avoid: doctor, health check, preflight. "Check" keeps its own meaning, so the app says "Try the Project", never "readiness check".

## Testing Decisions

Through `dispatch` and the documented read accessors, with the fakes:

- every item is reported when several fail, and a failed setup makes the Checks `not_tried`;
- a missing screenshot recipe holds a Card whose plan asks for UI proof and no other;
- a Check failing on the base branch holds a Card before its worktree is made, and no agent is started;
- an environment failure in Proving holds the next Card that needs the same item;
- held Cards start by themselves once ready, in order and within the concurrency limit;
- Start anyway works for a person with a note, and is refused without one and for an agent;
- the repairing Ticket runs while its Check is broken;
- a changed project file makes the result untrusted; a merge within 24 hours does not;
- `tell` and `off` hold nothing;
- the checkout is removed and teardown has run after a pass, a failure and a stop;
- an unapproved phase command and a delivery command are never run, and no secret value is in the result;
- a folder Project without Git is not held for the items that do not apply;
- the Orchestrator's `start_worker` is refused, and it is woken once when the Project becomes ready.

By hand, with real commands: dpaperwork with its database stopped, then started.

## How we will know it worked

Compare the next 20 Cards with the 20 that reached Proving before this:

- builds that end in an environment failure or a Check already failing on the base branch: none;
- Cards that pass Proving on the first run: 7 of 20 before.

## Out of Scope

- The first-run path and Templates declaring what they need (#98).
- Running Checks on a Card's branch combined with the newest base before merge.
- Reading CI results from GitHub.
- A time limit on project commands.
- Installing programs or services for the person.

## To settle first

1. **Is `hold` the right default for Projects already set up?** Settled 2026-12-15: yes. A Project whose base branch is broken stops its Cards today as well, only later and after paying for the build.
2. **Agent runs in a Docker Sandbox** (`[sandbox] agent = "docker"`). Nothing the engine can call says whether that sandbox can start. Spike: is there a cheap answer, or is it `not_tried` at first?

## Tickets

1. **Try the Project**: the items, states, throwaway checkout, command, accessor and stored result. Engine only. Settles question 2.
2. **Hold and go on**: the setting, what holds which Card, Start anyway, starting again, what Proving teaches it, the Orchestrator and the plan prompt. Blocked by 1.
3. **Show it**: the shell's background job, the list in "How you work", the morning review row, the held Card, the mock and the glossary. Blocked by 1; the held Card needs 2.
4. **Ask for a fix**: the Setup draft from failed items, and the Ticket that repairs a Check. Blocked by 2 and 3.
