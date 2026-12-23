---
title: Review and deliver
description: Look at the evidence, then merge it, save it, or send it back.
group: Daily work
---
Nothing is delivered without you. How it is delivered depends on where the work lives.

## With GitHub

1. Press **Open draft pull request**. Factory writes the description from its own records: what was asked, what was proved, the checks, the screenshots, and anything you overruled.
2. Read it in Factory or on GitHub. The pull request gets its own card, and the board draws the tickets it carries inside it.
3. Press **Merge pull request**. Factory asks GitHub in the background, so you can close the card and keep working. A notice says when it is merged, or why GitHub refused. The issue is then closed and the card moves to Done.

If GitHub finds conflicts with your main branch, the card goes back to the agent by itself while the Orchestrator is on. With the Orchestrator off, press **Fix merge conflicts**, on the card or on its row in Morning review. The agent merges your main branch into its work, the card is proved again and comes back to Review. Then update the pull request and merge.

If you merge or close the pull request on GitHub, the card follows.

## Weakened tests

The Checks read the change and flag, on the card:

- deleted test files, or more tests removed than added;
- tests switched off (`skip`, `ignore`) or narrowed to one (`only`);
- edits under `.github/`.

It does not fail the run. It tells you to look, and Factory will not merge the change by itself.

## Let Factory merge

Turn on **Merge when proved** in [Project settings](/docs/project-settings#the-orchestrator) and Factory merges by itself, with the Orchestrator on. It does so only when every check, proof and acceptance criterion passed and a reviewer cleared the work. It works without GitHub too.

These still wait for you, and the card says why:

- a change to gated paths, Factory's own rules or CI files;
- a [weakened test](#weakened-tests);
- a criterion that is not proved, or a card with no criteria;
- several tickets grouped into one pull request;
- a failed check, a requested change or a comment on GitHub;
- a merge GitHub refuses.

No agent can merge.

## With Git and no GitHub

Press **Merge**. Factory merges the card's branch into your main branch on this computer. Nothing is uploaded. If the two do not fit together, nothing changes and the card tells you why.

## With a plain folder

Choose where the finished files should go and press **Save to folder**. If a file there would be replaced, Factory lists it and asks first.

Each card keeps its **Earlier versions**. Press **Restore** to go back to one. The current version is kept too, so nothing is lost.

## Send it back

Press **Request changes** and write what is wrong. With GitHub, review comments from your team are included. The same agent picks it up, the work is proved again, and you update the pull request.

When the work was [built as a whole](/docs/build#build-a-whole-piece-of-work), press **Send back** in its list of tickets instead, tick the tickets your note is for, and write it. Only those run again.

## Changes that need a second look

Some files can do more harm than others, such as database migrations, sign-in code, and Factory's own rules. If a change touches them, press **Approve gated paths** before you merge. You choose which files count in [Project settings](/docs/project-settings#files-that-need-approval).

## Steps only you can do

A way of working can include something a person has to do, such as calling a client: set that step to **You**. It appears as **Your task**. Press **Mark done** when you have done it.
