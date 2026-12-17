---
title: Make your first Factory
description: Name your Factory, say where it builds and how you like it done.
group: Getting started
nav: Make your first Factory
---
The first time you open Factory, it fills the window with the steps for making a Factory. A Factory is one board for one scope of work, named after it, such as "Issue tracker factory". The steps are listed on the left. You can go back to an earlier step without losing what you entered.

Nothing is written to your computer until the last step. If you close the app part way, your draft is kept. **Discard** removes it.

1. **Start.** Press **From scratch**.
2. **Home.** Choose the folder on this computer that will hold the Factory's own files. They go in a `.factory` folder there. No account is needed, and Git is optional.
3. **Factory.** Give it a name and a short description. Then choose the folder it builds in and say, in a sentence, what that folder owns. The folder can use Git or not.
4. **Workflow.** Pick a ready-made way of working. **Software** (a reported bug is triaged, planned, fixed, proved, reviewed and merged) and **SEO article** are included. Using one costs nothing and runs no agent.
5. **Source.** Choose **None**: you write the work in on the board. You can add a Source later in **Settings**.
6. **Review and create.** Factory shows every file it will write, in full, and every command your phases will run. Read them, then press **Create the Factory**.

Creating writes the Factory's files into the home folder and the Codebase file and skills into the folder it builds in. Commands you read in the review are allowed to run, as if you had allowed each one yourself. If a file changed on disk after you read it, Factory refuses and asks you to read it again. Nothing is committed for you.

When it is done, you land on the new Factory's board.

## Open a Factory someone already made

On **Start**, pick **Link a home that already holds a Factory**: choose the repo checkout or folder that has a `.factory` folder in it, then press **Link it**. If it has none, Factory says so and nothing is started.

The name, description, Codebases, Workflow and Source fill in from the Factory's own file. You still go through each step. The Codebases need a folder each on this computer, because the folders in the file belong to the machine that made it. Choose where each copy is (clone it first if you have none), and check what each one owns.

The review shows the Workflow's commands, as always. **Create the Factory** opens it and writes only what the home does not have yet: the Factory file and Workflow file already there are never replaced.

## Use a folder on this computer

If the folder uses Git, each card works in its own copy on its own branch. If it does not, each card gets its own folder next to yours, and your files are read but not changed.

To use a different folder later, open **Settings** and press **Choose a folder**.

## Connect a GitHub repo

1. Open **Settings** and press **Choose a repo**.
2. Sign in. If you already ran `gh auth login`, Factory uses that.
3. Pick a repo from the list. You need write access to it.
4. Use a copy already on your Mac, press **Choose folder...** to find one, or let Factory make a new copy.

**Sign in with GitHub** is a second way to sign in, without the GitHub CLI login. It asks for a Client ID from an OAuth App you create on GitHub. In GitHub, go to **Settings**, **Developer settings**, **OAuth Apps**, make one, tick **Enable Device Flow**, and paste its Client ID into Factory. The GitHub CLI must still be installed.

## Say how you work in your own words

If a folder has no way of working yet, the **How you work** page asks for it. Write it the way you would tell a new colleague. For example:

> Anything bigger than a typo gets a short plan that I read first. It is done when the tests pass. I look at it before it is merged.

Press **Draft how I work**. An agent reads your project and writes the steps. It takes about a minute, counts as one agent run on your Claude account, and changes nothing.

To skip this, start from a ready-made way of working. **Software** (a reported bug is triaged, planned, fixed, proved, reviewed and merged) and **SEO article** are included, and using one costs nothing.

## Read it back

For a way of working you drafted, Factory shows what it understood in plain sentences. You can also see it as a diagram, or look at the files.

- If something is wrong, write it in **Say what to change**.
- When it is right, press **Use this**.

Nothing is saved in your project until you press **Use this**. After that you will find:

| File | What it holds |
| --- | --- |
| `.factory/factory.toml` | The Factory: its name, description and Codebases |
| `.factory/workflow.toml` | The steps your work goes through |
| `project.toml` | The Codebase file: your tests, limits and proof. Git projects only |
| `.claude/skills` | Written instructions the agents follow |

Factory does not commit these files for you. Commit them if you want to share them with your team.

Next, [give it a first task](/docs/first-task).
