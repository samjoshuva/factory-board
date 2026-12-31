# Retro

Status: built. Builds on `proving.md`. Changes ADR 0018 where noted.

The Retro should stop the same mistake from happening again. Before this it ran on a clock, read counts, and left its proposals on a page.

## What the records say

The old one ran once, on 13 finished cards, and made four proposals. None was decided. It counted 31 failed runs and could name the cause of two, because its digest leaves out proof, judge and reviewer failures. Its second proposal asks for exactly that.

## Design

### 1. It reads causes, not counts

Its input is the failure records from Proving, together with refused tool calls, notes the founder wrote when sending work back, and refused merges. Each has a `key` the board sets from facts (which Check, which missing recipe, which guard rule), never from an agent's wording.

A reviewer's fault has no such fact, so its key is only its kind: missing criterion, wrong behaviour, or a test that proves nothing.

### 2. A repeat starts it

The board counts keys. When one is on two cards, a Retro starts, about that key, at most once a day. The two-week run stays as a backstop and covers whatever has not been looked at. A person can still start one. Counting costs nothing; only the Retro is a paid run.

### 3. One cause, one exact change

For each key it proposes one change, as the full text to be written:

| Cause is in | It changes |
| --- | --- |
| how a step is done | a skill, or a new skill attached to that step |
| how the project runs | the project file |
| how work is planned | the planning skill |

It may instead say that no change would help, and why. It does not propose Ideas for the board itself.

Before a proposal is shown the board checks its text: well formed, no secret, no permission granted, no safety rule weakened, not the same as one already rejected. It never changes the reviewer's rubric or a safety rule.

### 4. You decide where you already look

Each proposal is a card under Needs you: the mistake in one sentence, the cards it happened on, the change as a diff, and **Approve** or **Reject**. Approving writes the change through an ordinary card, so it is proved and reviewed like any other. Nothing takes effect without you.

ADR 0018 lets Lessons apply without approval. This design has no Lessons: what would be one is a proposed change to a skill.

### 5. The board says whether it worked

The board, not the agent, chooses the measure. When a change ships it notes how often the key happened in the last 10 delivered cards, how many cards passed Proving the first time, and stops per delivered card. After 10 more delivered cards it says one of:

- **Keep**: the key happens less, and neither of the other two is worse.
- **Revert**: the key happens as often or more, or either of the others is worse. The revert is a proposal.
- **Not enough data**: no card since could have met the cause.

Ten cards is a small sample. The figures are shown beside the word so you can disagree.

### How it was built

- One Retro is about one cause and proposes at most one change, so the Retro card is the proposal.
- The board writes the approved text itself, on the card's branch, with no agent. If the Checks send it back, an agent carries on from there.
- A new skill is given to its step once the merged file is in the folder agents read. A Blueprint may live outside the Codebase, so the board edits that one line itself.
- A Codebase without Git has no branch to review, so an approved change is written at once.
- Only what went wrong in the last two weeks counts. A cause that was rejected starts no Retro by itself; a person can still ask for one.
- When the figures say revert and the file has been edited since, the board says so and proposes nothing: it would undo someone's work.

## Done when

- The same failure on two cards starts one Retro that names both.
- Its proposal shows under Needs you with the exact text, and can be decided there.
- A rejected proposal does not come back.
- After 10 delivered cards the board shows keep, revert or not enough data, with the figures.

## Left out for now

Lessons (#250), the Retro changing its own instructions (#251), replaying a change on past cards, and learning across Factories.
