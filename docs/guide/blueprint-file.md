---
title: The blueprint file
description: What goes in blueprint.toml, for when you would rather edit the text.
group: Make it yours
nav: Blueprint file
---
`blueprint.toml` sits in your project folder. It lists the steps your work goes through, in order. If it is missing, Factory uses built-in steps for software.

## A small example

```toml
version = 2

[blueprints.article]
labels = ["article"]
deliver = "folder"

[[blueprints.article.steps]]
name = "Draft"
do = "Turn the brief on the card into a finished article in article.md."
check = [
  "Every section answers the brief",
  "Every claim names a source",
]
```

A card with this file is drafted, checked against the two lines, shown to you, and saved to a folder once you approve it. You did not write the review or the save: the board adds them.

## Settings for a step

Only `name` is required.

| Setting | What it does |
| --- | --- |
| `do` | What to do, in plain words |
| `skills` | Names of [skills](/docs/skills) the agent must follow |
| `check` | What must be true of the result. A second agent judges each line, and work that falls short is done again. If only you can supply what is missing, it asks you |
| `approve = true` | You approve the result before the card goes on. On the first step, when a later one builds, that result is a plan |
| `when` | Go through this step only when this holds |
| `end_when` | End the card here, delivering nothing, when this holds |
| `who = "you"` | You do this step yourself. It takes only `name`, `do` and `when` |
| `tools` | Connected tools the agent may use |
| `provider`, `model` | The agent that does the step, and its model |

The Orchestrator judges `when` and `end_when`. If it has reached its daily limit, the card waits until the next day.

Name your steps whatever you like, except `Inbox`, `Checks`, `Review` and `Done`, which the board keeps.

## Settings for a way of working

| Setting | What it does |
| --- | --- |
| `labels` | Cards with one of these labels follow this way of working |
| `deliver` | How approved work leaves the board |
| `checker` | The agent and model that check the work, such as `{ model = "sonnet" }` |

With more than one, write `default = "name"` at the top for cards no label picks.

## Ways to deliver

| `deliver` | What happens once you approve |
| --- | --- |
| `"pull request"` | Merges a pull request, or the branch if there is no GitHub |
| `"folder"` | Saves the files where you choose |
| `{ commands = [...], secrets = [...] }` | Runs your own commands. You must allow each one first |
| left out | Nothing is delivered. The card is done |

A delivery command may need a password or key. List its name in `secrets`, and Factory asks for the value and keeps it in your system's password store. Never write the value in the file.

The checks and proof that run on your code are in `project.toml`, with how many times a failed card is tried again. See [Project settings](/docs/project-settings).

## Files from an older version

Factory no longer reads files in the older format, which start with `version = 1`. Start again from a Template, or describe how you work.

If the file has a mistake, Factory names the line or step and how to fix it. It will not save a file it cannot run.

## Check the file in your editor

Factory publishes a schema for the file, so an editor can suggest settings and flag a mistake as you type. In an editor that reads TOML schemas (VS Code with Even Better TOML, or any editor using Taplo), put this line at the very top of `blueprint.toml`:

```toml
#:schema https://raw.githubusercontent.com/samjoshuva/factory-board/main/schemas/blueprint.schema.json
```

The same folder has `project.schema.json` for `project.toml` and `factory.schema.json` for `.factory/factory.toml`.

A setting whose name starts with `x-` is left alone: Factory keeps it and does not read it, so a later version or another tool can use it. Any other setting Factory does not know is refused, with how to fix it.
