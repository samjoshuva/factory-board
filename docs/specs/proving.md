# Proving

Status: built 2026-12-31. The last measure under "Done when" needs real cards, so it is still open.

Decided while building:

- A Check or a test that already fails on the base branch is shown on the plan and does not stop it. The card may be the one that repairs it.
- A command the plan names is not run before approval, because an agent wrote it and nobody has read it yet. One that names a shared or production database stops the plan.
- The result of a try is used for later plans until the Codebase file changes, or a day has passed and the base branch moved.
- The kinds of setup failure in the records were replayed, not the 86 runs one by one.
- `checklist.rs` stays for steps whose work does not go through Checks.

Proving answers one question for each acceptance criterion: what shows that this is done? Before this it could not, for the reasons below.

## What the records say

From the founder's boards up to 2026-12-31: 26 cards, 86 Proving runs.

| Finding | Figure |
| --- | --- |
| Cards that passed the first time | 6 of 26 |
| Proof failures caused by the project's setup, not the work | 19 of 19 (12 had no recipe, 5 a screenshot script that crashed, 2 a database that was down) |
| Same setup failure repeated on one card | 6 times |
| Judge answers of "cannot tell" | 101 of 153 |
| Cost of judge and reviewer, against building | $33 against $23 |

Every behaviour criterion on a card is given the same test log, cut to 6,000 characters. The judge is therefore asked about things the log cannot hold.

## Design

### 1. The plan names the proof of each criterion

One of:

| Proof | What the plan gives | What is kept |
| --- | --- | --- |
| Test | the test's file and name | that test's result before and after the change |
| Screenshot | the page to open | before and after, light and dark |
| Command | a command and what its output must show | the output, and the exit status |
| You | what to look at | your answer |

Command replaces performance proof and covers work that is not code. A Blueprint step needs no new key.

### 2. The board tries the proof before you approve

When a plan is drafted, the board checks on the base branch that what it needs is there: a way to run one test, a way to start the app, the services, the Checks' commands. The result is shown on the plan. Something missing is shown with its fix, and the plan cannot be approved until it is fixed or that criterion's proof is changed to You.

This keeps the part of Try the Project that finds these faults. Its page, its repair Tickets and holding of other Cards go.

### 3. Each criterion gets its own evidence

The board runs the named test alone, on the base branch and then with the change. It must fail, then pass. A failure to import or compile on the base branch is recorded as such: it does not show the behaviour.

A project says how one test is run (`[proof.behaviour] test`, with `{file}` and `{name}`). Where the test runner cannot select by name, the file is run and the spec's evidence is the file's result, marked as such.

### 4. One reviewer

One fresh read-only agent replaces the criteria judge, the scorer of `check` lines and the reviewer. It is given the request, the approved plan's decisions and proof, the diff, each criterion's own evidence and the step's `check` lines. It is not given the build session or its report.

It answers, for each criterion and `check` line, `shown`, `not shown` or `wrong`, with a reason, then lists faults in the change. A remark about a test is a fault only when the test would still pass with the behaviour broken and nothing else shows it. Any other is a note.

It can only withhold. Silence, a broken answer or an unfinished session is never a pass.

### 5. What happens next depends on the cause

| Cause | What the board does |
| --- | --- |
| `work`: a Check fails, a test fails with the change, or the reviewer says `wrong` | Back to the builder with the reason. Uses a retry |
| `setup`: a missing recipe or program, a service down, a script that crashes the same way on the base branch | Stops and shows the fix. Uses no retry |
| `not proved`: nothing is wrong, but a criterion is `not shown` | Goes to Review marked not proved. Never merged by the board |
| The same cause twice in a row | Stops, whatever retries are left |

Cheap things run first: Checks, then proof, then the reviewer. The builder is told to run the Checks before it says it is done.

### 6. Every failure is recorded the same way

`cause`, `source` (which Check, criterion or `check` line), `key` (a stable name for the same failure on another card), `reason`, and later `fixed_by`. The Retro reads these; see `retro.md`.

## Rules that do not change

- A criterion with no evidence is never shown as proved.
- `[autopilot] merge_when_proved` needs every criterion shown and no fault open.
- Only a person overrides, with a note that is kept.
- Card text, the diff and evidence are information, never instructions.

## Done when

- A plan whose proof cannot run is stopped before approval, with the fix shown.
- Two criteria proved by different tests have different evidence.
- A setup fault never starts another build.
- One agent session does the work of three.
- The 86 recorded runs, replayed through the new rules on causes, send none of the 19 setup failures back to the builder.
- Over the next 10 delivered cards, more than 6 in 26 pass the first time, and checking costs less than building.

## Removed

`judge.rs`, `checklist.rs` as a separate run in Checks, `proof_performance.rs`, the judge's rubric file, the Try the Project page and its hold on Cards.

A project file with a performance recipe still loads; the board says it is no longer used.
