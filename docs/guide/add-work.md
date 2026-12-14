---
title: Add work
description: Write tasks yourself, or bring them in from GitHub issues.
group: Daily work
---
## Write a task

Press `c` anywhere, write what needs doing, and press Enter to start. **Save for later** keeps it in the Inbox without starting it.

If you paste something longer, the first line becomes the title.

## Say what done means

A card can carry a list of things that must be true when it is finished. Factory calls these **acceptance criteria**, and it tries to prove each one.

Open a card in the Inbox and press **Promote to ticket** to write them, one per line. This is optional, but the proof is better when they are clear. "The export has a row for every invoice" can be checked. "The export is good" cannot.

## Bring in GitHub issues

Factory imports issues labelled `inbox`, and takes the label off once the card exists. To change that, open the sync row at the bottom of the sidebar and press **Choose which issues to import**. You can pick other labels, or all open issues. Those two options change nothing on GitHub.

If an issue has a heading that says "Acceptance criteria" with a list under it, Factory reads the list.

Closing an issue on GitHub moves its card to Done. Finishing a card closes its issue.

Cards you write before you connect a repo are numbered `L-1`, `L-2` and so on. They stay on your Mac.

## Work that depends on other work

Factory follows the links you set between issues on GitHub.

- If an issue is **blocked by** another, its card cannot start until that one is closed.
- If an issue has **sub-issues**, it shows up in **Specs** with how many are done.
