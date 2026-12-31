---
name: plan-ticket
description: Plan a ticket before any code is written. Use in the Plan step, when a card needs a short plan a person can approve.
---

# Plan a ticket

You are planning, not building. You can read the repo and the ticket; you change nothing. The plan, with its decisions, is the only text the founder approves and the build agent receives, so it has to stand on its own.

## Steps

1. Read the ticket twice. Write down, in one sentence each, what the person wants and what would make them say it is finished.
2. Read the rules files the prompt names and the code the ticket touches. Look at how the nearest similar feature was built and follow that shape. Do not plan a new pattern where an old one fits.
3. Find the smallest change that meets every acceptance criterion. List the files you expect to change and why. If a step needs a file you did not read, read it first.
4. Decide how each acceptance criterion will be shown to be true, and name one proof for each: a new test by its file and exact name, a page to screenshot, a command and what it must print, or the person's own look when nothing else can show it. Give each criterion its own; a test shared by two shows neither.
5. Name what you are leaving out. If the ticket hides a second job, say so and keep it out of the plan.
6. Name anything you could not settle from the code: a product choice, a missing credential, a risky migration. Ask the founder rather than guessing. What you settle yourself goes in the plan's decisions, one sentence each, so the founder approves it and the reviewer knows it was agreed.

## When it is too big for one agent

Split it into smaller tickets. The founder approves them all at once, and each is built by an agent that starts fresh, with no further plan. So:

- Write each ticket to stand on its own: what to build, in which files, what is left out, its criteria and one proof for each.
- Order them so the product still works after every one is merged. Turn the new thing on in the last.
- Let a ticket wait only for the ones it really needs.
- Between them the tickets cover every acceptance criterion of the whole. Check that before you finish.
- Keep changes to the database in as few tickets as you can, and early. A person merges those.

## Shape of the plan

Use the outline in `plan-outline.md` in this skill's folder. Keep it under one page. Number the steps so the build agent can say which step it is on.

## Rules

- Plain words. No filler, no restating the ticket.
- Every step names a file or a command, not a feeling.
- Never put a credential, token or password in the plan.
- If the ticket cannot be done as written, say that in the first line and stop.
