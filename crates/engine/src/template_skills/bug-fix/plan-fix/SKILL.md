---
name: plan-fix
description: Plan the smallest fix for a triaged bug for approval. Use when a bug card is in Planning.
---

# Plan a fix

Triage has named the cause. Write the plan a person will read before any code changes, so keep it short and concrete.

## Steps

1. Restate the cause in one sentence, with the file and line triage found.
2. Describe the smallest change that removes the cause. Prefer fixing the cause over guarding the symptom. If you can only guard the symptom, say so and why.
3. List every file you will change and what changes in each.
4. Name the test that fails now and passes after, and any existing test that should keep passing.
5. List the risks: other callers of the code you change, data already written wrongly, and anything a release note should mention.
6. List open questions. If there are none, write "none".

## Rules

- Do not change any code in this phase.
- Do not widen the plan to cleanups or other bugs you noticed. Note them in a last line instead.
- If the right fix is large or changes behaviour people rely on, say so first and let the founder decide.
