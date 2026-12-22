import type { Step, WayOfWorking } from "@/lib/engine";

/** What one version of the Blueprint page does differently from another, by Blueprint and step name. */
export interface WayChanges {
  /** `blueprint / step` to what happened to it. */
  steps: Record<string, "New" | "Changed">;
  /** `blueprint / step` to the settings that differ, in words. */
  what: Record<string, string[]>;
  removed: string[];
  /** When it was accepted, in seconds; 0 for a draft not yet accepted. */
  at: number;
}

const key = (blueprint: string, step: string) => `${blueprint} / ${step}`;

const LABELS: [keyof Step, string][] = [
  ["do", "what to do"],
  ["who", "who does it"],
  ["skills", "skills"],
  ["check", "what is checked"],
  ["approve", "approval stop"],
  ["when", "when it happens"],
  ["end_when", "when the card ends"],
  ["tools", "tools"],
  ["provider", "provider"],
  ["model", "model"],
];
const same = (a: unknown, b: unknown) => JSON.stringify(a ?? null) === JSON.stringify(b ?? null);
const differs = (a: Step, b: Step) => LABELS.filter(([k]) => !same(a[k], b[k])).map(([, label]) => label);

export function wayChanges(before: WayOfWorking, after: WayOfWorking): WayChanges {
  const was = new Map(before.outline.blueprints.flatMap((w) => w.steps.map((s) => [key(w.name, s.step.name), s.step] as const)));
  const steps: WayChanges["steps"] = {};
  const what: WayChanges["what"] = {};
  for (const w of after.outline.blueprints) {
    for (const { step } of w.steps) {
      const k = key(w.name, step.name);
      const old = was.get(k);
      if (old === undefined) steps[k] = "New";
      else {
        const d = differs(old, step);
        if (d.length) {
          steps[k] = "Changed";
          what[k] = d;
        }
      }
      was.delete(k);
    }
    const old = before.outline.blueprints.find((x) => x.name === w.name);
    if (old && !same(old.checker, w.checker)) steps[key(w.name, "Checks")] = "Changed";
    if (old && !same(old.deliver, w.deliver)) steps[key(w.name, "Delivery")] = "Changed";
  }
  return { steps, what, removed: [...was.keys()], at: 0 };
}

/** The last accepted change per project, shown until dismissed. Kept for this run of the app. */
const updates = new Map<string, WayChanges>();

export function recordUpdate(folder: string, changes: WayChanges) {
  updates.set(folder, { ...changes, at: Math.floor(Date.now() / 1000) });
}
export const lastUpdate = (folder: string) => updates.get(folder) ?? null;
export function dismissUpdate(folder: string) {
  updates.delete(folder);
}
