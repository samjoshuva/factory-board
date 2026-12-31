import type {
  Card,
  CardKind,
  CardPage,
  Criterion,
  GatedPath,
  PendingApproval,
  PhaseProofFile,
  Plan,
  ProvingRecord,
  PullRequest,
  RetroRecord,
  Status,
  TimelineEntry,
  TimelineKind,
  BlueprintUpdate,
  RunSummary,
} from "../engine";

/** Everything the demo backend keeps about one card. */
export interface Rec {
  card: Card;
  criteria: Criterion[];
  timeline: TimelineEntry[];
  plan: Plan | null;
  proving: ProvingRecord | null;
  pr: PullRequest | null;
  pending: PendingApproval | null;
  gated: GatedPath[];
  gateApproved: boolean;
  retro: RetroRecord | null;
  /** Set when the Blueprint file changed under a started card. */
  blueprintUpdate?: BlueprintUpdate | null;
  /** Set on a test Card: the Blueprint it tries. */
  /** Its delivery saves to a folder; `saveFolder` is the one a person chose, if any. */
  savesToFolder?: boolean;
  merging?: boolean;
  conflicted?: boolean;
  saveFolder?: string | null;
  /** Files the phases named as evidence, shown at the approval. */
  proofFiles?: PhaseProofFile[];
  carries: number[];
  parent: number | null;
  /** The Tickets this one waits for. */
  blockedBy?: number[];
  /** The issue's text, for the demo. */
  body?: string;
  /** The card's agent run, for the demo's resume and restart. */
  run?: RunSummary | null;
}

export interface Seed {
  recs: Rec[];
  readyOrder: number[];
  nextId: number;
}

const DAY = 86400;
const HOUR = 3600;

export function seedBoard(now: number): Seed {
  const ago = (days: number, hours = 0) => now - days * DAY - hours * HOUR;

  // The seed is written with the built-in Blueprint's phases; the demo renames them when its file differs.
  const NAME: Record<string, string> = { inbox: "Inbox", planning: "Plan", ready: "Build", building: "Build", proving: "Checks", review: "Review", shipped: "Done" };
  const card = (id: number, kind: CardKind, phase: string, status: Status, title: string, createdAt: number): Card => ({
    id,
    title,
    phase: NAME[phase],
    waiting: phase === "ready",
    status,
    kind,
    created_at: createdAt,
    origin: issueOrigin(id),
  });
  const entry = (at: number, kind: TimelineKind, text: string, delivered = true): TimelineEntry => ({
    at,
    kind,
    text,
    delivered,
  });
  const crit = (number: number, text: string, state: Criterion["state"] = "pending", evidence: string | null = null): Criterion => ({
    number,
    text,
    state,
    evidence,
  });
  const rec = (c: Card, over: Partial<Rec> = {}): Rec => ({
    card: c,
    criteria: [],
    timeline: [entry(c.created_at, { type: "captured" }, `Captured: ${c.title}`)],
    plan: null,
    proving: null,
    pr: null,
    pending: null,
    gated: [],
    gateApproved: false,
    retro: null,
    carries: [],
    parent: null,
    ...over,
  });

  const recs: Rec[] = [];

  // Ideas in the inbox.
  recs.push(rec(card(1, "idea", "inbox", "idle", "Dark mode toggle in the settings page", ago(1, 3))));
  recs.push(
    rec(card(18, "idea", "inbox", "idle", "Export the board as CSV for the Friday report", ago(4, 2)), {
      criteria: [crit(1, "The export has one row per card with number, title, step and status"), crit(2, "Closed cards are left out unless asked for")],
    }),
  );
  recs.push(rec(card(16, "idea", "inbox", "idle", "Refresh the board when the window regains focus", ago(0, 2))));

  // A parent with parts, some shipped.
  recs.push(
    rec(card(3, "spec", "building", "idle", "Rebuild the onboarding flow", ago(9)), {
      criteria: [crit(1, "A new user reaches a connected repo in under three minutes"), crit(2, "Progress survives a restart")],
    }),
  );
  recs.push(
    rec(card(4, "ticket", "shipped", "idle", "Welcome screen copy and layout", ago(8)), {
      parent: 3,
      criteria: [crit(1, "The welcome screen names the first action", "proved", "https://example.com/proof/4/welcome.png")],
      timeline: [
        entry(ago(8), { type: "captured" }, "Captured: Welcome screen copy and layout"),
        entry(ago(7), { type: "moved", from: "Build", to: "Checks", by: "agent" }, "Moved from Build to Checks by the agent."),
        entry(ago(6), { type: "pull_request_merged" }, "Merged with pull request #12."),
      ],
    }),
  );
  recs.push(
    rec(card(5, "ticket", "planning", "needs_you", "Connect-repo step with a draft preview", ago(6)), {
      body: "Setting up a project means writing factory.toml by hand, and people stop there.\n\nAdd a Connect step after the welcome screen. The founder types the folder, sees a draft of the file with notes on what was guessed, and nothing is written until they approve.\n\nOut of scope:\n- cloning a repo from the app\n- editing the draft in place",
      parent: 3,
      criteria: [
        crit(1, "The step shows the drafted project file before anything is written"),
        crit(2, "Approving writes factory.toml and shows a confirmation"),
        crit(3, "A bad folder shows a plain error and keeps the typed path"),
      ],
      plan: {
        summary:
          "Add a Connect step after the welcome screen. It calls propose_config for the typed folder, renders the draft in a read-only block with the notes, and writes nothing until the founder approves.\n\nSplit into two commits: the step component, then the error handling.",
        proof_kinds: ["ui", "behaviour_or_data"],
        criteria: [
          { number: 1, proof: "ui", recipe: "board", page: "/connect" },
          { number: 2, proof: "behaviour_or_data", test_file: "src/lib/connect.test.ts", test_name: "approving writes factory.toml once" },
          { number: 3, proof: "none", expect: "the error is plain and the typed path is still there" },
        ],
        pr_group: [5, 6],
        state: "proposed",
        notes: [],
        approved_at: null,
      },
      timeline: [
        entry(ago(6), { type: "captured" }, "Captured: Connect-repo step with a draft preview"),
        entry(ago(6, -1), { type: "promoted" }, "Promoted to a ticket with 3 criteria."),
        entry(ago(5, 20), { type: "plan_drafted" }, "The planning agent drafted a plan: 2 commits, proved by a screenshot and a test."),
      ],
    }),
  );
  recs.push(
    rec(card(25, "ticket", "planning", "needs_you", "Send a weekly summary of the board by email", ago(1, 5)), {
      body: "Every Monday I want an email that says what shipped last week, what is stuck and what needs me.",
      criteria: [crit(1, "An email goes out every Monday at 9:00"), crit(2, "It lists what shipped, what is stuck and what needs me"), crit(3, "It can be turned off in Settings")],
      plan: {
        summary: "A weekly email built from what the board already records. The summary comes first, then the sending, and the switch in Settings turns it on last, so nothing is sent before all of it works.",
        decisions: ["Nothing is sent in a week when no card moved."],
        proof_kinds: [],
        split: [
          { title: "Work out last week's summary", text: "Add `weeklySummary()` in `src/lib/summary.ts`. It reads the timeline and returns three lists. Nothing uses it yet.", criteria: ["It lists what shipped, what is stuck and what needs the founder"], proof: [{ number: 1, proof: "behaviour_or_data", test_file: "src/lib/summary.test.ts", test_name: "sorts last week's cards into three lists" }], after: [] },
          { title: "Keep the email address in Settings", text: "Add the address to the Notifications section. Leave the switch for the last ticket.", criteria: ["The address is saved", "A wrong address is refused"], proof: [{ number: 1, proof: "ui", recipe: "board", page: "/settings/notifications" }, { number: 2, proof: "behaviour_or_data", test_file: "src/lib/address.test.ts", test_name: "refuses an address with no domain" }], after: [] },
          { title: "Send it every Monday, with a switch", text: "Send the summary to the saved address on Monday at 9:00. Add the switch, off by default.", criteria: ["The email goes out on Monday at 9:00", "Turned off, nothing is sent"], proof: [{ number: 1, proof: "behaviour_or_data", test_file: "src/lib/weekly.test.ts", test_name: "sends once on Monday" }, { number: 2, proof: "behaviour_or_data", test_file: "src/lib/weekly.test.ts", test_name: "sends nothing when off" }], decisions: ["The time is that of the computer Factory runs on."], after: [1, 2] },
        ],
        pr_group: [25],
        state: "proposed",
        notes: [],
        approved_at: null,
      },
    }),
  );
  recs.push(
    rec(card(6, "ticket", "ready", "idle", "Persist onboarding progress between launches", ago(3, 4)), {
      parent: 3,
      blockedBy: [5],
      criteria: [crit(1, "Closing the app mid-flow and reopening resumes at the same step"), crit(2, "Finishing the flow clears the saved step")],
      plan: {
        summary: "Store the current step in local storage behind a guarded read. Clear it on the last step.",
        proof_kinds: ["behaviour_or_data"],
        pr_group: [5, 6],
        state: "approved",
        notes: [],
        approved_at: ago(2, 10),
      },
      timeline: [
        entry(ago(3, 4), { type: "captured" }, "Captured: Persist onboarding progress between launches"),
        entry(ago(2, 10), { type: "plan_approved" }, "You approved the plan. The card is Ready."),
      ],
    }),
  );
  recs.push(
    rec(card(10, "ticket", "ready", "idle", "Rename Kanban copy to match the glossary", ago(1, 6)), {
      criteria: [crit(1, "No screen says Kanban where the glossary says Board")],
      plan: {
        summary: "Replace the three remaining strings and add a test that fails on the old term.",
        proof_kinds: ["none"],
        pr_group: [10],
        state: "approved",
        notes: [],
        approved_at: ago(1, 2),
      },
      timeline: [
        entry(ago(1, 6), { type: "captured" }, "Captured: Rename Kanban copy to match the glossary"),
        entry(ago(1, 2), { type: "plan_approved" }, "You approved the plan. The card is Ready."),
      ],
    }),
  );
  const runLines = [
    "Reading src/components/Onboarding.tsx and the skip handler.",
    "Planning the change: a Skip button on steps 2 and 3, a confirm line on step 3.",
    "Editing src/components/Onboarding.tsx.",
    "Running cargo test for the onboarding scenarios.",
  ];
  recs.push(
    rec(card(7, "ticket", "building", "running", "Skip-for-now handling in the onboarding steps", ago(2, 5)), {
      parent: 3,
      blockedBy: [4],
      criteria: [crit(1, "Skipping step 2 never blocks step 3"), crit(2, "A skipped step shows as Skipped on the summary")],
      plan: {
        summary: "Add Skip to steps 2 and 3 and show skipped steps on the summary.",
        proof_kinds: ["ui"],
        pr_group: [7],
        state: "approved",
        notes: [],
        approved_at: ago(1, 20),
      },
      timeline: [
        entry(ago(2, 5), { type: "captured" }, "Captured: Skip-for-now handling in the onboarding steps"),
        entry(ago(1, 20), { type: "plan_approved" }, "You approved the plan. The card is Ready."),
        entry(now - 40 * 60, { type: "run_started" }, "Building started in worktree card-7."),
        ...runLines.map((t, i) => entry(now - (35 - i * 8) * 60, { type: "run_progress" }, t)),
      ],
    }),
  );
  recs.push(
    rec(card(8, "ticket", "building", "needs_you", "Add a rate limit to the webhook endpoint", ago(2, 1)), {
      body: "One noisy key can slow every other webhook.\n\nLimit each key to 60 requests a minute and answer 429 above that. Say so in the README.",
      parent: 19,
      criteria: [crit(1, "More than 60 requests a minute from one key get a 429"), crit(2, "The limit is documented in the README")],
      plan: {
        summary: "Add a token bucket per API key and a migration for the limits table.",
        proof_kinds: ["behaviour_or_data"],
        pr_group: [8],
        state: "approved",
        notes: [],
        approved_at: ago(1, 12),
      },
      pending: {
        gate: "migration_or_auth",
        action: "write migrations/0042_add_rate_limits.sql",
        explanation:
          "The agent wants to add a migration. Migrations change the live database shape, so the guard stopped it before the file was written.",
        at: now - 3 * HOUR,
      },
      gated: [{ gate: "migration_or_auth", path: "migrations/0042_add_rate_limits.sql" }],
      timeline: [
        entry(ago(2, 1), { type: "captured" }, "Captured: Add a rate limit to the webhook endpoint"),
        entry(ago(1, 12), { type: "plan_approved" }, "You approved the plan. The card is Ready."),
        entry(now - 4 * HOUR, { type: "run_started" }, "Building started in worktree card-8."),
        entry(now - 3 * HOUR, { type: "gate_blocked" }, "Blocked: write migrations/0042_add_rate_limits.sql (migration or auth change)."),
      ],
    }),
  );
  recs.push(
    rec(card(9, "ticket", "proving", "failed", "Fix the flaky timeline sort test", ago(5, 6)), {
      criteria: [crit(1, "The sort test passes 20 times in a row", "unproved"), crit(2, "No sleep calls remain in the test", "proved")],
      plan: {
        summary: "Replace the wall-clock ordering with an injected clock.",
        proof_kinds: ["behaviour_or_data"],
        pr_group: [9],
        state: "approved",
        notes: [],
        approved_at: ago(4, 20),
      },
      proving: {
        runs: [
          {
            number: 1,
            at: ago(1, 4),
            checks: [
              { name: "cargo test", command: "cargo test -p engine", status: "failed", log: "run-1/cargo-test.log", log_tail: "test timeline::sorts_by_time ... FAILED\nassertion failed: left == right\n  left: [3, 1, 2]\n  right: [1, 2, 3]" },
              { name: "lint", command: "pnpm build", status: "passed", log: "", log_tail: "" },
            ],
            proofs: [],
            checklist: [],
            verdicts: [],
            passed: false,
            explanation: "The sort test still fails on the third run.",
          },
          {
            number: 2,
            at: ago(1, 1),
            checks: [
              { name: "cargo test", command: "cargo test -p engine", status: "failed", log: "run-2/cargo-test.log", log_tail: "test timeline::sorts_by_time ... FAILED" },
            ],
            proofs: [],
            checklist: [],
            verdicts: [],
            passed: false,
            explanation: "Same failure after the retry.",
          },
        ],
        retries_used: 2,
        stopped: "Stopped after 2 retries. The test still fails once in three runs; the agent could not find the cause.",
        approved_unproved: [],
      },
      timeline: [
        entry(ago(5, 6), { type: "captured" }, "Captured: Fix the flaky timeline sort test"),
        entry(ago(4, 20), { type: "plan_approved" }, "You approved the plan. The card is Ready."),
        entry(ago(4, 19), { type: "moved", from: "Plan", to: "Build", by: "founder" }, "Moved from Plan to Build by you."),
        entry(ago(1, 5), { type: "moved", from: "Build", to: "Checks", by: "agent" }, "Moved from Build to Checks by the agent."),
        entry(ago(1, 4) + 1, { type: "moved", from: "Checks", to: "Build", by: "agent" }, "Moved from Checks to Build by the agent."),
        entry(ago(1, 2) + 900, { type: "moved", from: "Build", to: "Checks", by: "agent" }, "Moved from Build to Checks by the agent."),
        entry(ago(1, 4) - 180, { type: "proving_started" }, "Checks run 1 started"),
        entry(ago(1, 4), { type: "check_finished" }, 'Check "cargo test" failed'),
        entry(ago(1, 4), { type: "check_finished" }, 'Check "lint" passed'),
        entry(ago(1, 4), { type: "proving_failed" }, "Checks failed: cargo test. Sent back to Building."),
        entry(ago(1, 3), { type: "comment" }, "Try the injected clock instead of sleeping."),
        entry(ago(1, 2), { type: "run_started" }, "Building started in worktree card-9."),
        entry(ago(1, 2) + 200, { type: "run_progress" }, "Reading the timeline sort test."),
        entry(ago(1, 2) + 480, { type: "run_progress" }, "Replacing the sleeps with an injected clock."),
        entry(ago(1, 2) + 720, { type: "run_progress" }, "Running cargo test for the timeline scenarios."),
        entry(ago(1, 2) + 840, { type: "run_ended" }, "The agent finished the build."),
        entry(ago(1, 1) - 300, { type: "proving_started" }, "Checks run 2 started"),
        entry(ago(1, 1), { type: "check_finished" }, 'Check "cargo test" failed'),
        entry(ago(1, 1), { type: "proving_failed" }, "Checks failed again. Retry limit reached; the card needs you."),
      ],
    }),
  );
  recs.push(
    rec(card(11, "ticket", "proving", "needs_you", "Keyboard shortcut sheet", ago(3, 2)), {
      criteria: [
        crit(1, "Pressing ? opens a sheet listing every shortcut", "proved", "https://example.com/proof/11/sheet.png"),
        crit(2, "Esc closes it and returns focus", "unproved", "proof/11/run-2/ui/sheet.png"),
        crit(3, "The sheet is reachable from the command palette", "unproved"),
      ],
      plan: {
        summary: "A Dialog listing the shortcuts in groups, opened by ? and from the palette.",
        proof_kinds: ["ui"],
        pr_group: [11],
        state: "approved",
        notes: [],
        approved_at: ago(2, 20),
      },
      proving: {
        runs: [
          {
            number: 1,
            at: ago(0, 6),
            checks: [{ name: "build", command: "pnpm build", status: "passed", log: "", log_tail: "" }],
            proofs: [
              {
                kind: "ui",
                name: "Shortcut sheet screenshot",
                status: "failed",
                summary: "The after screenshot could not be taken: node: command not found. Fix: install node so the capture command can start, then run the Checks again.",
                files: [],
                failure: "environment",
              },
            ],
            checklist: [],
            verdicts: [],
            passed: false,
            explanation: "UI proof could not run: the capture command could not be started. No retry was spent.",
            failure: "environment",
          },
          {
            number: 2,
            at: ago(0, 5),
            checks: [{ name: "build", command: "pnpm build", status: "passed", log: "", log_tail: "" }],
            proofs: [{ kind: "ui", name: "Shortcut sheet screenshot", status: "passed", summary: "Sheet opens on ? and lists 9 shortcuts.", files: [] }],
            checklist: [
              { number: 1, item: "Names the shortcut that opens the sheet", status: "passed", reason: "The sheet says it opens on ?.", overridden: null },
              { number: 2, item: "Uses plain words", status: "failed", reason: "The heading says \"affordance\".", overridden: { note: "Our own word for it; fine here.", at: ago(0, 4) } },
            ],
            verdicts: [
              { number: 1, verdict: "shows", reason: "The screenshot shows the sheet open with nine shortcuts in three groups after pressing ?.", evidence: "proof/11/run-2/ui/sheet.png", overridden: null },
              { number: 2, verdict: "cannot_tell", reason: "The evidence is one still image; it does not show where focus went after Esc.", evidence: "proof/11/run-2/ui/sheet.png", overridden: null },
            ],
            review: {
              status: "passed",
              reason: "Nothing found.",
              findings: [],
              e2e: { name: "End-to-end suite", command: "", status: "skipped", log: "", log_tail: "No end-to-end command is configured ([review] e2e in factory.toml)." },
            },
            passed: true,
            explanation: null,
          },
        ],
        retries_used: 0,
        stopped: null,
        approved_unproved: [],
      },
      timeline: [
        entry(ago(3, 2), { type: "captured" }, "Captured: Keyboard shortcut sheet"),
        entry(ago(0, 6), { type: "proving_failed" }, "Checks run 1 failed: UI proof could not run: the capture command could not be started."),
        entry(ago(0, 6), { type: "environment_problem" }, "Environment problem, no retry spent: install node so the capture command can start, then run the Checks again."),
        entry(ago(0, 5), { type: "check_finished" }, "Criterion 1 is shown: The screenshot shows the sheet open with nine shortcuts in three groups after pressing ?."),
        entry(ago(0, 5), { type: "check_finished" }, "Criterion 2 is not shown: The evidence is one still image; it does not show where focus went after Esc."),
        entry(ago(0, 5), { type: "proving_passed" }, "Checks passed. Criterion 1 is proved; criterion 2 is not shown and criterion 3 has no evidence yet."),
      ],
    }),
  );
  recs.push(
    rec(card(22, "ticket", "building", "idle", "Show the sync time in the sidebar", ago(1, 5)), {
      criteria: [
        crit(1, "The sidebar shows when the board last synced", "unproved", "proof/22/run-1/ui/sidebar.png"),
        crit(2, "A failed sync says so in plain words", "proved", "proof/22/run-1/ui/failed.png"),
      ],
      plan: { summary: "A row under the repo name with the last success time.", proof_kinds: ["ui"], pr_group: [22], state: "approved", notes: [], approved_at: ago(1, 4) },
      proving: {
        runs: [
          {
            number: 1,
            at: ago(0, 8),
            checks: [{ name: "build", command: "pnpm build", status: "passed", log: "", log_tail: "" }],
            proofs: [{ kind: "ui", name: "Sidebar screenshot", status: "passed", summary: "Captured the sidebar and the failed state.", files: [] }],
            checklist: [],
            verdicts: [
              { number: 1, verdict: "does_not_show", reason: "The sidebar in the screenshot shows the repo name only; no sync time is visible.", evidence: "proof/22/run-1/ui/sidebar.png", overridden: null },
              { number: 2, verdict: "shows", reason: "The failed state reads \"Sync failed: no network\" in plain words.", evidence: "proof/22/run-1/ui/failed.png", overridden: null },
            ],
            review: { status: "failed", reason: "A criterion does not hold.", findings: [] },
            passed: false,
            explanation: "Criterion 1 does not hold: The sidebar in the screenshot shows the repo name only; no sync time is visible.",
          },
        ],
        retries_used: 0,
        stopped: null,
        approved_unproved: [],
      },
      timeline: [
        entry(ago(1, 5), { type: "captured" }, "Captured: Show the sync time in the sidebar"),
        entry(ago(0, 8), { type: "check_finished" }, "Criterion 1 does not hold: The sidebar in the screenshot shows the repo name only; no sync time is visible."),
        entry(ago(0, 8), { type: "check_finished" }, "Criterion 2 is shown: The failed state reads \"Sync failed: no network\" in plain words."),
        entry(ago(0, 8), { type: "proving_failed" }, "Checks run 1 failed: criterion 1 does not hold. Sent back to Building with the reason."),
      ],
    }),
  );
  recs.push(
    rec(card(23, "ticket", "proving", "needs_you", "Label the empty Specs state", ago(1, 3)), {
      criteria: [crit(1, "The empty Specs page has a heading", "pending", "proof/23/run-1/ui/specs.png")],
      plan: { summary: "A heading and one line of help.", proof_kinds: ["ui"], pr_group: [23], state: "approved", notes: [], approved_at: ago(1, 2) },
      proving: {
        runs: [
          {
            number: 1,
            at: ago(0, 7),
            checks: [{ name: "build", command: "pnpm build", status: "passed", log: "", log_tail: "" }],
            proofs: [{ kind: "ui", name: "Specs screenshot", status: "passed", summary: "Captured the empty Specs page.", files: [] }],
            checklist: [],
            verdicts: [],
            review: { status: "no_verdict", reason: "The agent is not signed in.", findings: [] },
            passed: false,
            explanation: "The reviewer could not run: the agent is not signed in. Fix: sign in to the agent, then run the Checks again.",
            failure: "environment",
          },
        ],
        retries_used: 0,
        stopped: "The reviewer could not run, so nothing was read. No retry was spent.",
        approved_unproved: [],
      },
      timeline: [
        entry(ago(1, 3), { type: "captured" }, "Captured: Label the empty Specs state"),
        entry(ago(0, 7), { type: "environment_problem" }, "The reviewer could not run: the agent is not signed in. No retry spent."),
      ],
    }),
  );
  const finding = "src/lib/age.ts:12";
  recs.push(
    rec(card(24, "ticket", "proving", "needs_you", "Show each card's age on the board", ago(2, 1)), {
      criteria: [crit(1, "Each card shows how long it has been in its step", "pending", "proof/24/run-1/ui/board.png")],
      plan: { summary: "An age label in the card footer.", proof_kinds: ["ui"], pr_group: [24], state: "approved", notes: [], approved_at: ago(2) },
      proving: {
        runs: [
          {
            number: 1,
            at: ago(0, 3),
            checks: [{ name: "build", command: "pnpm build", status: "passed", log: "", log_tail: "" }],
            proofs: [{ kind: "ui", name: "Board screenshot", status: "passed", summary: "Captured the board with ages.", files: [] }],
            checklist: [],
            weakened: ["The change removes 1 more test than it adds (src/lib/age.test.ts)."],
            verdicts: [{ number: 1, verdict: "shows", reason: "Each card in the screenshot has an age in its footer.", evidence: "proof/24/run-1/ui/board.png", overridden: null }],
            review: {
              status: "failed",
              reason: "Problems found.",
              findings: [
                { where: finding, tried: "Read a card moved less than a minute ago", happened: "The footer reads \"0 days\" instead of the time in minutes." },
                { where: "src/lib/age.test.ts", tried: "Looked for a test of a card that just moved", happened: "The only test compares the function with a copy of itself." },
                { where: "src/lib/age.ts", tried: "Looked for a test of an age over a year", happened: "The code handles it, but no test does.", note: true },
              ],
              e2e: { name: "End-to-end suite", command: "pnpm e2e", status: "passed", log: "", log_tail: "12 passed" },
            },
            passed: false,
            explanation: `The reviewer found problems, the first in ${finding}.`,
            failure: "wrong",
          },
        ],
        retries_used: 2,
        stopped: "The reviewer found problems and the retry limit is reached.",
        approved_unproved: [],
      },
      timeline: [
        entry(ago(2, 1), { type: "captured" }, "Captured: Show each card's age on the board"),
        entry(ago(0, 3), { type: "proving_failed" }, "Checks run 1 failed: the reviewer found problems."),
      ],
    }),
  );
  recs.push(
    rec(card(13, "ticket", "review", "idle", "Empty-state copy for the Specs page", ago(2, 8)), {
      parent: 3,
      blockedBy: [4],
      proving: {
        runs: [
          {
            number: 1,
            at: ago(0, 10),
            checks: [
              { name: "build", command: "pnpm build", status: "passed", log: "", log_tail: "" },
              { name: "test", command: "pnpm test", status: "passed", log: "", log_tail: "" },
              { name: "e2e", command: "pnpm e2e", status: "skipped", log: "", log_tail: "No browser is installed on this machine." },
            ],
            proofs: [
              {
                kind: "ui",
                name: "specs empty",
                status: "passed",
                summary: "Before and after, light and dark at 1280x800 as founder.",
                files: ["light", "dark"].flatMap((t) => [`proof/13/run-1/ui/specs-empty-before-${t}.png`, `proof/13/run-1/ui/specs-empty-after-${t}.png`]),
              },
              {
                kind: "ui",
                name: "specs narrow",
                status: "skipped",
                summary: "The before screenshot could not be captured on main: the page did not load. Only after images are stored.",
                files: ["proof/13/run-1/ui/specs-narrow-after-light.png"],
              },
            ],
            checklist: [],
            verdicts: [],
            passed: true,
            explanation: null,
          },
        ],
        retries_used: 0,
        stopped: null,
        approved_unproved: [],
      },
      proofFiles: [
        { phase: "Build", name: "notes/copy.md", missing: false, text: "Empty Specs page: \"Nothing to ship yet. Capture an idea to start.\"\n", truncated: false },
        { phase: "Build", name: "screens/specs-empty.png", missing: true, text: null, truncated: false },
      ],
      criteria: [crit(1, "An empty Specs page names one next action", "proved", "https://example.com/proof/13/specs.png")],
      timeline: [
        entry(ago(2, 8), { type: "captured" }, "Captured: Empty-state copy for the Specs page"),
        entry(ago(0, 9), { type: "pull_request_opened" }, "Draft pull request #14 opened."),
      ],
    }),
  );
  recs.push(
    rec(card(21, "ticket", "review", "idle", "Launch post for the newsletter", ago(1, 2)), {
      savesToFolder: true,
      criteria: [crit(1, "The post is under 600 words", "proved", "https://example.com/proof/21/count.txt")],
      timeline: [entry(ago(1, 2), { type: "captured" }, "Captured: Launch post for the newsletter")],
    }),
  );
  recs.push(
    rec(card(14, "review", "review", "idle", "Pull request #14: Onboarding polish", ago(0, 9)), {
      carries: [13],
      pr: {
        number: 14,
        url: "https://github.com/acme/factory-demo/pull/14",
        branch: "board/onboarding-polish",
        base: "main",
        draft: true,
        lead: 13,
        tickets: [13],
        updates: 1,
      },
      gated: [{ gate: "pull_request_ready", path: ".github/workflows/release.yml" }],
      timeline: [
        entry(ago(0, 9), { type: "pull_request_opened" }, "Draft pull request #14 opened for #13."),
        entry(ago(0, 4), { type: "pull_request_updated" }, "Pull request #14 updated after a rework."),
      ],
    }),
  );
  recs.push(
    rec(card(17, "ticket", "building", "failed", "Update the proof folder path after the rename", ago(6, 1)), {
      parent: 19,
      blockedBy: [8],
      run: { state: "failed", resumable: true, has_worktree: true, discardable: true, reason: "The agent failed: the test command was not found.", brief: null },
      criteria: [crit(1, "Proof is written under proof/<card>/run-<n>/")],
      plan: {
        summary: "Move the proof root constant and migrate existing folders.",
        proof_kinds: ["behaviour_or_data"],
        pr_group: [17],
        state: "approved",
        notes: [],
        approved_at: ago(5, 10),
      },
      timeline: [
        entry(ago(6, 1), { type: "captured" }, "Captured: Update the proof folder path after the rename"),
        entry(ago(2, 3), { type: "run_started" }, "Building started in worktree card-17."),
        entry(ago(2, 2), { type: "run_ended" }, "The agent failed: the test command was not found."),
      ],
    }),
  );

  recs.push(
    rec(card(20, "ticket", "building", "failed", "Cache the board snapshot between refreshes", ago(3, 6)), {
      run: { state: "failed", resumable: true, has_worktree: true, discardable: true, reason: "The app closed while this ran; resume or retry.", brief: null },
      criteria: [crit(1, "A refresh with no changes does not rebuild the snapshot")],
      plan: {
        summary: "Keep the last snapshot keyed by the board version and reuse it when the version is unchanged.",
        proof_kinds: ["behaviour_or_data"],
        pr_group: [20],
        state: "approved",
        notes: [],
        approved_at: ago(2, 22),
      },
      timeline: [
        entry(ago(3, 6), { type: "captured" }, "Captured: Cache the board snapshot between refreshes"),
        entry(ago(2, 22), { type: "plan_approved" }, "You approved the plan. The card is Ready."),
        entry(now - 5 * HOUR, { type: "run_started" }, "Building started in worktree card-20."),
        entry(now - 5 * HOUR + 600, { type: "run_progress" }, "Editing src/lib/board.tsx."),
        entry(now - 5 * HOUR + 1500, { type: "run_progress" }, "Running the board scenarios."),
        entry(now - 2 * HOUR, { type: "recovered" }, "The app closed while this ran; resume or retry."),
      ],
    }),
  );

  recs.push(
    rec(card(19, "spec", "building", "idle", "Harden the webhook endpoint", ago(7)), {
      criteria: [crit(1, "Abuse of one key cannot slow the others")],
    }),
  );

  // Retros: one whose change was kept, one waiting on the founder.
  const skill = (name: string, about: string, lines: string[]) => `---\nname: ${name}\ndescription: ${about}\n---\n\n${lines.join("\n")}\n`;
  const testing = ["Write the test first and see it fail.", "Name each test after what a person would see."];
  const olderRetro: RetroRecord = {
    at: ago(16),
    repo: "/Users/demo/factory-demo",
    cause: "Check unit tests failed",
    cards: [4, 9],
    mistake: "Tests relied on a fixture that only existed on one machine.",
    why: "The testing skill says how to write a test but not where its data comes from.",
    change: {
      file: ".claude/skills/testing/SKILL.md",
      before: skill("testing", "How to test here.", testing),
      text: skill("testing", "How to test here.", [...testing, "Make every fixture in the test itself, never from a file outside the repo."]),
      step: null,
      take_out: false,
    },
    state: "approved",
    problems: [],
    carried_by: 4,
    revert_of: null,
    shipped: { at: ago(12), before: { cards: 10, could: 10, met: 4, checked: 10, first_time: 5, stops: 14 } },
    judged: { at: ago(1), verdict: "keep", after: { cards: 10, could: 10, met: 1, checked: 10, first_time: 8, stops: 9 } },
  };
  recs.push(
    rec(card(2, "retro", "shipped", "idle", "Retro: Check unit tests failed", ago(16)), {
      retro: olderRetro,
      timeline: [entry(ago(16), { type: "run_ended" }, 'Retro finished. Proposes: Change the skill "testing"')],
    }),
  );
  const building = ["Read the plan, then the files it names.", "Keep the change as small as the plan allows."];
  const retro: RetroRecord = {
    at: ago(0, 3),
    repo: "/Users/demo/factory-demo",
    cause: "Check lint failed",
    cards: [8, 17],
    mistake: "Two cards reached the Checks with lint errors that one command would have shown.",
    why: "The build skill never says to run lint, so the first run of the Checks finds what the agent could have fixed itself.",
    change: {
      file: ".claude/skills/build/SKILL.md",
      before: skill("build", "How to build a card here.", building),
      text: skill("build", "How to build a card here.", [...building, "Run `pnpm lint` and fix what it finds before you commit."]),
      step: null,
      take_out: false,
    },
    state: "proposed",
    problems: [],
    carried_by: null,
    revert_of: null,
    shipped: null,
    judged: null,
  };
  recs.push(
    rec(card(15, "retro", "review", "needs_you", "Retro: Check lint failed", ago(0, 3)), {
      retro,
      timeline: [entry(ago(0, 3), { type: "run_ended" }, 'Retro finished. Proposes: Change the skill "build"')],
    }),
  );

  return { recs, readyOrder: [6, 10], nextId: 26 };
}

/** The shape a card page needs, built from one record. */
/** The demo's stand-in for when a card entered its status: its latest timeline entry. */
export const sinceOf = (r: Rec) => r.timeline.reduce((at, e) => (e.kind.type === "comment" ? at : Math.max(at, e.at)), 0) || r.card.created_at;

/** The demo's cards are issues of its made-up repo. */
export function issueOrigin(id: number) {
  return { source: "github", key: String(id), label: `#${id}`, url: `https://github.com/acme/factory-demo/issues/${id}` };
}

/** The waits the demo card's state shows: an approved plan, and what it waits for now. */
export function stopsOf(r: Rec): CardPage["stops"] {
  const since = sinceOf(r);
  const now = Math.floor(Date.now() / 1000);
  const stops: CardPage["stops"] = [];
  if (r.plan?.state === "approved") stops.push({ kind: "plan_approval", phase: "Plan", started: r.card.created_at + 3600, waited_secs: 2700, open: false });
  const kind =
    r.card.status === "needs_you" ? (r.pending ? "guard" : r.plan?.state === "proposed" ? "plan_approval" : "failure")
    : r.card.status === "failed" ? "failure"
    : r.card.status === "idle" && r.card.phase === "Review" ? "merge"
    : null;
  if (kind) stops.push({ kind, phase: r.card.phase, started: since, waited_secs: Math.max(0, now - since), open: true });
  return stops;
}

export function pageOf(r: Rec): CardPage {
  return {
    card: r.card,
    blueprint: "software",
    since: sinceOf(r),
    stops: stopsOf(r),
    // The demo board fills these in; it knows the phases.
    moves: [],
    body: r.body ?? "",
    issue_url: r.card.kind !== "review" ? r.card.origin.url : null,
    criteria: r.criteria,
    timeline: r.timeline,
    pending_comments: r.timeline.filter((e) => e.kind.type === "comment" && !e.delivered),
    questions: [],
    questions_for_founder: [],
    questions_earlier: [],
    carries: [],
    pending_approval: r.pending,
    gated_paths: r.gated,
    plan: r.plan,
    proving: r.proving,
    run: r.run ?? null,
    pull_request: r.pr,
    merging: r.merging ?? false,
    conflicted: r.conflicted ?? false,
    merge_gate_approved: r.gated.length === 0 || r.gateApproved,
    retro: r.retro,
    blueprint_update: r.blueprintUpdate ?? null,
    task: null,
    local_merge: false,
    save_delivery: r.savesToFolder && r.card.phase === "Review" ? { phase: "Save", folder: r.saveFolder ?? null } : null,
    proof_files: r.proofFiles ?? [],
    versions: [],
  };
}
