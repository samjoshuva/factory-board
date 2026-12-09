## Today fixes: honest counts and late-task links

> Summary (written by the agent, not verified by the board): Today's counts now match the list below them, and a late task links to its Project.

### Tickets in this PR
- [x] #1088 Fix Today numbers
  - [x] Counts match the list below them. Evidence: before/after screenshots, `today-counts.test.ts`
  - [x] Numbers refresh after completing a task. Evidence: `today-counts.test.ts`
- [ ] #1089 Late tasks link to their Project
  - [x] Late task row links to its Project. Evidence: before/after screenshots
  - [x] Link respects Scope. Evidence: `today-late-link.test.ts`
  - [ ] **Unproved:** No extra queries on /today. Approved to proceed by the founder on 2026-12-09.

### Proof
**UI, phone width, default Member**

| | Light | Dark |
|---|---|---|
| Before | ![before light](./before-phone-light.png) | ![before dark](./before-phone-dark.png) |
| After | ![after light](./after-phone-light.png) | ![after dark](./after-phone-dark.png) |

**Behaviour:** failing-first test `today-counts.test.ts` red on base `a1b2c3d`, green on `e4f5a6b`.

### Checks (run 2 of 2)
| Check | Result | Time |
|---|---|---|
| typecheck | pass | 41 s |
| lint | pass | 18 s |
| unit tests (private DB `dpaperwork_test_c8`) | pass | 6 min 52 s |
| verify-feature | pass, no P1 | 9 min |

### Gates
- Touches `packages/db` migrations: **approved by the founder** 2026-12-09 09:14 (once).
- Merge method: squash into `develop`.

<details><summary>Run 1 (failed: 1 test red)</summary>

typecheck pass, lint pass, unit tests: 1 failed (`today-counts.test.ts`). Sent back to Building.

</details>

<sub>Built by the factory board. Agent: claude. Worktree: `feat/today-numbers`. Cost: see board.</sub>
