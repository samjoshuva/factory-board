---
title: Install Factory
description: Download the app for Mac, Windows or Ubuntu, get past the first warning, and sign in to the tools it uses.
group: Getting started
nav: Install
---
## What you need

- A Mac with Apple silicon, or an Intel or AMD computer with Windows 11 or Ubuntu 24.04 or later.
- [Claude Code](https://code.claude.com/docs/en/setup), installed and signed in with your own account.
- On Windows, [Git for Windows](https://gitforwindows.org), even if your work is not in Git. Factory runs commands with it.
- Git and the [GitHub CLI](https://cli.github.com), only if your work is in a GitHub repo.

## Download the app

[Download Factory](/#download) and take the file for your computer. There is no sign-up.

| System | File | How to install it |
| --- | --- | --- |
| Mac | Ends in `.dmg` | Open it and drag Factory to Applications |
| Windows | Ends in `setup.exe` | Open it and follow the steps |
| Ubuntu | Ends in `.deb` | Run the command below in the folder you saved it to |

```bash
sudo apt install ./Factory_*_amd64.deb
```

The Windows and Ubuntu versions are new and less tried than the Mac one.

## Open it the first time

Apple and Microsoft have not checked the beta, so macOS and Windows stop it once.

### On a Mac

1. Open Factory, then close the message.
2. Open **System Settings**, then **Privacy & Security**.
3. Press **Open Anyway** next to Factory.

### On Windows

1. In the message that Windows protected your PC, press **More info**.
2. Press **Run anyway**.

You only need to do this for the first download. Later versions arrive through Factory itself, see [Keep Factory up to date](#keep-factory-up-to-date).

## Keep Factory up to date

Factory looks for a newer version when it opens and about once a day. It needs no GitHub sign-in. When one is out, a notice at the top of the window says which version and what changed.

- **Install and restart** downloads it, checks that it is signed, and restarts Factory. Ubuntu asks for your password first.
- If a build, a Checks run or the Orchestrator is working, the button says **Install after the current work finishes**. Factory downloads the update, waits, and restarts by itself when the work is done. It never restarts in the middle of work.
- **Not now** hides the notice for that version. It comes back when a newer version is out.

**Settings**, then **Claude Code and browser**, shows the version you have, when Factory last looked, and **Check now**. If a check or an install fails, Factory says what happened and that nothing changed. Your copy keeps working as it was.

## Sign in to Claude Code

Factory checks this when you first open it and shows you what to run. You can also do it now: open a terminal, run this once and follow your browser.

```bash
claude auth login
```

Factory uses the Claude Code on your computer, signed in as you. It never sells you model access, and it never sees your password.

## Where work runs

Work runs directly on your computer, with your own access. There is nothing more to install. If you would rather keep agents apart from your files, you can [use a Docker sandbox](/docs/project-settings#where-work-runs).

## Sign in to GitHub

Skip this if you are not using a GitHub repo.

```bash
gh auth login
```

You can also sign in from inside Factory. See [Connect a GitHub repo](/docs/set-up#connect-a-github-repo).

Next, [make your first Factory](/docs/set-up).
