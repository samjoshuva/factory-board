---
title: Set up your project
description: Tell Factory where your work is and how you like it done.
group: Getting started
nav: Set up your project
---
Factory asks two questions: where your work is, and how you work.

## Use a folder on this computer

Press **Choose a folder** and pick it. No account is needed.

If the folder uses Git, each card works in its own copy on its own branch. If it does not, each card gets its own folder next to yours, and your files are read but not changed.

## Connect a GitHub repo

1. Press **Choose a repo**.
2. Sign in. If you already ran `gh auth login`, Factory uses that.
3. Pick a repo from the list. You need write access to it.
4. Use a copy already on your Mac, press **Choose folder...** to find one, or let Factory make a new copy.

**Sign in with GitHub** is a second way to sign in, without the GitHub CLI login. It asks for a Client ID from an OAuth App you create on GitHub. In GitHub, go to **Settings**, **Developer settings**, **OAuth Apps**, make one, tick **Enable Device Flow**, and paste its Client ID into Factory. The GitHub CLI must still be installed.

## Say how you work

Write it the way you would tell a new colleague. For example:

> Anything bigger than a typo gets a short plan that I read first. It is done when the tests pass. I look at it before it is merged.

Press **Draft my setup**. An agent reads your project and writes the steps. It takes about a minute, counts as one agent run on your Claude account, and changes nothing.

To skip this, start from a ready-made way of working. **Software** (a reported bug is triaged, planned, fixed, proved, reviewed and merged) and **SEO article** are included, and using one costs nothing.

## Read it back

Factory shows what it understood in plain sentences. You can also see it as a diagram, or look at the files.

- If something is wrong, write it in **Say what to change**.
- When it is right, press **Use this**.

Nothing is saved in your project until you press **Use this**. After that you will find:

| File | What it holds |
| --- | --- |
| `workflow.toml` | The steps your work goes through |
| `project.toml` | The Codebase file: your tests, limits and proof. Git projects only |
| `.claude/skills` | Written instructions the agents follow |

Factory does not commit these files for you. Commit them if you want to share them with your team.

Next, [give it a first task](/docs/first-task).
