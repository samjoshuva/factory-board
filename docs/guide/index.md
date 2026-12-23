---
title: What Factory is
description: A desktop app that gets work done your way, and shows you proof before you accept it.
group: Getting started
nav: Overview
---
dpaperwork Factory is a desktop app for handing work to AI agents without losing track of it. You say what needs doing and how you like it done. An agent does the work, Factory checks the result, and it comes back to you with proof.

![The Factory board, with a column for each step and a card for each piece of work.](/img/board-light.webp)

## How a piece of work moves

Each piece of work is a **card**. A card moves through the steps you chose. For software, the ready-made steps are:

1. **Plan.** An agent reads your project and writes a short plan. You approve it or send it back.
2. **Build.** An agent makes the change in a separate copy of your project.
3. **Checks.** Factory runs your tests, takes before and after screenshots or measurements, and has a second agent read the change.
4. **Review.** You look at the evidence and decide.
5. **Done.** The change goes in once you merge it, unless you let Factory merge what is fully proved.

You write the first two, and can rename, add or remove them. Factory adds the rest. Writing an article, for example, is Draft, then your review, then saving the file.

## What it does not do

- It never approves a plan for you. It merges by itself only if you turn that on, and no agent can.
- It does not need GitHub, or Git. Any folder works.
- It has no server of its own. It runs on your computer, with your own accounts.

Factory is open source under Apache 2.0. [The code is on GitHub](https://github.com/samjoshuva/factory-board).

## What beta means

Factory works, and some things will break or change between versions. It runs on Macs with Apple silicon, Windows 11 and Ubuntu 24.04 or later. The Windows and Ubuntu versions are new and less tried, so please [report what breaks](https://github.com/samjoshuva/factory-board/issues/new). It uses Claude Code today, and other AI providers are coming soon.

## Where to start

[Install Factory](/docs/install), then [make your first Factory](/docs/set-up). If you want to look before you install, [try the demo](/#demo).
