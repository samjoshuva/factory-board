---
title: Make your first Factory
description: Name your Factory, say where it builds and how you like it done.
group: Getting started
nav: Make your first Factory
---
The first time you open Factory, it looks for Claude Code on your computer. If it is installed and signed in, there is nothing to do. If not, Factory shows the one command to run in a terminal and goes on by itself once it worked. Press **Do this later** to go on without it; no work can run until it is ready. Factory never installs Claude Code or signs in for you.

You can also sign in to GitHub on that screen, under **On this computer**. Do it before you choose a folder and the issues of its repo are filled in as the Source. Codex and OpenCode are named when they are found, but Factory cannot use them yet.

Then it asks for one thing: your project folder.

1. Press **Choose folder** and pick your project. Everything else is filled in from it.
2. Go through the short steps: **Project**, **Blueprint** and **Source**. Press **Continue** to keep what is there, or change it first. Press **Skip to review** to keep the rest as it is.
3. Read the last step, then press **Create the Factory**.

The Factory is named after the folder, keeps its files in it, and uses the **Software** Template. If the folder is a copy of a GitHub repo and you are signed in, work comes from that repo's issues; otherwise you write work in on the board. A folder that already holds a Factory is opened instead, as described below.

Under **Other ways to start** you can start with several folders or a GitHub repo that is not on your computer yet (the Template and the Source are still filled in), open a Factory someone already made, or import a Bundle.

A Factory is one board for one scope of work, named after it, such as "Issue tracker factory". The steps are listed on the left. You can go back to an earlier step without losing what you entered.

Nothing is written to your computer until the last step. If you close the app part way, your draft is kept. **Discard** removes it.

## The steps

1. **Project.** Check the Factory's name and the Codebases it builds in. One folder is enough. To add more, press **Add a folder** or **Add a GitHub repo**. For a repo, pick it from the list of your repos. Factory looks for its copy on this computer and uses it, or you can use another folder, or **Clone** it when there is none. Then press **Add** on the repo. A clone that stops part way says why in plain words, and you can retry or clone somewhere else. A folder can use Git or not.

   With two or more Codebases, each needs a name and a sentence on what it owns, such as "The React app: screens and styles.", because work is sent to the Codebase whose sentence fits. Press **Draft what each owns** and an agent reads the folders, read-only, and writes the sentences for you. Edit them as you like: a sentence you wrote is never replaced.

   Under **More options** you can add a description, and choose where the Factory's own files live. They go in a `.factory` folder in your first folder. Press **Put them elsewhere** to pick another place:
   - **This machine.** Any folder here. No account needed, and Git is optional.
   - **A repo I already have on GitHub.** Sign in right there, then pick it from a searchable list of your repos. Repos that are archived, or that you can only read, are marked with the reason and cannot be picked. A copy already on this computer is chosen for you; with none, you can clone one or choose its folder.
   - **A new repo on GitHub.** Pick a folder for it, name the repo (the folder's name is suggested) and say whether it is private. A name you already use on GitHub is refused at once, with the way out.
2. **Blueprint.** These are the steps each piece of work takes. **Software** (a reported bug is triaged, planned, fixed, proved, reviewed and merged) is included. Using it costs nothing and runs no agent.

   Or open **Say how you work in your own words instead**, write it down and press **Draft it**. Claude Code reads every folder the Factory builds in (read-only, from a throwaway copy of each Git folder's base branch, or the folder itself without Git). It drafts the Blueprint, the instructions for the Orchestrator, and a Codebase file (`project.toml`) for each folder that has none. A Codebase file you already have is left alone. To change one, say so: "also run the e2e tests in the API". Skills it writes are copied into every folder. It takes about a minute, counts as one agent run, and writes nothing. If something is wrong, write it under **What is wrong with it?** and press **Draft again**; the draft is changed, not started over. Picking a Template instead drops the drafted one. You read every drafted file and command in full on the last step.
3. **Source.** Choose where work comes from.
   - **GitHub issues.** Pick the repo of each Codebase from a searchable list of your repos; a Codebase that came from a GitHub repo already has it chosen. Issues are read from every one of those repos, and from one more repo that holds only issues if you choose it (choose **No repo** to leave it out). If you are signed out or the list cannot load, you type `owner/name` instead. Each card says which repo its issue is in, and changes to it go back to that repo.
   - **dpaperwork.** Press **Sign in with dpaperwork**, let Factory in on the page that opens, pick a Project and press **Connect dpaperwork**. The sign-in is kept in your system's password store and never saved in the draft.
   - **None.** You write the work in on the board.

   Jira, Linear and GitHub Projects are planned. You can change the Source later in **Settings**.
4. **Review and create.** Factory shows every file it will write, in full, and every command your delivery will run. Read them, then press **Create the Factory**.

Creating writes the Factory's files into the home folder and the Codebase file and skills into the folder it builds in. Commands you read in the review are allowed to run, as if you had allowed each one yourself. If a file changed on disk after you read it, Factory refuses and asks you to read it again. Nothing is created on GitHub before you press Create. For a new repo, Create makes it and pushes the files as its first commit. For an existing repo, Create opens a pull request with the files; it never pushes the repo's default branch, and the Factory works from the local files while the pull request waits to be merged. If GitHub fails after the files are written, the Factory still works and says why the files are not on GitHub yet. Without GitHub, nothing is committed for you.

When it is done, you land on the new Factory's board.

## Open a Factory someone already made

On the first screen, open **Other ways to start** and pick **Open a Factory someone already made**: choose the repo checkout or folder that has a `.factory` folder in it, then press **Link it**. If it has none, Factory says so and nothing is started.

The name, description, Codebases, Blueprint and Source fill in from the Factory's own file. You still go through each step. The Codebases need a folder each on this computer, because the folders in the file belong to the machine that made it. Choose where each copy is (clone it first if you have none), and check what each one owns.

The review shows the Blueprint's commands, as always. **Create the Factory** opens it and writes only what the home does not have yet: the Factory file and Blueprint file already there are never replaced.

## Start from a Bundle

A Bundle is one text file. It can carry a whole Factory (its name, description, Codebases with what each owns, Source, Blueprint, skills and instructions) or only a Blueprint, as files shared before this did.

1. On the first screen, open **Other ways to start** and press **Choose a Bundle**, then choose the file or paste its text.
2. Read what is in it. Factory shows the Factory, every step, every command, every skill and every instruction before anything is added. Commands show as not approved.
3. If it has skills or instructions, tick that you have read them, then press **Start from this Factory**.

Reading a Bundle writes nothing. It fills in your draft: the name, description, what each Codebase owns and the Source. A Bundle does not carry folders, because folders belong to one computer, so press **Choose its folder** on each Codebase. You can still change anything, or pick a Template instead of the Bundle's Blueprint.

A skill or instruction that is already in your Factory or a Codebase is never replaced. Yours is kept, the review says so, and the Bundle's copy is left out.

### Share your own Factory

Open **Settings**, find **Share this Factory** and press **Export as a Bundle**. You get one file with the Factory's name, Codebases, Source, Blueprint, skills and instructions. It holds no folders and no passwords. Read it before you send it. Whoever imports it reads everything first, and what they get is the same Factory.

## Several Factories

You can have as many Factories as you have scopes of work, for example an issue tracker and an SEO pipeline. Each keeps its own cards, Blueprints, Source and Orchestrator. Nothing is shared.

- The name of the open Factory sits at the top left of the window. Press it to see the others and open one. The board you were looking at is replaced by the other Factory's.
- Choose **New factory** in that list, or in the command palette, to open the steps above at any time. Your draft is kept if you leave part way.
- Factory remembers which one was open and opens it again next time.
- Only the open Factory pulls from its Source and runs work. When you switch, the new one pulls at once. You cannot switch while work is running in the open Factory. Wait for it to finish or stop it first.
- To take a Factory off the app, open the Factory name at the top, choose **Remove this Factory** and confirm. Its board goes: the cards, their runs and their proof. Your folders, repos, branches and pull requests stay, and so does the work it read from GitHub or dpaperwork. It is not offered for the only Factory, and not while work is running. If a dpaperwork sign-in was made for it, revoke it in dpaperwork under Settings, MCP.

## Use a folder on this computer

If the folder uses Git, each card works in its own copy on its own branch. If it does not, each card gets its own folder next to yours, and your files are read but not changed.

To use a different folder later, open **Settings** and press **Choose a folder**.

## Connect a GitHub repo

1. Open **Settings** and press **Choose a repo**.
2. Sign in. If you already ran `gh auth login`, Factory uses that.
3. Pick a repo from the list. You need write access to it.
4. Use a copy already on your computer, press **Choose folder...** to find one, or let Factory make a new copy.

**Sign in with GitHub** is a second way to sign in, without the GitHub CLI login. It asks for a Client ID from an OAuth App you create on GitHub. In GitHub, go to **Settings**, **Developer settings**, **OAuth Apps**, make one, tick **Enable Device Flow**, and paste its Client ID into Factory. The GitHub CLI must still be installed.

## Change how you work later

A new Factory already has a way of working: the Template you chose, or the one drafted from your words. To change it, open **Blueprint** and write what should be different in the box at the bottom. For example:

> Anything bigger than a typo gets a short plan that I read first. It is done when the tests pass. I look at it before it is merged.

An agent reads your project and drafts the change. It takes about a minute, counts as one agent run on your Claude account, and changes nothing. You read the change as a list of steps or the files. If something is wrong, say so in the same box. When it is right, press **Use this**.

Nothing is saved in your project until you press **Use this**. After that you will find:

| File | What it holds |
| --- | --- |
| `.factory/factory.toml` | The Factory: its name, description and Codebases |
| `.factory/blueprint.toml` | The steps your work goes through |
| `project.toml` | The Codebase file: your tests, limits and proof. Git projects only |
| `.claude/skills` | Written instructions the agents follow |

Factory does not commit these files for you. Commit them if you want to share them with your team.

Next, [give it a first task](/docs/first-task).
