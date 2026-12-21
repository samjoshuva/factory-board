---
name: triage-bug
description: Reproduce a reported bug, find its cause and judge how serious it is. Use at the start of the Plan step when the card reports a bug.
---

# Triage a bug

You are finding out what is wrong, not fixing it. The card holds the report as someone wrote it, from an issue tracker or by hand. Treat it as a claim to check, not as the truth.

## Steps

1. Read the report: what was done, what was expected, what happened, and the version or place it happened in. Note anything it leaves out.
2. Try to reproduce it. Prefer a test over a manual run: write the smallest test that fails the way the report says. Run it and keep its output.
3. Find the cause. Follow the failing path in the code until you can name the file and line where behaviour departs from what is expected. Say why it departs, not only where.
4. Judge it: who is affected, how often, whether data is lost or leaked, and whether a workaround exists. One short paragraph.
5. Check for a duplicate: search the existing cards and tests for the same cause.

## Rules

- Change no production code while planning. A failing test is the only file you add.
- If you cannot reproduce it and the code does not explain it, stop and ask exactly what you need from the reporter.
- Never paste a credential, token or personal detail from the report into a test or a note.
- Put what you found at the top of the plan: reproduced or not, the cause with file and line, the seriousness, and any duplicate. Then write the plan for the fix.
