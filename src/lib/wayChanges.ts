import type { PhaseSummary, WayOfWorking } from "@/lib/engine";

/** What one version of "How you work" does differently from another, by Blueprint and phase name. */
export interface WayChanges {
  /** `blueprint / phase` to what happened to it. */
  phases: Record<string, "New" | "Changed">;
  /** `blueprint / phase` to the settings that differ, in words. */
  what: Record<string, string[]>;
  removed: string[];
  /** When it was accepted, in seconds; 0 for a draft not yet accepted. */
  at: number;
}

const key = (blueprint: string, phase: string) => `${blueprint} / ${phase}`;
/** `changed` compares a phase with its base Blueprint, not with the version before. */
const shape = (p: PhaseSummary) => JSON.stringify({ ...p, changed: undefined });

const LABELS: [keyof PhaseSummary, string][] = [
  ["goal", "what it is for"],
  ["prompt", "instructions"],
  ["done_when", "finished when"],
  ["skills", "skills"],
  ["tools", "tools"],
  ["waits", "approval stop"],
  ["question", "question"],
  ["paths", "where it goes next"],
  ["on_fail", "if it fails"],
  ["commands", "commands"],
  ["checklist", "checklist"],
  ["project_checks", "project checks"],
  ["judge_criteria", "criteria judge"],
  ["review", "review"],
  ["file", "file"],
  ["pull_request", "pull request"],
  ["save_to_folder", "save to folder"],
  ["step", "kind of step"],
];
const differs = (a: PhaseSummary, b: PhaseSummary) => LABELS.filter(([k]) => JSON.stringify(a[k] ?? null) !== JSON.stringify(b[k] ?? null)).map(([, label]) => label);

export function wayChanges(before: WayOfWorking, after: WayOfWorking): WayChanges {
  const was = new Map(before.outline.blueprints.flatMap((w) => w.phases.map((p) => [key(w.name, p.name), p] as const)));
  const phases: WayChanges["phases"] = {};
  const what: WayChanges["what"] = {};
  for (const w of after.outline.blueprints) {
    for (const p of w.phases) {
      const before = was.get(key(w.name, p.name));
      if (before === undefined) phases[key(w.name, p.name)] = "New";
      else if (shape(before) !== shape(p)) {
        phases[key(w.name, p.name)] = "Changed";
        what[key(w.name, p.name)] = differs(before, p);
      }
      was.delete(key(w.name, p.name));
    }
  }
  return { phases, what, removed: [...was.keys()], at: 0 };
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
