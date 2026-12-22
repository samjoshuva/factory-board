---
title: The Orchestrator
description: An agent that keeps work moving and stops when a decision is yours.
group: Daily work
nav: Orchestrator
---
Without the Orchestrator you start each card yourself. With it on, an agent looks at the board and decides what to do next. It is off until you turn it on, with the switch in the Orchestrator panel. Open it from the Orchestrator indicator at the top right of the window: it is a chat beside whatever page you are on, and the indicator tells you when a question is waiting for you.

## Talk to it

Write in the box and press **Send**. It answers whether it is on or off. While it is off it does only what you ask, and starts nothing else.

- Ask about the board or your code: "What is left before the export ships?"
- Say what to add: "Add a card for CSV export, one row per invoice." The card arrives in the Inbox as an idea, and you promote it. With dpaperwork connected it also becomes a Task.
- Say what to start, plan or send back.
- Open a card and press **Discuss** to talk about that card. For a dpaperwork Task it also reads what people wrote on it, if you turned on [context](/docs/dpaperwork#give-agents-what-your-team-knows).

It remembers the recent conversation, also after a restart. You see each step while it works, and **Stop** ends it.

Pick the provider, model and effort under the message box. The same choice is in its settings, and it applies from the next answer. Claude is the only provider today.

It reads your code and cannot change it. Changes are made by the agent on a card.

## What it does

- Drafts plans for tickets that need one.
- Starts cards that are ready, in your order.
- Runs the checks when a build ends, and sends failures back with the reason.
- Answers an agent's question when it can, and passes it to you when it cannot.
- Moves cards along the steps you set.

## What it never does

It cannot approve a plan, merge, deliver work or mark your own tasks as done. No setting changes that.

## Give it directions

- Begin a message with "from now on", such as "From now on finish the billing cards first", and it keeps it for every later turn. **Drop** under the message ends that.
- **What is stuck?**, the question mark at the top of the panel, lists each stopped card and the reason, straight from the board.
- **Instructions** holds standing directions for each way of working, such as "Rework a failed card once, then ask me".
- **Wake** makes it look at the board now.

## Let it go further

Three options in [Project settings](/docs/project-settings#the-orchestrator) are off by default:

- **Build ready issues as written.** An issue or dpaperwork Task with the ready label and acceptance criteria is built without a plan for you to approve. The label is `ready-for-agent` unless you set **Ready label** to another one.
- **Open pull requests.** It opens the draft pull request when the proof passes.
- **Merge when proved.** Factory itself, not an agent, merges what is fully proved. See [Let Factory merge](/docs/review#let-factory-merge).

## What it costs

Each answer, and each time the Orchestrator looks at the board, is a paid run on your Claude account, on top of the work itself. Turned on, it looks when something changes, not all the time.

Open its settings to choose the model and set a daily spending limit. At the limit it stops, and starts again the next day. The day is counted in UTC.
