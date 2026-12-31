---
title: Skills and the retro
description: Teach agents how you do things, and let Factory suggest better rules.
group: Make it yours
nav: Skills and retro
---
## Skills

A skill is a page of written instructions for one kind of job, such as how you write release notes. It lives in your project under `.claude/skills`, so it can be shared with your team.

Open **Skills** in the sidebar to:

- Write a new one.
- See which steps use it.

Then name it in a step, with `skills = ["release-notes"]`, or ask for it in **Blueprint**. Each run is given the whole skill, so you do not depend on the agent finding it.

A card keeps the version it started with. If you edit a skill, cards already under way do not change until you move them to the newer version.

## The retro

When the same thing goes wrong on two cards, Factory looks for one change that stops it happening again. It counts failed checks and proofs, what the reviewer found, actions the guard refused, work you sent back and merges GitHub refused. Counting is free. A retro is a paid run, so at most one starts a day. Every two weeks it also looks at what happened only once. To start one sooner, press **Run retro now**.

A retro is about one mistake and proposes at most one change, to one file:

- a skill, or a new skill for one of your steps;
- the Codebase file: its checks, services, worktree commands or proof.

It waits under **Needs you** with the mistake in one sentence, the cards it happened on and the exact lines that would change. Press **Approve** or **Reject**. Nothing changes until you approve.

An approved change becomes an ordinary card. Factory writes the text you approved, word for word, and the card is checked, reviewed and merged like any other. In a folder without Git, the file is changed at once.

A change you reject is not proposed again. Factory also never shows you one that holds a secret, gives an agent a permission or gets round a safety rule. If no change would help, the retro says so and there is nothing for you to do.

### Whether it helped

Once ten more cards are delivered, the retro's page compares them with the ten before the change: how many met the mistake, how many passed the checks the first time, and how often a card stopped for you.

| It says | When |
| --- | --- |
| Keep | The mistake happens less, and neither of the other two got worse |
| Revert | The mistake happens as often or more, or one of the others got worse. Taking the change back is proposed to you like any other |
| Not enough data | No card since could have met the mistake |

Ten cards is a small number, so the figures are shown beside the word.
