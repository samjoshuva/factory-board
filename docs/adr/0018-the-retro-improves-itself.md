# The Retro improves itself, and its own marks are not its own

Status: accepted, 2026-12-18. Built with changes, 2026-12-31: see `docs/specs/retro.md`. There are no Lessons, so nothing takes effect without approval, and the Retro does not change its own instructions yet. The rest stands.

The Retro already proposed changes, had the founder approve them and measured each one again. Nothing improved how it finds problems, it could not create a skill, and the agent proposing a change also chose the measure that judged it. We decided the Retro may improve itself, inside limits it cannot move.

- It can update a skill, create one and attach it to a phase, and propose new text for its own instructions (`retro.md`). It never changes the judge's or the reviewer's rubrics, its evidence rules or a safety rule. This loosens one rule: until now no agent's change reached a rubric file. For `retro.md` alone, the Retro proposes the exact text, the founder approves it, and only then is it written.
- Every proposal is still approved by the founder.
- A new or changed skill or Lesson passes the Screens first: well formed, no secret, no permission granted, no safety rule weakened, not rejected before. Lessons then take effect without approval, since asking about each would add the stops we are trying to remove. The founder can see and delete them.
- The board, not the agent, chooses the measure. The headline is stops for the founder per delivered Card; failed proofs and failures after merge must not rise. A change is judged after 10 delivered Cards as keep or revert, and before that as not enough data. A revert is a proposal. A change to `retro.md` is judged by how many of the following proposals are approved and then kept.
- The Retro acts on repeat mistakes, matched from facts the board records (the same Check, guard rule or refusal), not from an agent's wording. It runs when one repeats on two Cards, with the two-week run as a backstop, at most once a day.
- What is learned stays inside one Factory.

## Considered options

- Adopting changes without approval: fewer stops, but a loop that rewrites its own instructions unwatched can drift with nobody seeing it.
- Letting it improve the judge and reviewer too: they catch a bad change, so a loop that edits them can look better by loosening them.
- Rewarding mistakes caught: it pays for worse building.
- A separate eval suite, or replaying each change on past Cards first: replay needs more than one agent setup to be worth it (roadmap W6). Version one judges after the fact and reverts.
- Factory improving its own source code: it already can, by taking this repo as a Codebase.
