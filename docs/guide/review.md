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

If GitHub finds conflicts with your main branch, press **Fix merge conflicts**, on the card or on its row in Morning review. The agent merges your main branch into its work, the card is proved again and comes back to Review. Then update the pull request and merge.

If you merge or close the pull request on GitHub, the card follows.

## With Git and no GitHub

Press **Merge**. Factory merges the card's branch into your main branch on this Mac. Nothing is uploaded. If the two do not fit together, nothing changes and the card tells you why.

## With a plain folder

Choose where the finished files should go and press **Save to folder**. If a file there would be replaced, Factory lists it and asks first.

Each card keeps its **Earlier versions**. Press **Restore** to go back to one. The current version is kept too, so nothing is lost.

## Send it back

Press **Request changes** and write what is wrong. With GitHub, review comments from your team are included. The same agent picks it up, the work is proved again, and you update the pull request.

When the work was [built as a whole](/docs/build#build-a-whole-piece-of-work), press **Send back** in its list of tickets instead, tick the tickets your note is for, and write it. Only those run again.

## Changes that need a second look

Some files can do more harm than others, such as database migrations, sign-in code, and Factory's own rules. If a change touches them, press **Approve gated paths** before you merge. You choose which files count in [Project settings](/docs/project-settings#files-that-need-approval).

## Steps only you can do

A way of working can include something a person has to do, such as calling a client. It appears as **Your task**. Press **Mark done** when you have done it.
