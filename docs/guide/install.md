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

You need to do this again after you download a new version. Factory does not update itself yet.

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

Next, [set up your project](/docs/set-up).

## Updates

Factory looks at its website for a newer build. When there is one, **Update available** appears in the sidebar. Press it, then **Install and restart**. Your board stays as it was. You can also look yourself in Settings, under Claude Code and browser.
