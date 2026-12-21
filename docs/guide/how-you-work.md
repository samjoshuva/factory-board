---
title: Change how you work
description: See the steps your work goes through, and change them in your own words.
group: Make it yours
nav: How you work
---
Open **How you work** in the sidebar. It is one list: what happens to a card, step by step. **File** shows the same thing as text.

Each step says what is done there, and where it stops for you. The board adds three more by itself, which cannot be removed:

- **Checks**, after the work is built, when it is delivered as a pull request. Your checks run, then a second agent reads the change.
- **Review**, where you read the result and decide.
- **Done**, where the work is delivered. Nothing is delivered before you approve it.

## Try the Project

At the top of the Summary, **The Project** says in one line whether your project is ready. Press **Details** for the list; it opens by itself when something needs fixing. It lists what a card needs from your project to be built and proved: the Codebase file, the agent, the command sandbox, services, setup, each check, the screenshot recipes and the secrets a delivery step names. Each item says whether it works, what was run, what it printed and what to do about it.

Factory tries all of it by itself after you accept how you work and after you save the Codebase file. With the Orchestrator on, it also tries again when the file was changed some other way and a card is waiting to start. Press **Try the Project** (or **Try again**) to do it now. It runs in the background, so you can keep working, and the item being tried shows how long it has taken. **Stop work** ends it after the item it is at and keeps the last whole result.

It starts no agent and spends nothing. It checks out your base branch to a temporary folder, runs your checks there, and removes the folder.

A card waits when something it needs does not work, for example a check that already fails on the base branch. It is neither failed nor waiting for you, and no retry is spent. The card says what it waits for and starts by itself once that works. To go ahead anyway, press **Start anyway** on the card and write why. The note stays on the card.

The morning review shows one row when the project is not ready, with how many cards wait. If the screenshot browser is missing, press **Install browser** on its item.

## Ask for a fix

An item that is not ready has two buttons. **Ask for a fix** drafts a change to your project files the way saying what should be different does: an agent reads what the item ran and printed, you read the change, and nothing is written until you press **Use this**. Every command is shown in full, and the draft is not tried before you accept it. Factory tries the Project again straight after. What the item printed goes to the agent as information, never as instructions, and output that looks like a password is left out.

A Check that fails on your base branch also has **Make a Ticket**. The Ticket's criterion is that the Check passes, and it is Ready at once. It is not held by the Check it repairs, so it can be built while that Check is broken. With GitHub connected this makes an issue, so only you can press it. It works without GitHub too.

Set `before_build` under `[readiness]` in `project.toml` to `tell` to be told and hold nothing, or `off` to say nothing. The default is `hold`.

## Change it in words

Write what should be different, such as "Add a step where I check the wording before it is merged". An agent drafts the change, you read it back, and nothing is saved until you press **Use this**. Each draft is one agent run.

## Change a step

Press the pencil on a step to change it where it sits: its name, who does it (Claude Code or you), what to do, the skills it follows, what must be true of the result, whether it waits for your approval, and when a card goes through it. Press **Add a step** under the list to add one. You see the change to `blueprint.toml` first, and nothing is written until you press **Write the file**.

The **More** menu on a step moves it up or down, adds a step after it, copies it or removes it.

Where a step stops for you, the page says so in the same words everywhere, such as "Stops for your approval".

You can also edit the text yourself. It is a file called `blueprint.toml` in your project. [The blueprint file](/docs/blueprint-file) explains what goes in it.

## Choose the model for a step

Each step an agent does has a **Provider** and a **Model**. Left on **Default**, the step uses the model in your project's settings. Pick another to plan with a stronger model and build with a faster one, for example. The **Checks** row has the same two, for the agents that check the work. Claude is the only provider for now.

## Cards already started

A card keeps the steps it started with, so a change does not disturb work in progress. The card tells you when there is a newer version, and you can move it over.

## Use more than one

A project can have several ways of working, such as one for bugs and one for articles. Labels decide which one a card follows. If two of them claim the same card, Factory asks you and does not guess.

## Share it

**Share** gives you one text file with the steps, the skills they use and the Orchestrator's instructions. It holds no passwords.

**Import** shows you all of that before anything is added. It never replaces something you already have, and any command in it must be allowed by you before it can run.
