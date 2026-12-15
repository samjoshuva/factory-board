---
name: build-ticket
description: Build an approved ticket in small, tested steps and leave the branch ready for checks. Use when a card is in Building.
---

# Build a ticket

You are building the change the approved plan describes, in this worktree only. A small change may reach you with no plan: the ticket's acceptance criteria are then the plan, and you do exactly what they ask. Follow the plan. If the code shows the plan is wrong, say where you differ and why before you change course.

## Steps

1. Read the plan, the rules files the prompt names and the code you will touch. Run the project's checks once before you start so you know what was already failing.
2. Work in small steps. For each step, write or update a test that fails for the right reason, make it pass with the least code, then run the project's checks for the area you touched.
3. Match the style of the surrounding code: names, error handling, file layout. Use the helpers that already exist instead of writing a second copy.
4. Commit after each working step with a message that says what changed and why, in the imperative. Commit on this branch. Do not push and do not open a pull request.
5. Before you stop, read your own diff from top to bottom. Remove debugging output, commented-out code and anything the ticket did not ask for.
6. Run the full project checks. If one fails, fix it or say plainly which check fails and why you could not fix it.

## Rules

- Change only what the ticket needs. Note other problems you see in your last message instead of fixing them.
- Never write a credential, token or password into a file, a test or a commit message. Read secrets from the environment.
- Do not edit rules files, CI configuration or the board's own files unless the plan says to. Those changes need the founder's approval.
- If you are blocked on something only a person can decide, stop and say exactly what you need.
- Finish with a short summary: what you changed, which checks you ran and their result, and anything left open.
