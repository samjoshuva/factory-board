---
title: The blueprint file
description: What goes in blueprint.toml, for when you would rather edit the text.
group: Make it yours
nav: Blueprint file
---
`blueprint.toml` sits in your project folder. It lists your steps in order. If it is missing, Factory uses built-in steps for software.

## A small example

```toml
version = 1
default = "article"

[blueprints.article]
agent = "claude"
labels = ["article"]

[[blueprints.article.phases]]
name = "Drafting"
step = "agent"
goal = "Turn the brief on the card into a finished article in article.md."
done_when = "Every section answers the brief and every claim names a source."

[[blueprints.article.phases]]
name = "Checking"
step = "checks"
project_checks = false
checklist = """
- The title says what the article is about
- Every figure names a source
"""
on_fail = { back_to = "Drafting", retries = 2 }

[[blueprints.article.phases]]
name = "Approval"
step = "approval"

[[blueprints.article.phases]]
name = "Save"
step = "deliver"
save_to_folder = true
```

## Kinds of step

| `step` | What happens |
| --- | --- |
| `agent` | An agent works. Add `wait = true` to stop for your approval afterwards |
| `checks` | Factory checks the work |
| `approval` | You decide. `prompt` can hold the question you want to be asked |
| `task` | A person does something. `prompt` says what |
| `wait` | The card waits for something outside. Name a `file` to carry on when it appears |
| `deliver` | The work is delivered. It must be last, and follow an approval |

Name your steps whatever you like, except `Inbox` and `Done`, which are always there.

## Settings for agent steps

| Setting | What it does |
| --- | --- |
| `goal` | What the step is for |
| `done_when` | How to tell it is finished |
| `skills` | Names of [skills](/docs/skills) the agent must follow |
| `question` | Something to ask you, with an optional `when` |
| `paths` | Where the card can go next, with a `when` for each |

## Settings for check steps

| Setting | What it does |
| --- | --- |
| `project_checks` | Run the checks and proof in `project.toml` |
| `checklist` | A written list that a second agent scores the work against |
| `judge_criteria` | Have an agent check the evidence for each criterion |
| `review` | Have an agent read the change |
| `commands` | Extra commands. You must allow each one first |
| `on_fail` | Which step to go back to, and how many times |

## Ways to deliver

Choose one for the last step.

| Setting | What it does |
| --- | --- |
| `pull_request = true` | Merges a pull request, or the branch if there is no GitHub |
| `save_to_folder = true` | Saves the files where you choose |
| `commands` | Runs your own commands when you deliver |

A delivery command may need a password or key. List its name in `secrets`, and Factory asks for the value and keeps it in your Mac's keychain. Never write the value in the file.

## Where cards start

`inbox` sends cards to different first steps. Factory reads each `when`, and the last line is used if nothing else fits.

```toml
[blueprints.software]
inbox = [
  { to = "Building", when = "the change is small and fully spelled out" },
  { to = "Planning" },
]
```

## A variation on another

Use `base` to copy another way of working and change a few settings:

```toml
[blueprints.bugs]
agent = "claude"
base = "software"
labels = ["bug"]

[blueprints.bugs.override.Building]
goal = "Write a test that shows the bug, then fix it."
```

If the file has a mistake, Factory names the line or step and how to fix it. It will not save a file it cannot run.

## Check the file in your editor

Factory publishes a schema for the file, so an editor can suggest settings and flag a mistake as you type. In an editor that reads TOML schemas (VS Code with Even Better TOML, or any editor using Taplo), put this line at the very top of `blueprint.toml`:

```toml
#:schema https://raw.githubusercontent.com/samjoshuva/factory-board/main/schemas/blueprint.schema.json
```

The same folder has `project.schema.json` for `project.toml` and `factory.schema.json` for `.factory/factory.toml`.

A setting whose name starts with `x-` is left alone: Factory keeps it and does not read it, so a later version or another tool can use it. Any other setting Factory does not know is refused, with how to fix it.
