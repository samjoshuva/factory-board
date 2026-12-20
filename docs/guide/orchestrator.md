---
title: The Orchestrator
description: An agent that keeps work moving and stops when a decision is yours.
group: Daily work
nav: Orchestrator
---
Without the Orchestrator you start each card yourself. With it on, an agent looks at the board and decides what to do next. It is off until you turn it on, with the switch in the Orchestrator panel. Open it from the Orchestrator indicator at the top right of the window: it is a chat beside whatever page you are on, and the indicator tells you when a question is waiting for you.

## What it does

- Drafts plans for tickets that need one.
- Starts cards that are ready, in your order.
- Runs the checks when a build ends, and sends failures back with the reason.
- Answers an agent's question when it can, and passes it to you when it cannot.
- Moves cards along the steps you set.

## What it never does

It cannot approve a plan, merge, deliver work or mark your own tasks as done. No setting changes that.

## Give it directions

- **Send instruction** tells it something to remember, such as "Finish the billing cards first".
- **What is stuck?** lists each stopped card and the reason, straight from the board.
- **Instructions** holds standing directions for each way of working, such as "Rework a failed card once, then ask me".
- **Wake** makes it look at the board now.

## Let it go further

Three options in [Project settings](/docs/project-settings#the-orchestrator) are off by default:

- **Build ready issues as written.** An issue or dpaperwork Task with the ready label and acceptance criteria is built without a plan for you to approve. The label is `ready-for-agent` unless you set **Ready label** to another one.
- **Open pull requests.** It opens the draft pull request when the proof passes.
- **Merge when proved.** Factory itself, not an agent, merges what is fully proved. See [Let Factory merge](/docs/review#let-factory-merge).

## What it costs

Each time the Orchestrator looks at the board is a paid run on your Claude account, on top of the work itself. It looks when something changes, not all the time.

Open its settings to choose the model and set a daily spending limit. At the limit it stops, and starts again the next day. The day is counted in UTC.
