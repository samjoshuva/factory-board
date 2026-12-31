---
title: Change your Blueprint
description: See the steps your work goes through, and change them in your own words.
group: Make it yours
nav: Your Blueprint
---
Open **Blueprint** in the sidebar. It is one list: what happens to a card, step by step. **File** shows the same thing as text.

Each step says what is done there, and where it stops for you. The board adds three more by itself, which cannot be removed:

- **Checks**, after the work is built, when it is delivered as a pull request. Your checks run, then a second agent reads the change.
- **Review**, where you read the result and decide.
- **Done**, where the work is delivered. Nothing is delivered before you approve it.

## Change it in words

Write what should be different, such as "Add a step where I check the wording before it is merged". An agent drafts the change, you read it back, and nothing is saved until you press **Use this**. Each draft is one agent run.

## Read a step

Where a step stops for you, the page says so in the same words everywhere, such as "Stops for your approval".

To change one line yourself, press **File** and edit the text. It is a file called `blueprint.toml` in your project. [The blueprint file](/docs/blueprint-file) explains what goes in it.

## Choose the model for a step

Each step uses the model in your project's settings unless the Blueprint names another. Say so in words, such as "Plan with opus and build with sonnet", or press **File** and set `model` on the step. The [checker](/docs/blueprint-file) setting does the same for the agents that check the work. Claude is the only provider for now.

## Cards already started

A card keeps the steps it started with, so a change does not disturb work in progress. The card tells you when there is a newer version, and you can move it over.

## Use more than one

A project can have several ways of working, such as one for bugs and one for articles. Labels decide which one a card follows. If two of them claim the same card, Factory asks you and does not guess.
