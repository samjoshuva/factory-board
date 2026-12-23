---
title: Approve a plan
description: Read a short plan before any work starts, then approve it or send it back.
group: Daily work
nav: Plan
---
A plan is a short list of steps and how each result will be proved. The planning agent can read your project but cannot change it.

## Which Codebase

When a Factory has several Codebases (the API and the UI, say), each card is built in exactly one of them. It shows on the card in the board and in the card's header.

The plan chooses it. The planning agent reads what each Codebase owns and the plan shows the one it picked under **Built in**, with its reason. You see it before you approve, and you can pick another one there; your pick is kept. Approving the plan sets the card's Codebase. If the agent cannot tell, it does not guess: it asks you a Question, the plan says it could not tell, and **Approve plan** waits until you pick a Codebase on the plan or answer the Question with a Codebase's name. A Factory with one Codebase skips all of this.

Until the first run starts you can also pick another one from the **Codebase** field; after that it is fixed, so make a new card for work in the other Codebase. The worktree, the Checks, the Services and the Proof all come from that Codebase's file, and the agent can write only inside it.

If one Codebase cannot be built (a Check fails on its base branch), only its cards wait. The others go on. [Try the Project](/docs/how-you-work) once for each Codebase.

## Get a plan

Open a card in Plan and press **Draft a plan**. You can also ask the [Orchestrator](/docs/orchestrator) to.

## Decide

| Press | What happens |
| --- | --- |
| **Approve plan** | The build starts. If too many cards are running, it waits its turn and starts by itself |
| **Deny with a note** | The agent plans again, and reads your note |

If the request leaves something open, the plan asks you a question first. Your answer goes into the plan and the build.

## When the work is too big

The plan may suggest splitting the card into smaller tickets. Press **Create these tickets** to accept. The original card becomes the parent and shows their progress. This needs a connected GitHub repo.

When the work needs more than one Codebase, the plan splits it into one ticket for each Codebase, in the order they must be built (the API change before the screen that uses it). Each ticket shows its Codebase. Each later ticket waits for the one before it, then goes through the Blueprint in its own Codebase and opens its own pull request in that repo. If the plan does not say a Codebase for every ticket, it is refused and planned again.

## Skip the plan

If a ticket already says exactly what to do, press **Build as written**. The build starts the same way. You choose how it will be proved:

- **UI.** Screenshots from before and after.
- **Performance.** The same measurement before and after.
- **Behaviour or data.** A test that fails without the change and passes with it.
- **None.** Only your tests run.
