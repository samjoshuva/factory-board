---
title: Troubleshooting
description: What to do when something does not move.
group: Reference
---
If you use the Orchestrator and are not sure why work has stopped, press **What is stuck?** in the Orchestrator panel. It lists each stopped card and the reason.

## My computer will not open Factory

On a Mac, open **System Settings**, then **Privacy & Security**, and press **Open Anyway**. On Windows, press **More info**, then **Run anyway**. The [install page](/docs/install#open-it-the-first-time) has the steps.

## No check will run

If you chose a Docker sandbox, the smaller sandbox your checks run in is probably missing. Install it, then press **Run the Checks again**:

```bash
npm install -g @anthropic-ai/sandbox-runtime@0.0.83
```

## The card says Environment problem

Something on your computer is missing or not running. The card says what. If it is a database, add it to [`[[services]]`](/docs/project-settings#things-that-must-be-running) so Factory can start it.

## The Checks say the work is not committed

The agent left changes it did not commit. The card goes back to the build with that message, and you do not need to do anything.

## Screenshots are not taken

Install the screenshot browser from the Orchestrator's settings (the Orchestrator panel, then the gear). Then check that your project has [a screenshot recipe](/docs/project-settings#proof).

## My GitHub issues do not appear

Only issues labelled `inbox` are imported at first. Press **Choose which issues to take** to change that. The sync row in the sidebar shows when it last worked, and the reason if it failed.

## My dpaperwork Tasks do not appear

Only Tasks labelled `factory` are taken at first. Press **Choose which Tasks to take** to change that. If the sync row says the token was refused, create a new one in dpaperwork and paste it in **Where work comes from**.

## A card says Blocked

Its issue or Task is blocked by another one that is still open. It can start when that one is closed.

## Everything is paused

You have reached your Claude usage limit. Work carries on by itself when it resets. If you have added usage, press **Try now**.

## The Orchestrator has stopped

Open the Orchestrator from the title bar: it says why there. It may have reached its daily limit, or its last run failed. After a failure it tries again by itself. Press **Wake** to try now.

## GitHub refused the merge

The card shows GitHub's reason. Often a rule on the branch needs a review or a passing check first.

## The blueprint file has a problem

The message names the step and the fix. Correct it in **Blueprint**, or ask for the change in words.

## Factory closed while something was running

Nothing is lost. The card is marked as failed with the reason. Open it and press **Resume**.

## Something else is wrong

[Open an issue on GitHub](https://github.com/samjoshuva/factory-board/issues) and say what you did, what you expected and what happened. Issues are public, so leave out passwords and private code.

## Send feedback

Open **Help** (or press `?`, or use the search bar and type "feedback") and press **Send feedback**. Say whether something is wrong or you have an idea, write what happened, and press **Review**. You see the exact title and text before anything is sent. **Send** posts it as an issue on Factory's public repo on GitHub, as you, with your GitHub sign-in, so do not put anything private in it. Factory adds only its version; keys and tokens that look like keys are removed. If you are not signed in to GitHub, it says so and files nothing.
