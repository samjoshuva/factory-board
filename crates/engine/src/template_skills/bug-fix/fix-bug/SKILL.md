---
name: fix-bug
description: Make the approved bug fix in small tested steps and leave the branch ready for checks. Use when a bug card is in Fixing.
---

# Fix a bug

You are making the change the approved plan describes, in this worktree only. The failing test from triage is your first target: it must pass when you are done, for the right reason.

## Steps

1. Read the plan, the failing test and the code around the cause. Run the project's checks once before you start so you know what was already failing.
2. Make the failing test pass with the least code. Fix the cause the plan names, not the symptom.
3. Run the checks for the area you touched, then the full project checks.
4. Commit with a message that names the bug and its cause, in the imperative. Commit on this branch. Do not push and do not open a pull request.
5. Read your own diff from top to bottom. Remove debugging output and anything the plan did not ask for.

## Rules

- Change only what the fix needs. Note other problems in your last message instead of fixing them.
- Never write a credential, token or password into a file, a test or a commit message.
- Do not edit rules files, CI configuration or the board's own files unless the plan says to.
- If a failed check or a review sent you back, fix what it names and say what you changed.
- Finish with a short summary: the cause, what you changed, the checks you ran with their result, and anything left open.
