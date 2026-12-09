# Factory Board

A desktop board where a founder captures work, approves a plan, and lets agents build, prove and ship it in isolated worktrees. This glossary fixes the words the board uses.

## Language

**Card**:
The board's view of one GitHub issue. A card is never a separate record that can drift from the issue.
_Avoid_: Task, item

**Idea**:
A card captured as a thought, before it has acceptance criteria. Becomes a Ticket when promoted.
_Avoid_: Inbox item

**Ticket**:
A card with numbered acceptance criteria, small enough for one agent run.
_Avoid_: Story, task

**Review card**:
The card for one pull request. Lists the tickets the pull request carries; they ship together when it merges.
_Avoid_: PR card

**Spec**:
A parent issue whose child issues are Tickets. Shown as a progress rollup, not as a card in a column.
_Avoid_: Epic, project

**Phase**:
The column a card is in. Resting (only the founder moves it), working (an agent runs a skill) or terminal (finished).
_Avoid_: Stage, lane

**Status**:
A card's condition inside its phase: idle, running, needs you, failed or blocked. Separate from the phase.
_Avoid_: State

**Gate**:
A move between phases that only the founder can approve.
_Avoid_: Checkpoint, approval step

**Check**:
A named command a project declares as part of done. It passes or fails, and its result is stored on the Review card.
_Avoid_: Test, gate

**Proof kind**:
The type of evidence a ticket needs: UI, performance, behaviour or data, or none.
_Avoid_: Proof type

**Proof**:
The before-and-after screenshots or metrics that show what a ticket changed.
_Avoid_: Evidence, results

**Canary**:
A harmless test action put through the guard before every run. It must be denied, or the run does not start.
_Avoid_: Smoke test

**Approval**:
The founder's decision on an action the guard stopped: approve once, approve for this card, or deny with a note.
_Avoid_: Permission, always-approve

**Retro**:
The card for a look back at the board's own records, made every two weeks or on demand. It holds a short report with numbers and at most five proposals.
_Avoid_: Review, post-mortem

**Proposal**:
One change a Retro suggests. It names exactly one target (a rules-file entry, a project setting, a Check, a skill or a follow-up Idea) and links its evidence. The founder approves or rejects it on its own.
_Avoid_: Suggestion, recommendation

**Autopilot**:
A project-level switch, off by default. While on, the board does the steps agents and the board may already do (plan, build, prove, open the draft pull request) and stops at every Gate. Each step is on the card's timeline with who did it and why.
_Avoid_: Auto mode, automation
