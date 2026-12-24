---
title: Costs and privacy
description: What you pay for, and where your work goes.
group: Reference
---
## What it costs

The Factory beta is free. The agents run on your own Claude account, so you pay Anthropic as you do now.

These use your account:

- Planning, building, the criteria check and the reviewer.
- Drafting or changing your setup.
- Each time the Orchestrator wakes or answers you.
- Retros.

Running your tests, taking screenshots, merging and using a ready-made way of working do not.

**Activity** shows the cost of each card. All costs are estimates the agents report, not an invoice, and the Orchestrator's own looks are not counted in them.

Under **Delivered cards**, pick 7, 30 or 90 days, or all:

| Figure | What it means |
| --- | --- |
| Delivered | Ideas and tickets that reached Done in the range |
| Cost per delivered | Everything spent on cards in the range, finished or not, divided by the number delivered |
| Time to delivered | The average time from a card being captured to Done |
| Stops per delivered | How many times cards waited on you in the range, divided by the number delivered |

The list below shows what you were asked for most often and how long it waited. A card's own page lists each of its stops. Stops are counted from the version that added these figures, so cards delivered before it are left out of that one.

To keep the cost down, set [a limit for each card](/docs/project-settings#limits) and [a daily limit for the Orchestrator](/docs/orchestrator#what-it-costs).

## Where your work goes

Factory runs on your computer and has no server of its own. Agents and your checks run with your own access unless you [choose a sandbox](/docs/project-settings#where-work-runs).

- Claude Code sends what it reads to Anthropic, as it does when you use it directly.
- Pull requests, screenshots in them, and issue updates go to your GitHub.
- Passwords and keys for delivery stay in your system's password store. Agents never receive them.

Proof files stay on your computer, outside your project.
