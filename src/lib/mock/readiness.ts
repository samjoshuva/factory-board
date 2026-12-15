import type { ProjectReadiness, ReadinessItem, ReadinessView, TryingView, WaitingCard } from "@/lib/engine";

const nowSec = () => Math.floor(Date.now() / 1000);
const delay = <T>(value: T, ms = 60): Promise<T> => new Promise((resolve) => setTimeout(() => resolve(value), ms));

const ready = (name: string, note: string | null = null): ReadinessItem => ({ name, state: "ready", ran: null, output: null, fix: null, waits_for: null, note });
const notSetUp = (name: string, note: string): ReadinessItem => ({ name, state: "not_set_up", ran: null, output: null, fix: null, waits_for: null, note });

/** Every item fine: what a Project that was tried and works shows. */
const WORKING: ReadinessItem[] = [
  ready("Project file"),
  ready("Agent"),
  ready("Command sandbox"),
  ready("Setup", "pnpm install"),
  ready("Check build", "pnpm build"),
  ready("Screenshot recipe web"),
  notSetUp("Behaviour proof", "The project file has no [proof.behaviour] test."),
  ready("Delivery secret NPM_TOKEN"),
];

/** `?demo=notready`: a Check that fails on the base branch, and no browser for the screenshot recipe. */
const BROKEN: ReadinessItem[] = [
  ready("Project file"),
  ready("Agent"),
  ready("Command sandbox"),
  ready("Setup", "pnpm install"),
  {
    name: "Check build",
    state: "not_ready",
    ran: "pnpm build",
    output: "src/lib/age.ts(14,9): error TS2322: Type 'string' is not assignable to type 'number'.\nsrc/lib/age.ts(22,3): error TS2304: Cannot find name 'rounded'.\n\nFound 2 errors in 1 file.",
    fix: "The base branch does not build. Fix it on main, or ask for a fix, then try again.",
    waits_for: null,
    note: null,
  },
  {
    name: "Screenshot recipe web",
    state: "not_ready",
    ran: "screenshot web",
    output: "The screenshot browser is not installed.",
    fix: "Install the browser the board takes screenshots with, then try again.",
    waits_for: null,
    note: null,
  },
  notSetUp("Behaviour proof", "The project file has no [proof.behaviour] test."),
  ready("Delivery secret NPM_TOKEN"),
];

/** The demo's way of trying the Project: a pass that takes a few seconds, item by item, and what Cards wait for it. */
export function createReadiness(opts: {
  broken: boolean;
  /** Ready-band Cards to hold when the Project is not ready. */
  holdable: () => number[];
  /** What the demo does to start a Card: used for "Start anyway". */
  start: (card: number, note: string) => Promise<void>;
  browserInstalled: () => boolean;
}) {
  let items = opts.broken ? BROKEN : WORKING;
  let madeAt = nowSec() - 240;
  let trying: TryingView | null = null;
  let stopped = false;
  const released = new Set<number>();
  let timers: ReturnType<typeof setTimeout>[] = [];

  const waiting = (): WaitingCard[] => {
    const bad = items.filter((i) => i.state === "not_ready").map((i) => i.name);
    if (bad.length === 0) return [];
    return opts.holdable().filter((c) => !released.has(c)).slice(0, 2).map((card) => ({ card, waits: bad }));
  };

  const view = (): ReadinessView => ({ items, base_commit: "a1b2c3d4e5f6", made_at: madeAt, ready: !items.some((i) => i.state === "not_ready"), trusted: true });

  const finish = () => {
    trying = null;
    madeAt = nowSec();
    // The screenshot browser that was missing is there now, so that item works.
    items = items.map((i) => (i.name.startsWith("Screenshot") && i.state === "not_ready" && opts.browserInstalled() ? ready(i.name) : i));
  };

  return {
    read: async (_repo: string): Promise<ProjectReadiness> => delay({ view: view(), trying, waiting: waiting(), now: nowSec() }),
    tryNow: async (_repo: string): Promise<void> => {
      if (trying) return;
      stopped = false;
      const start = nowSec();
      const names = items.map((i) => i.name);
      trying = { started_at: start, item: names[0] ?? null, item_since: start };
      names.forEach((name, i) => {
        timers.push(
          setTimeout(() => {
            if (!trying || stopped) return;
            if (i === names.length - 1) return finish();
            trying = { started_at: start, item: names[i + 1], item_since: nowSec() };
          }, (i + 1) * 1200),
        );
      });
      return delay(undefined);
    },
    stop: async (): Promise<boolean> => {
      const was = trying !== null;
      stopped = true;
      timers.forEach(clearTimeout);
      timers = [];
      trying = null;
      return delay(was);
    },
    startAnyway: async (card: number, note: string): Promise<void> => {
      if (note.trim() === "") throw new Error("a note is needed to start a Card anyway. Fix: say why it should go ahead, for example what you checked yourself.");
      released.add(card);
      await opts.start(card, note.trim());
    },
    /** Whether a Card's first start is held, and for what. */
    holds: (card: number): string[] | null => waiting().find((w) => w.card === card)?.waits ?? null,
  };
}
