---
title: Approve a plan
description: Read a short plan before any work starts, then approve it or send it back.
group: Daily work
nav: Plan
---
A plan is a short list of steps and how each result will be proved. The planning agent can read your project but cannot change it.

## What proves each result

The plan names one proof for each thing you asked for:

| Proof | What the plan names | What you get |
| --- | --- | --- |
| Test | A test, by its file and name | That test on its own: failing without the change, passing with it |
| Screenshot | A page | The page before and after |
| Command | A command, and what it must show | What it printed |
| You | What to look at | Nothing is captured. You look at it at review |

## Decisions

When your request leaves something open, or the plan reads it a certain way, the plan lists what it settled under **Decisions**. Read them: approving the plan approves them too. The builder follows them, and the [reviewer](/docs/prove) takes them as agreed, so it does not send work back for doing what you approved. A decision never cancels something you asked for: each result still has to hold.

If one is wrong, press **Deny with a note** and say what you want instead.

## Which Codebase

When a Factory has several Codebases (the API and the UI, say), each card is built in exactly one of them. It shows on the card in the board and in the card's header.

The plan chooses it. The planning agent reads what each Codebase owns and the plan shows the one it picked under **Built in**, with its reason. You see it before you approve, and you can pick another one there; your pick is kept. Approving the plan sets the card's Codebase. If the agent cannot tell, it does not guess: it asks you a Question, the plan says it could not tell, and **Approve plan** waits until you pick a Codebase on the plan or answer the Question with a Codebase's name. A Factory with one Codebase skips all of this.

Until the first run starts you can also pick another one from the **Codebase** field; after that it is fixed, so make a new card for work in the other Codebase. The worktree, the Checks, the Services and the Proof all come from that Codebase's file, and the agent can write only inside it.

If something one Codebase needs does not work, only the plans of its own cards are stopped.

## Get a plan

Open a card in Plan and press **Draft a plan**. You can also ask the [Orchestrator](/docs/orchestrator) to.

## Decide

| Press | What happens |
| --- | --- |
| **Approve plan** | The build starts. If too many cards are running, it waits its turn and starts by itself |
| **Deny with a note** | The agent plans again, and reads your note |

If the work cannot be planned yet, for example because code it needs is not on your base branch, the card says what is missing and there is no plan to approve. Sort that out, then press **Plan again**.

If the request leaves something open, the plan asks you a question first. Your answer goes into the plan and the build.

## The proof is tried first

Before you can approve, Factory tries the plan's proof on your base branch. It uses a temporary copy, starts no agent and costs nothing. The result is used for later plans too, until you change the Codebase file or your base branch moves on.

| What it finds | What happens |
| --- | --- |
| Something the proof needs is missing: a recipe, a program, a service that is down | The plan says what and how to fix it, and cannot be approved yet |
| A check or a test that already fails on your base branch | The plan shows it. You can still approve, since this card may be the one that repairs it |

Fix what it names and press **Try again**. A change to the Codebase file is tried again by itself. Or press **I will judge it** next to a criterion: nothing is captured for it, and you look at it at review.

## When the work is too big

When a card is too big for one agent, the plan splits it into 2 to 8 smaller tickets. For each one it says what to build, its criteria, what proves each criterion and which tickets it waits for.

Read it once and press **Approve all**. That approves every ticket in it:

- The tickets are created with their plans already approved. You are not asked again before each one starts.
- A ticket that waits for others starts when they are delivered. Tickets that wait for nothing can run at the same time.
- The original card becomes the parent and shows their progress. It is done when the last ticket is.

Each ticket still goes through its own checks and review, and you still merge it unless **Merge when proved** is on. With that on, changes to protected files, such as the database, still wait for you.

If something is wrong, press **Deny with a note**. The whole split is planned again with your note.

If the plan does not say how to build and prove a ticket, that ticket waits in Plan for a plan of its own. When that is true of any ticket, the button says **Create these tickets**.

When the work needs more than one Codebase, the plan splits it into one ticket for each Codebase, in the order they must be built (the API change before the screen that uses it). Each ticket shows its Codebase. It goes through the Blueprint in its own Codebase and opens its own pull request in that repo. The proof of such a split is not tried before you approve it. If the plan does not say a Codebase for every ticket, it is refused and planned again.

## Skip the plan

If a ticket already says exactly what to do, press **Build as written**. The build starts the same way. You choose how it will be proved:

- **Screenshot.** Pages from before and after.
- **Test.** A test that fails without the change and passes with it.
- **Neither.** Only your checks run.
