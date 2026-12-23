---
title: Work from dpaperwork Tasks
description: Connect a dpaperwork Project, so its Tasks become cards and finished work is reported back.
group: Getting started
nav: Use dpaperwork Tasks
---
[dpaperwork](https://dpaperwork.in) keeps your clients, decisions and Tasks. Factory can take its work from your dpaperwork Projects, do it on your computer, and report back on each Task. You can follow it, approve plans and answer its questions from dpaperwork, on your phone too.

This is optional. Factory works without dpaperwork.

## What you need

- A dpaperwork workspace with a Project in it.
- Factory [installed](/docs/install) and [set up](/docs/set-up) on a folder or a GitHub repo.

You do not need GitHub. With a GitHub repo connected, finished work becomes pull requests. Without one, it stays on your computer.

## Sign in and connect the Project

1. In Factory, open the sync row at the bottom of the sidebar and press **Where work comes from**.
2. Choose **dpaperwork Tasks** and press **Sign in with dpaperwork**.
3. dpaperwork opens in your browser. Check that it shows the same code as Factory, pick a workspace and press **Let Factory in**. If you are not signed in to dpaperwork yet, it asks you to sign in first.
4. Back in Factory, tick one or more Projects and press **Connect**. Cards you write in Factory become Tasks in the first one you ticked.

Nothing is copied or pasted. If you run your own dpaperwork, press **Your own dpaperwork address** and type it before you sign in.

Factory acts as you: it can see and change only what you can, and only you can approve a plan or a merge, in dpaperwork. It shows in dpaperwork under **Settings**, then **MCP**, as `Factory on` and the name of your computer. To cut Factory off, **Revoke** it there. The sign-in is kept in your system's password store and sent only to the dpaperwork you signed in to.

## Choose which Tasks are taken

At first, Factory takes the Tasks labelled `factory`. So add that label to a Task in dpaperwork.

To change the rule, open the sync row and press **Choose which Tasks to take**:

| Choice | What is taken |
| --- | --- |
| **Tasks with these labels** | Tasks with a label you pick |
| **Tasks assigned to me** | Tasks assigned to the person who signed in |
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

## Work from dpaperwork

While Factory is open on your computer, a Task in a connected Project shows a **Factory** panel in dpaperwork. Only you see it.

- **Send to Factory** takes a Task whatever its labels.
- When a plan needs your approval or there is a question, you get a notification, and it is listed under **Factory needs you** on Today. Read it and answer there.
- The panel shows where the work is, what was proved, screenshots, and a link to the result.
- **Ask for changes** sends finished work back. If it was already delivered, Factory makes a follow-up card.

Approving a command or a protected file, and merging, stay on your computer or on GitHub.

The panel says when Factory was last heard from. If Factory is closed, your reply waits until you open it.

## Give agents what your team knows

Open **Where work comes from** and turn on **Give agents your dpaperwork context**. The agents that plan, build and review are then told:

- the Project's client and description,
- the decisions, rules and preferences your team has accepted in Canon, for that client only,
- your Canon terms,
- what people wrote on the Task.

This text goes to the model doing the work. It is information: it never lets an agent skip a check or an approval. Entries you hid from agents in dpaperwork are never sent. A card shows exactly what its agents are given.

Your dpaperwork Skills are listed under the switch. Read one, then turn it on to have agents follow it. If someone changes it, it stops until you turn it on again.

When you correct something worth keeping, press **Suggest a rule to dpaperwork** on the card, or tick **Also suggest this as a rule** in dpaperwork. It guides no one until a person accepts it in Canon.

## Reports and client updates

A written result saved to a folder is also kept in dpaperwork as an Artifact you can edit, named on its Task. Once Factory has finished work on a Project, that Project's page in dpaperwork offers **Draft update**: a note to your client built from what was done and proved. You edit it and send it yourself.

## What is written back

- The Task's status, as its card moves.
- When the card is done, the Task is marked done and the result is posted on it: what was done, what was proved, and a link if there is one.

A card you write in Factory while a Project is connected is also added to that Project as a Task.

To turn the status or the result off, open **Where work comes from** and switch off **Write the Task's status as its card moves** or **Post the result on the Task when a card is done**.

## When something goes wrong

**The sign-in is refused.** It may have been revoked in dpaperwork. Open **Where work comes from**, press **Change account or Project** and sign in again.

**The code ran out or was refused.** A code lasts ten minutes and works once. Press **Sign in with dpaperwork** again for a new one.

**A Task does not appear.** Check that it is in the Project you connected, that it matches the rule under **Choose which Tasks to take**, and that it is not assigned to Automation. The sync row shows when it last worked, and the reason if it failed.

**A Task was deleted, moved, or lost its label.** Its card stays, with its work, and asks what to do: **Keep the card on the board only**, or **Delete card**. Deleting a card also deletes its subtickets whose Tasks are gone. It does not remove code, branches or pull requests already made.

**A Task with the same name already exists.** When Factory is about to make a Task for a card you wrote, it asks whether to use the one that is there or make a second.

To stop using dpaperwork, open **Where work comes from** and choose **GitHub issues** or **Neither**. Your cards stay, and the sign-in is removed from your computer.
