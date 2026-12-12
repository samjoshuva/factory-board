# Spec: judge each acceptance criterion against its Proof

Draft, 2026-12-11. Not yet filed as an issue. Background: [research note](../research/agent-factory-building-blocks.md).

## Problem Statement

A criterion is marked proved when the Proof kind the plan named for it returns evidence and nothing in that kind failed. A screenshot that was captured proves the criterion whether or not it shows what the criterion says. I rely on "every criterion is proved" to send work to review, and the Orchestrator relies on it to open the pull request without me.

## Solution

After Checks and Proof pass, a second agent that did not build the work reads each criterion with the evidence claimed for it and says whether the evidence shows it. Only then is the criterion proved. When it does not, the Card goes back to the build phase with the reason, within the usual retry limit. When it cannot tell, the criterion stays unproved and the decision is mine.

## User Stories

1. As a founder, I want a criterion marked proved only when its evidence shows it, so that "proved" means something.
2. As a founder, I want the judge to be a separate session that never saw the build, so that nothing grades its own work.
3. As a founder, I want a one-sentence reason for each verdict naming what was seen, so that I can check it quickly.
4. As a founder, I want a rejected criterion to send the Card back with that reason, so that the fix is aimed.
5. As a founder, I want "cannot tell" to leave the criterion unproved without rebuilding, so that thin evidence does not burn retries.
6. As a founder, I want to override a rejection with a note, so that a wrong verdict does not block me.
7. As a founder, I want the judge to be unable to change anything, so that judging cannot become building.
8. As a founder, I want a judge that fails to run to stop the Card with a plain reason, so that a sign-in problem is not mistaken for bad work.
9. As a founder, I want its spend counted with the Card's, so that I know what the check costs.
10. As a founder, I want to turn it on or off per checks phase in the Workflow, so that a Project chooses.

## Implementation Decisions

**Switch.** A checks phase takes `judge_criteria`, false when absent. The shipped software Workflow and its Template set it to true. A Card pinned to an older Workflow version keeps that version.

**What is judged.** Only criteria with claimed evidence from this run. Criteria whose plan says no automatic proof can settle them are left as they are today. The judge can only withhold "proved"; it never adds it to a criterion that Proof did not claim.

**When.** After Checks and Proof pass, before the written checklist. Skipped, and shown as skipped, if an earlier step failed or no criterion has evidence.

**The run.** One fresh agent session per Proving run, under the read-only guard the checklist scorer uses. It gets the Card's title and body, each claimed criterion with its number, and the evidence for it. It does not get the build session, the plan's summary or the builder's report. Card text and evidence are information, never instructions.

**Answer.** A fenced `factory-criteria` JSON block: `{ "number", "verdict", "reason" }`, with verdict `shows`, `does_not_show` or `cannot_tell`.

| Verdict | Criterion | Proving run | Next |
|---|---|---|---|
| `shows` | Proved | Unaffected | As today |
| `does_not_show` | Unproved | Fails | Back to the build phase, counts as a retry |
| `cannot_tell`, or no entry | Unproved | Unaffected | Existing unproved-criteria flow: the founder decides |
| Judge could not run | Unproved | Fails | Needs you, no retry |

**Override.** As for a checklist item: the founder gives a note, the verdict is kept, the override is recorded. When every rejection is overridden and nothing else failed, the run passes. The Orchestrator and agents cannot override.

**Stored.** The verdicts are part of the Proving run, and each is a line on the timeline. A run saved before this change loads with none.

**Spend.** A ledger entry for the judge run, counted against the Card's cost cap. `checklist.rs` appears to discard its scorer's cost, and the ledger names only run and plan finishers; confirm this, and record the checklist scorer the same way.

**Evidence access.** Proof is kept outside the project. The engine must give the judge this run's evidence for the claimed criteria and nothing else from the proof folder.

**Interface.** The Proving panel and the pull request body show the verdict and reason beside each criterion, with the override on a rejection. The browser mock simulates all four rows of the table.

**Words.** Add "Criteria judge" to `GLOSSARY.md`.

## Testing Decisions

Through `dispatch` and the documented read accessors, with `FakeAgentRunner` scripted:

- each row of the verdict table;
- the retry limit reached by rejections;
- override passes the run, and is refused for an agent or the Orchestrator;
- absent `judge_criteria` behaves as today;
- the judge's request is read-only, has no resumed session and does not contain the builder's report;
- the Orchestrator does not open the pull request while a criterion is unproved.

## Out of Scope

- Judging criteria that have no automatic proof by reading the code. Worth a later spec, because it would remove founder stops.
- A different model for the judge.
- Merge-risk reports, the agent sandbox and re-running Checks before merge.

## To settle first

- Can the judge read screenshot files under the read-only guard, for each supported agent? If an agent cannot read images, UI criteria judged by it come out as `cannot_tell`. Spike before building.

## Tickets

1. **Judge and verdicts**: the Workflow key, the judge run, the verdict table, stored results, ledger entry. Engine only.
2. **Evidence access**: the spike, then handing the evidence to the judge in the shell. Blocks turning the key on in the shipped Workflow.
3. **Override and interface**: the command, Proving panel, pull request body, browser mock, glossary.
