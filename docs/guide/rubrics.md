---
title: What the checkers look for
description: Change what the criteria judge, the reviewer and the retro look for, in files in your project.
group: Make it yours
nav: Rubrics
---
Three agents read your work and say what they think: the **criteria judge** (does the evidence show each acceptance criterion), the **reviewer** (is the change wrong or incomplete) and the **retro** (what keeps going wrong). What each one looks for is written in a file in your project, under `.claude/rubrics`. Factory ships a default for each. The Software template writes them into your project so you can read and change them. With no file, Factory uses its default.

| File | Steers | Settings at the top |
|---|---|---|
| `judge.md` | the criteria judge | `labels`, `model` |
| `reviewer.md` | the reviewer, and what the builder is told about review | `severities`, `send_back`, `model` |
| `retro.md` | the retro | `model` |

A file starts with a few `name: value` lines between `---` lines, then the instructions in plain words. `model` is optional: it names the model for that agent, apart from the one your builders use. Leave it out and Factory uses the review model from your Codebase file.

## The judge

```
---
labels: shows, does_not_show, cannot_tell
---
For each criterion, say whether its evidence shows it ...
```

`labels` must list exactly `shows`, `does_not_show` and `cannot_tell`. Those are the three answers Factory can act on. Write what each one means in the instructions.

## The reviewer

```
---
severities: finding, note
send_back: finding
---
## Sends the work back

Only these send the work back: ...

## Notes

Notes include ...
```

Name two levels, and say which one sends the work back. The other is a note and never does. The **Sends the work back** section is read by the reviewer and given to the builder too, so work is not judged by a standard its builder was not told. The **Notes** section says what is only a note.

## The retro

`retro.md` holds what the retro should look for and how to rank it. The evidence rules are not in the file and cannot be changed there: a proposal needs two cards, or one card that is a severe incident; at most five proposals; a proposal you rejected is not repeated; and an accepted change is measured again at the next retro.

## Changing a file

A rubric steers an agent, so it is treated like a skill. No agent can change it. A card keeps the version it started with. When you change a file, each started card offers the newer version, listed as `rubrics/judge`, `rubrics/reviewer` or `rubrics/retro`, and takes it when you move the card. The retro and cards that have not started use the file as it is now.

If a file has a mistake, for example a label Factory cannot act on, the agent does not start. The card or the retro says what is wrong and how to fix it. A file that looks like it holds a password or key is refused.
