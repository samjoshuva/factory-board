---
title: The Orchestrator
description: An agent that keeps work moving and stops when a decision is yours.
group: Daily work
nav: Orchestrator
---
Factory does the routine work by itself: it starts cards that are ready, runs the checks, sends failures back and opens pull requests where you allow it. That uses no Orchestrator.

The Orchestrator is one agent that stays with the project for what needs judgement. There is nothing to turn on. It stays quiet until something needs it, or you write to it. Open it from the Orchestrator indicator at the top right of the window: it is a chat beside whatever page you are on, and the indicator tells you when a question is waiting for you.

## Talk to it

Write in the box and press **Send**.

- Ask about the board or your code: "What is left before the export ships?"
- Say what to add: "Add a card for CSV export, one row per invoice." The card arrives in the Inbox as an idea, and you promote it. With dpaperwork connected it also becomes a Task.
- Say what to start, plan or send back.
- Open a card and press **Discuss** to talk about that card. For a dpaperwork Task it also reads what people wrote on it, if you turned on [context](/docs/dpaperwork#give-agents-what-your-team-knows).

It remembers the recent conversation and keeps one page of its own notes about the project, also after a restart. You see each step while it works, and **Stop** ends it.

Pick the provider, model and effort under the message box. The same choice is in its settings, and it applies from the next answer. Claude is the only provider today.

It reads your code and cannot change it. Changes are made by the agent on a card.

## What wakes it

- You write to it, answer its question, comment on a card or send one back.
- An agent asks a question. It answers when it can, and passes the question to you when it cannot.
- A card has more than one way to go next.
- An agent's run failed. A failed check does not wake it: the card goes back to its agent by itself.

It then settles that one thing and goes quiet again. It can draft a plan, start or send back a card, and move one along the steps you set.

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
- **Open pull requests.** Factory opens the draft pull request when the proof passes, and updates it after changes.
- **Merge when proved.** Factory itself, not an agent, merges what is fully proved. See [Let Factory merge](/docs/review#let-factory-merge).

## What it costs

Each answer, and each time it wakes, is a paid run on your Claude account, on top of the work itself. The routine work costs none of these.

Its daily limit starts at $5. Open its settings to change or clear it, and to choose the model. At the limit it stops, replies included, and starts again the next day. The routine work goes on, and an agent's question comes to you. The day is counted in UTC.
