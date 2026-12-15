---
title: Change how you work
description: See the steps your work goes through, and change them in your own words.
group: Make it yours
nav: How you work
---
Open **How you work** in the sidebar. It shows your steps as a summary, a diagram or text.

![How you work, showing the steps as a diagram.](/img/steps-light.webp)

## Change it in words

Write what should be different, such as "Add a step where I check the wording before it is merged". An agent drafts the change, you read it back, and nothing is saved until you press **Use this**. Each draft is one agent run.

## Change a step with a form

Press **Edit** on a step to change what it does, which skills it works by and where the card goes next. Press **Add a step** under the list to add one. The form shows the change to `workflow.toml` first, and nothing is written until you press **Write the file**.

The **More** menu on a step moves it up or down, copies it as a new step, or removes it. A step that another step sends cards to cannot be removed until that is changed. A workflow that takes its steps from another is changed there.

Where a step stops for you, the page says so in the same words everywhere: "Stops for your approval", "Stops for your go-ahead", and so on.

You can also edit the text yourself. It is a file called `workflow.toml` in your project. [The workflow file](/docs/workflow-file) explains what goes in it.

## Cards already started

A card keeps the steps it started with, so a change does not disturb work in progress. The card tells you when there is a newer version, and you can move it over.

## Use more than one

A project can have several ways of working, such as one for bugs and one for articles. Labels decide which one a card follows. If two of them claim the same card, Factory asks you and does not guess.

## Share it

**Share** gives you one text file with the steps, the skills they use and the Orchestrator's instructions. It holds no passwords.

**Import** shows you all of that before anything is added. It never replaces something you already have, and any command in it must be allowed by you before it can run.
