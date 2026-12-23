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
- Copy in one already installed on your computer.
- See which steps use it.

Then name it in a step, with `skills = ["release-notes"]`, or ask for it in **Blueprint**. Each run is given the whole skill, so you do not depend on the agent finding it.

A card keeps the version it started with. If you edit a skill, cards already under way do not change until you move them to the newer version.

## The retro

Every two weeks, Factory looks back at its own records: what was sent back, what failed, what you denied and where cards waited. It suggests at most five changes. To get one sooner, press **Run retro now**.

Each suggestion names the cards behind it. Approve or reject them one at a time. Approved changes become an ordinary card, with checks and your review like any other.

The next retro looks at whether each change helped. If it did not, it suggests taking it out again.
