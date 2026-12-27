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

## Build a whole piece of work

A card with smaller tickets under it can be started once. Open **Specs**, pick it, and press **Start the Spec**.

- The tickets run in the order their **blocked by** links give. Each one starts with the work of those finished before it.
- Tickets with no order between them run at the same time, up to the limit of cards that may run at once. That limit is shared with the rest of your board.
- A finished ticket shows **Landed**. Its work is on the parent's own branch, and nothing has reached your main branch.
- If one fails or waits for you, only the tickets that depend on it wait. The rest carry on.
- If a finished ticket clashes with the ones already landed, it goes back to its agent with the clash to settle, then lands again. That does not use up a retry.
- **Leave out** drops a ticket from this round. The parent then stays open after delivery.
- **Pause the Spec** stops anything new from starting. Work already running carries on. **Pause** on one ticket holds just that one. **Go on** lets it start again.

The Spec's page lists its tickets in the order they run. Each one says where it is: waiting (and for which ticket), ready, running, needs you, failed, paused, landed, left out (and why) or done. Under the list, the parent's own criteria show their result once the whole has been judged.

When every ticket has landed, the whole is checked once and comes to you as one review.

Without GitHub the same holds. In a project with Git, your one approval merges the Spec's branch into your main branch on your computer and sends nothing anywhere. In a folder without Git, the tickets share one folder and run one at a time, whatever the limit. Factory keeps a version of the folder after each ticket, named for it, and you can restore any of them. The finished folder is saved once, as the Blueprint says, and every ticket is done with it.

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
