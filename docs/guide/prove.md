---
title: Prove
description: How Factory checks finished work before it asks you to look.
group: Daily work
---
An agent saying "done" is not proof. Factory checks the work itself, in this order.

![A card's proof, with screenshots from before and after the change.](/img/proof-light.webp)

1. **Checks.** Your own commands, such as your tests. The first failure stops the rest.
2. **Proof.** What the plan named for each thing you asked for.
3. **Reviewer.** One fresh agent, which only reads, looks at the change and its proof. For each thing you asked for it says **Shown**, **Wrong** or **Not shown**, with the reason. Then it lists anything else that is wrong.

The reviewer can only hold work back. It can never pass something that failed a check.

- **Wrong** sends the card back to be fixed.
- **Not shown** means nothing looks wrong, but nothing proves it either. The card goes on to your review marked "not proved", and Factory never merges it by itself.

Which of these run depends on your steps. The ready-made Software way of working uses all three.

## The kinds of proof

- **Test** runs the one test the plan names, on its own: first against the old version, where it must fail, and then with the change, where it must pass. If it could not even load in the old version, the proof says so, because that failure shows nothing.
- **Screenshot** shows the same page before and after the change, in light and dark.
- **Command** runs one command with the change in place and keeps what it printed. Use it for a figure, a generated file or work that is not code. A command that names a shared or production database is never run.
- **You** captures nothing. You look at it at review.

Each thing you asked for has its own proof, and the reviewer reads that one and not the others.

Screenshots use a browser that Factory downloads once. Install it from the Orchestrator's settings (the Orchestrator panel, then the gear). You tell Factory how to start your app in [Project settings](/docs/project-settings#proof).

## When something fails

What happens next depends on whose fault it is.

- **The work.** A check fails, a test fails with the change, or the reviewer says something is wrong. The card goes back to the build with the reason and tries again, twice by default. If the same thing fails twice in a row, it stops and asks you, because another try is unlikely to help.
- **The setup.** A program or recipe is missing, a database is not running, or a check already fails without the change. The card stops and shows the fix, and no try is used up. Fix it, then press **Run the Checks again**.
- **Nothing is wrong, but something is not shown.** The card goes on to your review marked "not proved".

## Problems and notes

The reviewer sends the card back only for something that has to be fixed: the change does something wrong, something you asked for is missing, or the only test of a behaviour would still pass with it broken. Anything smaller, such as a test it would like added, is marked **Note**. Notes stay on the card for you to read and do not stop it.

The builder is told these rules before it starts. When a card comes back for another review, the reviewer is given what it asked for last time and what you overrode. It checks those, and still stops a new fault in what the product does, but a new complaint about tests is only a note. A card you started without a written plan is not asked for a test for every item: wording or layout can be shown by naming the file and line.

## When you disagree

You can overrule the reviewer on a criterion, a `check` line or the whole review. When the reviewer is what stopped the card, press **Override the reviewer** at the top of the card. For one criterion or line, open the **Proof** tab and press **Override** next to it. Write why, and press **Override with note**. Your note is kept on the card. Once nothing else is open, the card goes on as if the check had passed.

Where your project lets Factory open pull requests, a card that passes goes to Review by itself, and the pull request lists what was not proved. Otherwise press **Send to review** when you are satisfied. If some criteria are not proved, the button says **Send to review anyway**.
