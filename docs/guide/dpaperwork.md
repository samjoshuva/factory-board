---
title: Work from dpaperwork Tasks
description: Connect a dpaperwork Project, so its Tasks become cards and finished work is reported back.
group: Getting started
nav: Use dpaperwork Tasks
---
[dpaperwork](https://dpaperwork.in) keeps your clients, decisions and Tasks. Factory can take its work from one dpaperwork Project, do it on your Mac, and write the status and the result back on each Task.

This is optional. Factory works without dpaperwork.

## What you need

- A dpaperwork workspace with a Project in it.
- Factory [installed](/docs/install) and [set up](/docs/set-up) on a folder or a GitHub repo.

You do not need GitHub. With a GitHub repo connected, finished work becomes pull requests. Without one, it stays on your Mac.

## Get the address and a token

In dpaperwork, open **Settings**, then **MCP**.

1. Under **Endpoint URL**, press **Copy**. This is the address.
2. Press **New token**, give it a name such as `Factory`, and press **Create**.
3. Copy the token. It is shown once.

The token acts as you: Factory can see and change only what you can. To cut Factory off, **Revoke** the token on the same page.

## Connect the Project

1. In Factory, open the sync row at the bottom of the sidebar and press **Where work comes from**.
2. Choose **dpaperwork Tasks**.
3. Paste the address into **Address** and the token into **Token**.
4. Press **Show Projects**, pick your Project, and press **Connect**.

The token is kept in your keychain. It is sent only to the address you pasted.

## Choose which Tasks are taken

At first, Factory takes the Tasks labelled `factory`. So add that label to a Task in dpaperwork.

To change the rule, open the sync row and press **Choose which Tasks to take**:

| Choice | What is taken |
| --- | --- |
| **Tasks with these labels** | Tasks with a label you pick |
| **Tasks assigned to me** | Tasks assigned to the person the token belongs to |
| **All open Tasks** | Every Task that is not done |

Turn on **Include done Tasks** if you want finished ones to arrive as Done. Press **Save and sync**.

Tasks assigned to Automation are never taken, whatever you choose.

Factory reads the Project about once a minute. Press **Sync now** to read it at once.

## Write a Task so it is ready to build

A Task with a clear finish line arrives ready to build. Either of these gives it one:

- A heading that says `Acceptance criteria` in the Task's text, with a list under it.
- A checklist on the Task.

Each line should be something that can be checked. "The export has a row for every invoice" can be checked. "The export is good" cannot.

A Task with neither arrives as an idea in the Inbox, and you can add the criteria in Factory.

## Let Factory start it by itself

A Task you take normally waits for you: you promote it and approve its plan. To skip both, give it a second label that says it is ready.

1. Open [Project settings](/docs/project-settings#the-orchestrator) and turn on **Build ready issues as written**.
2. Under **Ready label**, keep `ready-for-agent` or type your own, such as `go`.
3. Turn the Orchestrator on.
4. In dpaperwork, give a Task with acceptance criteria that label, as well as the one that brings it in.

At the next sync the Orchestrator starts it as written, with no plan to approve. A Task with the label but no criteria is left for you.

## Bigger work

Give a Task subtasks and it shows up in **Specs**. You only label the parent: its subtasks come with it. A subtask assigned to nobody or to you is built. One assigned to someone else is left to them.

Mark one Task as blocked by another, and Factory keeps that order. You can then [build the whole piece of work](/docs/build#build-a-whole-piece-of-work) with one start and one review.

## Your first card

1. Label a small Task `factory`.
2. Press **Sync now**. The card appears on the board with the same number as the Task.
3. Open it and press **Start**.
4. Answer anything it asks, then look at the evidence and accept it. [Your first task](/docs/first-task) walks through this.

## What is written back

- The Task's status, as its card moves.
- When the card is done, the Task is marked done and the result is posted on it: what was done, what was proved, and a link if there is one.

A card you write in Factory while a Project is connected is also added to that Project as a Task.

To turn the status or the result off, open **Where work comes from** and switch off **Write the Task's status as its card moves** or **Post the result on the Task when a card is done**.

## When something goes wrong

**The token is refused.** It may be wrong or revoked. Create a new one, open **Where work comes from**, paste the address and the new token, and connect again.

**A Task does not appear.** Check that it is in the Project you connected, that it matches the rule under **Choose which Tasks to take**, and that it is not assigned to Automation. The sync row shows when it last worked, and the reason if it failed.

**A Task was deleted, moved, or lost its label.** Its card stays, with its work, and asks what to do: **Keep the card on the board only**, or **Delete card**. Deleting a card also deletes its subtickets whose Tasks are gone. It does not remove code, branches or pull requests already made.

**A Task with the same name already exists.** When Factory is about to make a Task for a card you wrote, it asks whether to use the one that is there or make a second.

To stop using dpaperwork, open **Where work comes from** and choose **GitHub issues** or **Neither**. Your cards stay, and the token is removed from your Mac.
