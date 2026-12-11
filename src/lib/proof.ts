import type { CardPage, ProofItem, ProvingRun } from "@/lib/engine";

/** One thing about a carried ticket that you would be merging without proof of, or decided yourself. */
export interface Note {
  ticket: number;
  text: string;
}

export interface Shot {
  /** The file's path inside its run folder, as the proof folder reads it. */
  file: string;
  side: "before" | "after";
}

export interface ShotPair {
  name: string;
  theme: string;
  before: string | null;
  after: string | null;
  /** The engine's words for the proof item these came from, used when a side is missing. */
  summary: string;
}

export interface ProofVerdict {
  proved: number;
  criteria: number;
  screenshots: number;
  gaps: Note[];
  overrides: Note[];
}

export const latestRun = (page: CardPage): ProvingRun | null => page.proving?.runs[page.proving.runs.length - 1] ?? null;

const SHOT = /^(.*)-(before|after)-([^-]+)\.png$/;

/** Screenshots by recipe and theme, from the names the engine writes: `ui/<name>-<side>-<theme>.png`. */
export function shotPairs(run: number, proofs: ProofItem[]): ShotPair[] {
  const pairs = new Map<string, ShotPair>();
  for (const item of proofs) {
    for (const link of item.files) {
      const file = link.split(`run-${run}/`)[1] ?? link;
      const found = SHOT.exec(file.replace(/^ui\//, ""));
      if (!found) continue;
      const [, name, side, theme] = found;
      const key = `${name} ${theme}`;
      const pair = pairs.get(key) ?? { name: name.replace(/-/g, " "), theme, before: null, after: null, summary: item.summary };
      pair[side as Shot["side"]] = file;
      pairs.set(key, pair);
    }
  }
  return [...pairs.values()];
}

/** What the carried tickets prove, read from each one's latest proving run. */
export function verdictOf(tickets: CardPage[], unread: number[]): ProofVerdict {
  const verdict: ProofVerdict = { proved: 0, criteria: 0, screenshots: 0, gaps: [], overrides: [] };
  for (const id of unread) verdict.gaps.push({ ticket: id, text: "Its proof could not be read." });
  for (const page of tickets) {
    const ticket = page.card.id;
    const gap = (text: string) => verdict.gaps.push({ ticket, text });
    verdict.criteria += page.criteria.length;
    for (const c of page.criteria) {
      if (c.state === "proved" || c.state === "not_applicable") {
        verdict.proved += 1;
        continue;
      }
      const sent = page.proving?.approved_unproved.includes(c.number) ? " (you sent it to Review unproved)" : "";
      gap(`Criterion ${c.number} is not proved${sent}: ${c.text}`);
    }
    const run = latestRun(page);
    if (!run) {
      gap("Carries no proof: nothing was checked on this ticket.");
      continue;
    }
    for (const check of run.checks) if (check.status !== "passed") gap(`Check "${check.name}" ${check.status === "skipped" ? "was skipped" : "failed"}.`);
    for (const proof of run.proofs) if (proof.status !== "passed") gap(`${proof.name}: ${proof.summary}`);
    for (const item of run.checklist) {
      if (item.overridden) verdict.overrides.push({ ticket, text: `Checklist "${item.item}": ${item.overridden.note}` });
      else if (item.status !== "passed") gap(`Checklist "${item.item}" ${item.status === "skipped" ? "was not scored" : "failed"}.`);
    }
    const pairs = shotPairs(run.number, run.proofs);
    for (const pair of pairs) {
      verdict.screenshots += (pair.before ? 1 : 0) + (pair.after ? 1 : 0);
      // A skipped or failed proof item is already listed; this catches a side missing from a passed one.
      const listed = run.proofs.some((p) => p.status !== "passed" && p.summary === pair.summary);
      if (!listed && (!pair.before || !pair.after)) gap(`${pair.name} (${pair.theme}) has no ${pair.before ? "after" : "before"} screenshot.`);
    }
    if (page.plan?.proof_kinds.includes("ui") && !run.proofs.some((p) => p.kind === "ui")) gap("A UI screenshot was planned and none was taken.");
  }
  return verdict;
}

const count = (n: number, one: string, many = `${one}s`) => `${n} ${n === 1 ? one : many}`;

/** The one line used on the row and at the top of the proof. */
export function verdictLine(v: ProofVerdict): string {
  return [
    v.criteria > 0 ? `${v.proved} of ${v.criteria} ${v.criteria === 1 ? "criterion" : "criteria"} proved` : "No criteria",
    v.gaps.length > 0 ? count(v.gaps.length, "gap") : "no gaps",
    v.screenshots > 0 ? count(v.screenshots, "screenshot") : "no screenshots",
  ].join(", ");
}
