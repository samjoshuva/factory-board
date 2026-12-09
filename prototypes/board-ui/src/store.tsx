// PROTOTYPE: in-memory state only. Wipe me.
import { createContext, useContext, useReducer, type ReactNode } from "react";

export type Phase = "inbox" | "planning" | "ready" | "building" | "proving" | "review" | "shipped";
export type Status = "idle" | "running" | "needs-you" | "failed" | "blocked";
export type Criterion = { text: string; state: "proved" | "unproved" | "na"; evidence?: string };
export type Card = {
  id: string;
  kind: "idea" | "ticket" | "review";
  title: string;
  phase: Phase;
  status: Status;
  spec?: string;
  ask?: string; // what the card needs from the founder, in plain words
  proofKinds?: string[];
  criteria?: Criterion[];
  tickets?: string[]; // for review cards
  pr?: string;
  timeline: string[];
};

export const PHASES: { key: Phase; label: string; kind: "resting" | "working" | "terminal" }[] = [
  { key: "inbox", label: "Inbox", kind: "resting" },
  { key: "planning", label: "Planning", kind: "working" },
  { key: "ready", label: "Ready", kind: "resting" },
  { key: "building", label: "Building", kind: "working" },
  { key: "proving", label: "Proving", kind: "working" },
  { key: "review", label: "Review", kind: "resting" },
  { key: "shipped", label: "Shipped", kind: "terminal" },
];

export const GATE_LABEL: Partial<Record<Phase, string>> = {
  planning: "Approve plan",
  proving: "Send to review",
  review: "Merge",
};

const t = (s: string) => s;
const seed: Card[] = [
  { id: "c1", kind: "idea", title: "Show a client's next renewal on the Today page", phase: "inbox", status: "idle", timeline: [t("Captured from phone (inbox label)")] },
  { id: "c2", kind: "idea", title: "Employees can't see tasks assigned to them on mobile", phase: "inbox", status: "idle", timeline: [t("Captured 07:42")] },
  {
    id: "c3", kind: "ticket", title: "Plan: stop Today claiming all clear", phase: "planning", status: "needs-you", spec: "Today page honesty",
    ask: "Plan is ready. Proof kinds proposed: UI, behaviour. Approve the plan to move it to Ready.",
    proofKinds: ["UI", "Behaviour"],
    criteria: [
      { text: "Today never says all clear while any task is late", state: "unproved" },
      { text: "Empty state names the next step", state: "unproved" },
      { text: "Works at phone width, light and dark", state: "unproved" },
    ],
    timeline: ["Agent drafted plan (3 steps)", "Waiting for your approval"],
  },
  {
    id: "c4", kind: "ticket", title: "Show team's stuck work on Today", phase: "ready", status: "idle", spec: "Today page honesty", criteria: [{ text: "Manager sees stuck tasks grouped by person", state: "unproved" }],
    proofKinds: ["UI"], timeline: ["Approved 08:05"],
  },
  {
    id: "c5", kind: "ticket", title: "Promise date and risk in Project header", phase: "building", status: "running", spec: "Project promise",
    criteria: [{ text: "Header shows promise date, risk, waiting-on", state: "unproved" }, { text: "Client rules respected", state: "unproved" }],
    proofKinds: ["UI", "Behaviour"], timeline: ["Worktree created: feat/project-promise", "Agent running (step 4 of 7)"],
  },
  {
    id: "c6", kind: "ticket", title: "Today first load is slow", phase: "building", status: "blocked", spec: "Today speed",
    ask: "Blocked by: Cold start investigation", proofKinds: ["Performance"], timeline: ["Waiting on a closed dependency"],
  },
  {
    id: "c7", kind: "ticket", title: "Late tasks link to their Project", phase: "proving", status: "needs-you", spec: "Today page honesty",
    ask: "The agent tried to run a migration against a shared database and was stopped. Approve once, approve for this card, or deny with a note.",
    proofKinds: ["UI", "Behaviour"],
    criteria: [
      { text: "Late task row links to its Project", state: "proved", evidence: "before/after screenshots, phone, light+dark" },
      { text: "Link respects Scope", state: "proved", evidence: "test: today-late-link.test.ts" },
      { text: "No extra queries on /today", state: "unproved" },
    ],
    timeline: ["Checks: typecheck pass, lint pass, tests pass", "verify-feature: no P1", "Blocked: migration on shared DB", "Waiting for your decision"],
  },
  {
    id: "c8", kind: "ticket", title: "Fix Today numbers", phase: "review", status: "needs-you", spec: "Today page honesty",
    ask: "PR is ready. Gate badge: touches packages/db migrations. Review that part of the diff, then merge.",
    proofKinds: ["UI"], pr: "#1090",
    criteria: [
      { text: "Counts match the list below them", state: "proved", evidence: "screenshots + test" },
      { text: "Numbers refresh after completing a task", state: "proved", evidence: "test: today-counts.test.ts" },
    ],
    timeline: ["Draft PR #1090 opened", "Checks green", "Marked ready for review"],
  },
  {
    id: "c9", kind: "review", title: "PR #1090: Today fixes (2 tickets)", phase: "review", status: "needs-you", pr: "#1090", tickets: ["c8", "c7"],
    ask: "Merge when ready. Method: squash into develop.", timeline: ["Opened by the board after Proving"],
  },
  { id: "c10", kind: "ticket", title: "Rename Brain Event labels", phase: "shipped", status: "idle", spec: "Chores", timeline: ["Merged in #1081"] },
  { id: "c11", kind: "ticket", title: "Skills page read-only for Members", phase: "proving", status: "running", spec: "Skills", proofKinds: ["UI"], timeline: ["Checks running (3 of 4)"] },
  { id: "c12", kind: "ticket", title: "Schedule run failure notice", phase: "building", status: "failed", spec: "Schedules", ask: "Failed twice. Test 'schedule-run-failure' still red. See the explanation.", proofKinds: ["Behaviour"], timeline: ["Retry 1 failed", "Retry 2 failed", "Stopped: needs you"] },
];

type State = { cards: Card[] };
type Action =
  | { type: "capture"; title: string }
  | { type: "approve"; id: string; scope: "once" | "card" }
  | { type: "deny"; id: string; note: string }
  | { type: "comment"; id: string; text: string }
  | { type: "move"; id: string; phase: Phase };

const next: Partial<Record<Phase, Phase>> = { inbox: "planning", planning: "ready", ready: "building", building: "proving", proving: "review", review: "shipped" };

function reducer(s: State, a: Action): State {
  const upd = (id: string, f: (c: Card) => Card) => ({ cards: s.cards.map((c) => (c.id === id ? f(c) : c)) });
  switch (a.type) {
    case "capture":
      return { cards: [{ id: "n" + s.cards.length, kind: "idea", title: a.title, phase: "inbox", status: "idle", timeline: ["Captured just now"] }, ...s.cards] };
    case "approve":
      return upd(a.id, (c) => {
        const to = next[c.phase] ?? c.phase;
        const merged = c.phase === "review";
        return { ...c, phase: to, status: to === "shipped" ? "idle" : to === "ready" ? "idle" : "running", ask: undefined,
          timeline: [...c.timeline, merged ? "You clicked Merge" : `You approved (${a.scope === "card" ? "for this card" : "once"})`] };
      });
    case "deny":
      return upd(a.id, (c) => ({ ...c, status: "idle", phase: c.phase === "proving" ? "building" : c.phase, ask: undefined, timeline: [...c.timeline, `You denied: ${a.note || "no note"}`] }));
    case "comment":
      return upd(a.id, (c) => ({ ...c, timeline: [...c.timeline, `You: ${a.text}`] }));
    case "move":
      return upd(a.id, (c) => ({ ...c, phase: a.phase, status: "idle", timeline: [...c.timeline, `You moved it to ${a.phase}`] }));
  }
}

const Ctx = createContext<{ cards: Card[]; dispatch: (a: Action) => void } | null>(null);
export function StoreProvider({ children }: { children: ReactNode }) {
  const [s, dispatch] = useReducer(reducer, { cards: seed });
  return <Ctx.Provider value={{ cards: s.cards, dispatch }}>{children}</Ctx.Provider>;
}
export const useStore = () => useContext(Ctx)!;
