---
title: Build
description: What happens while an agent works, and when it stops for you.
group: Daily work
---
Each card is built in its own copy of your project, so cards do not get in each other's way and your own files stay as they are.

## Start and stop

Approving a plan is enough: the build starts by itself, as soon as there is room for it. A card you have not approved or started waits for you. To change which starts first, drag a waiting card onto another, or use its arrows. The card shows what the agent is doing, how many turns it has taken and what it has cost.

- **Stop** ends the run and keeps the work so far.
- **Resume** carries on from where it stopped.
- **Restart the build** throws away that copy and starts again. Commits already made are kept on the branch.

## Bigger work

A card with smaller parts under it is not built itself. Each part is a card of its own, with its own review.

- Parts run at the same time, up to the limit of cards that may run at once.
- A part that is **blocked by** another starts once that one is delivered, so it builds on the finished work.
- A part assigned to someone else is left to them.

Open the parent, or press **Part of** on any of its cards, to see the parts and how many are done. The parent is done when all of them are.

## Permission

Factory checks each command before the agent runs it. Some things stop and wait for you, such as changing a database that is not the card's own, publishing a release, or reaching a site you have not allowed.

| Press | What it allows |
| --- | --- |
| **Approve once** | This one action, for the next run |
| **For this card** | The same kind of action, for this card only |
| **Deny with a note** | Nothing. The agent reads your note and finds another way |

You cannot approve something for good. An agent can never merge, read your saved logins, or change the rules it works under.

> [!NOTE]
> This check is a fence and not a guarantee. A script that an agent writes and then runs could get past it. Keep real passwords and live customer data out of the projects you hand over.

## Questions

When an agent needs to know something, the question appears on the card and in the Orchestrator panel, and the title bar says so. Write an answer and press **Send answer**. Other cards carry on while one waits.

## Limits

A card stops when it reaches its limit for cost or agent turns. Open it and press **Raise and resume**, or change the limit in [Project settings](/docs/project-settings#limits).

If you reach your Claude usage limit, all work pauses and carries on by itself when the limit resets. If you have added usage, press **Try now**.
