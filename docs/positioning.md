# Positioning

How we talk about dpaperwork Factory on the website, in the README and anywhere public. Decided with the founder on 2026-12-14. Words for the app itself are fixed in `GLOSSARY.md`.

## Name

**dpaperwork Factory** in the first mention on any page, in titles and in anything a search engine reads. "Factory" alone is fine after that. In the app it stays "Factory".

Never use "Factory" alone as the public brand: Factory.ai sells coding agents and calls itself a software factory.

## One line

**Work done your way, with proof.**

Support line: Say how you work in plain words. Agents do the work, prove it, and stop where you want to decide.

## Who it is for

1. Founders of small software agencies who already use Claude Code and spend their day checking what it did.
2. Solo founders running their own products.
3. People with repeatable work that is not code, such as articles, once the software case is clear.

Not for large engineering teams, or anyone who wants a hosted service. It runs on one person's computer.

## The problem

Agents are quick to start and slow to trust. The person ends up watching terminals, re-reading changes to see if they work, and answering questions at the wrong moment. Running more agents makes it worse.

## Why this and not another agent board

Many boards run coding agents side by side in separate worktrees. We do not lead with that. These are the differences, in order:

| What we say | What makes it true |
| --- | --- |
| It follows your process | You describe how you work in words. Factory drafts the steps and checks, and writes nothing until you accept. |
| It shows proof | Each criterion is judged against a test, a before and after screenshot or a measurement. What is not proved says so. |
| It stops where you decide | You choose the approvals. Merging is yours unless you turn on merging what is fully proved. No agent merges. |
| It is not only for code | A plain folder works, with no Git and no GitHub. |

## How it connects to dpaperwork

**Factory does the work. dpaperwork remembers it.**

Factory is complete without dpaperwork. The site mentions dpaperwork once, near the end. Do not say the two are connected until the integration is built (issue 136).

## What we may claim today

- It runs on Mac, Windows and Ubuntu, and uses the person's own Claude Code account.
- It is in beta, and anyone can download it from the site with no sign-up or waitlist. Say "beta", never "early access" or "preview".
- It runs on Macs with Apple silicon, Windows 11 and Ubuntu 24.04 or later (x86_64). Do not claim Intel Macs until a build for them exists. Say that Windows and Ubuntu are new and less tried until people have used them.
- It is open source under Apache-2.0 (ADR 0005), and the code is on GitHub.

## What we do not say

- Customers, numbers of users, hours saved or any result we have not measured.
- "Autonomous", "10x", "AI-powered", "AI employee", or that it replaces developers.
- That another AI provider works today. Say "other AI providers are coming soon" (decided 2026-12-14), and give no date and no provider names.
- Support for Jira or Linear.
- That Factory is only for Claude Code. Claude Code is what it runs today, so keep it out of the headline and the page title.
- That your code never leaves your computer. Claude Code sends what it reads to Anthropic, and pull requests go to GitHub.

## Voice

Plain and exact. Say what happens, then stop. Short words over clever ones. No em dashes, no emoji.
