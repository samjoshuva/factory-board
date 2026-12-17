---
title: Install Factory
description: Download the app, get past the macOS warning, and sign in to the tools it uses.
group: Getting started
nav: Install
---
## What you need

- A Mac with Apple silicon.
- [Claude Code](https://code.claude.com/docs/en/setup), installed and signed in with your own account.
- [Node.js](https://nodejs.org), if you want Factory to run your project's tests.
- Git and the [GitHub CLI](https://cli.github.com), only if your work is in a GitHub repo.

## Download the app

[Download Factory](/#download), open the file, and drag Factory to Applications. There is no sign-up.

## Open it the first time

Apple has not checked the beta, so macOS will stop it once.

1. Open Factory, then close the message.
2. Open **System Settings**, then **Privacy & Security**.
3. Press **Open Anyway** next to Factory.

You only need to do this for the first download. Later versions arrive through Factory itself, see [Keep Factory up to date](#keep-factory-up-to-date).

## Keep Factory up to date

Factory looks for a newer version when it opens and about once a day. It needs no GitHub sign-in. When one is out, a notice at the top of the window says which version and what changed.

- **Install and restart** downloads it, checks that it is signed, and restarts Factory.
- If a build, a Proving run or the Orchestrator is working, the button says **Install after the current work finishes**. Factory downloads the update, waits, and restarts by itself when the work is done. It never restarts in the middle of work.
- **Not now** hides the notice for that version. It comes back when a newer version is out.

**Settings**, then **Claude Code and browser**, shows the version you have, when Factory last looked, and **Check now**. If a check or an install fails, Factory says what happened and that nothing changed. Your copy keeps working as it was.

## Sign in to Claude Code

Open Terminal and run this once. Follow what it says to sign in.

```bash
claude
```

Factory uses the Claude Code on your Mac, signed in as you. It never sells you model access, and it never sees your password.

## Add the sandbox

Factory runs your project's tests inside a sandbox, which limits what they can read and reach. Without it, tests do not run. Install it once:

```bash
npm install -g @anthropic-ai/sandbox-runtime@0.0.83
```

You can skip this if your work has no tests to run, such as writing.

## Sign in to GitHub

Skip this if you are not using a GitHub repo.

```bash
gh auth login
```

You can also sign in from inside Factory. See [Connect a GitHub repo](/docs/set-up#connect-a-github-repo).

Next, [make your first Factory](/docs/set-up).
