---
title: Add work
description: Write tasks yourself, or bring them in from GitHub issues or dpaperwork Tasks.
group: Daily work
---
## Write a task

Press `c` or `Cmd+K` (`Ctrl+K` on Windows and Ubuntu) anywhere, or click the search bar at the top, and write what needs doing. Press Enter on **Start on** to begin. **Save for later** keeps it in the Inbox without starting it.

If what you write is longer than a title, its start becomes the title and the whole text goes on the card.

## Say what done means

A card can carry a list of things that must be true when it is finished. Factory calls these **acceptance criteria**, and it tries to prove each one.

Open a card in the Inbox and press **Promote to ticket** to write them, one per line. This is optional, but the proof is better when they are clear. "The export has a row for every invoice" can be checked. "The export is good" cannot.

## Bring in GitHub issues

Factory imports issues labelled `inbox`, and takes the label off once the card exists. To change that, open the sync row at the bottom of the sidebar and press **Choose which issues to take**. You can pick other labels, or all open issues. Those two options change nothing on GitHub.

If an issue has a heading that says "Acceptance criteria" with a list under it, Factory reads the list.

Closing an issue on GitHub moves its card to Done. Finishing a card closes its issue.

Cards you write before you connect a repo are numbered `L-1`, `L-2` and so on. They stay on your computer.

## Bring in dpaperwork Tasks

[Work from dpaperwork Tasks](/docs/dpaperwork) sets this up from the start.

Cards can come from one Project in [dpaperwork](https://dpaperwork.in) in place of GitHub issues. Open the sync row at the bottom of the sidebar and press **Where work comes from**, then choose **dpaperwork Tasks**.

1. In dpaperwork, open **Settings**, then **MCP**. Copy the address and create a token.
2. Paste both into Factory and press **Show Projects**.
3. Pick the Project and press **Connect**.

The token is kept in your system's password store. Factory takes the Tasks labelled `factory`. To change that, open the sync row and press **Choose which Tasks to take**: other labels, all open Tasks, or the Tasks assigned to you. Tasks assigned to Automation are never taken. A Task with acceptance criteria or a checklist arrives ready to build.

As a card moves, Factory writes the Task's status. When the card is done it marks the Task done and posts the result on it: what was done, what was proved, and a link if there is one. You can turn either off in **Where work comes from**.

Branches and pull requests stay with your GitHub repo if you have one connected. If you have none, everything still works on your computer.

If a Task is deleted, or stops matching what you chose to take, its card stays and asks what to do: keep it on the board, or delete it.

## Work that depends on other work

Factory follows the links you set between issues on GitHub, or between Tasks.

- If one is **blocked by** another, its card cannot start until that one is closed.
- If one has **sub-issues** or subtasks, it shows up in **Specs** with how many are done. Subtasks come in with their parent. You can [build them all in one go](/docs/build#build-a-whole-piece-of-work).
