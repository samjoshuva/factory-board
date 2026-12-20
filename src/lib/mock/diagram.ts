/**
 * The demo's stand-in for the engine's `diagram.rs`: a Blueprint's paths as the board would follow
 * them, and a card's route read from its timeline. Keep in step with the engine.
 */
import type { Diagram, DiagramPath, PhaseSummary, TimelineEntry } from "@/lib/engine";

interface Declared {
  paths?: { to: string; when: string | null }[];
  approved?: string;
  changes?: string;
}

const unquote = (s: string) => s.replace(/^["']|["']$/g, "");

/** The `{ to, when }` entries written on one line. */
function destinations(line: string): { to: string; when: string | null }[] {
  return [...line.matchAll(/\{((?:"[^"]*"|[^}"])*)\}/g)].flatMap(([, body]) => {
    const to = /\bto\s*=\s*"([^"]*)"/.exec(body);
    const when = /\bwhen\s*=\s*"([^"]*)"/.exec(body);
    return to ? [{ to: to[1], when: when?.[1] ?? null }] : [];
  });
}

/** The Inbox destinations one Blueprint writes: `inbox = [...]`, or `[[blueprints.x.inbox]]` tables. */
export function inboxIn(text: string, blueprint: string): { to: string; when: string | null }[] {
  const out: { to: string; when: string | null }[] = [];
  let table = "";
  let inList = false;
  for (const raw of text.split("\n")) {
    const line = raw.trim();
    if (line.startsWith("[")) {
      table = line;
      inList = false;
      if (line === `[[blueprints.${blueprint}.inbox]]`) out.push({ to: "", when: null });
      continue;
    }
    if (table === `[[blueprints.${blueprint}.inbox]]`) {
      const kv = /^(to|when)\s*=\s*"([^"]*)"/.exec(line);
      if (kv) out[out.length - 1][kv[1] as "to" | "when"] = kv[2];
      continue;
    }
    if (table !== `[blueprints.${blueprint}]`) continue;
    if (/^inbox\s*=/.test(line)) inList = true;
    if (inList) {
      out.push(...destinations(line));
      if (/\]\s*(#.*)?$/.test(line)) inList = false;
    }
  }
  return out;
}

/** The `paths`, `approved` and `changes` written for each phase of one Blueprint (or its override). */
function declaredIn(text: string, blueprint: string): Map<string, Declared> {
  const out = new Map<string, Declared>();
  let phase: Declared | null = null;
  let inPaths = false;
  for (const raw of text.split("\n")) {
    const line = raw.trim();
    const override = /^\[blueprints\.([^.\]]+)\.override\.([^\]]+)\]$/.exec(line);
    if (line.startsWith("[")) {
      inPaths = false;
      phase = null;
      if (override?.[1] === blueprint) out.set(unquote(override[2]), (phase = {}));
      else if (line === `[[blueprints.${blueprint}.phases]]`) phase = {};
      continue;
    }
    if (!phase) continue;
    const name = /^name\s*=\s*(.*)$/.exec(line);
    if (name) out.set(unquote(name[1]), phase);
    const gate = /^(approved|changes)\s*=\s*(.*)$/.exec(line);
    if (gate) phase[gate[1] as "approved" | "changes"] = unquote(gate[2]);
    if (/^paths\s*=/.test(line)) {
      inPaths = true;
      phase.paths = [];
    }
    if (inPaths) {
      phase.paths!.push(...destinations(line));
      if (/\]\s*(#.*)?$/.test(line)) inPaths = false;
    }
  }
  return out;
}

export function diagramOf(text: string, blueprint: string, base: string | null | undefined, phases: PhaseSummary[]): Diagram {
  const declared = new Map(base ? declaredIn(text, base) : []);
  for (const [name, own] of declaredIn(text, blueprint)) declared.set(name, { ...declared.get(name), ...own });
  const delivery = phases.find((p) => p.step === "deliver")?.name;
  // Done on an approval goes through the delivery; written in `paths` or `inbox` it delivers nothing.
  const listed = (to: string | undefined) => (to === "Done" || phases.some((p) => p.name === to) ? to : undefined);
  const gated = (to: string | undefined) => (to === "Done" ? (delivery ?? "Done") : listed(to));
  const own = inboxIn(text, blueprint);
  const inbox = (own.length || !base ? own : inboxIn(text, base)).filter((x) => listed(x.to));
  const paths: Omit<DiagramPath, "back">[] = inbox.length
    ? inbox.map((x) => ({ from: "Inbox", to: listed(x.to)!, kind: "next", when: x.when }))
    : [{ from: "Inbox", to: phases[0]?.name ?? "Done", kind: "next", when: null }];
  phases.forEach((p, i) => {
    const add = (to: string, kind: "next" | "fail", when: string | null = null) => paths.push({ from: p.name, to, kind, when });
    if (p.step === "deliver") return add("Done", "next");
    const own = declared.get(p.name) ?? {};
    const next = phases[i + 1]?.name ?? "Done";
    const agentBefore = phases.slice(0, i).reverse().find((x) => x.step === "agent" && !(x.waits && phases.indexOf(x) === 0))?.name;
    if (p.step === "approval") add(gated(own.approved) ?? next, "next");
    else {
      const written = (own.paths ?? []).filter((x) => listed(x.to));
      for (const x of written) add(x.to, "next", x.when);
      if (!written.length) add(next, "next");
    }
    if (p.step === "approval" || p.step === "checks") {
      const back = (p.step === "approval" ? gated(own.changes) : listed(p.on_fail?.back_to)) ?? agentBefore;
      if (back) add(back, "fail");
    }
  });
  return {
    nodes: [{ name: "Inbox", step: null, waits: false }, ...phases.map((p) => ({ name: p.name, step: p.step, waits: p.waits })), { name: "Done", step: null, waits: false }],
    paths: paths.map((p) => ({ ...p, back: p.kind === "fail" || !reaches(paths, p.from, p.to) })),
  };
}

/** Whether some route from the Inbox gets to `target` without having been in `avoiding`. */
function reaches(paths: Omit<DiagramPath, "back">[], target: string, avoiding: string): boolean {
  const seen = new Set<string>();
  const todo = ["Inbox"];
  while (todo.length) {
    const at = todo.pop()!;
    if (at === avoiding || seen.has(at)) continue;
    seen.add(at);
    todo.push(...paths.filter((p) => p.from === at).map((p) => p.to));
  }
  return seen.has(target);
}

/** Each move's two ends and where the card is now, as the engine reads a timeline. */
export function routeOf(diagram: Diagram, phase: string, timeline: TimelineEntry[]): string[] {
  const out: string[] = [];
  const delivery = diagram.nodes.find((n) => n.step === "deliver")?.name;
  const go = (to: string) => {
    const last = out[out.length - 1];
    if (last === to) return;
    if (to === "Done" && delivery && diagram.nodes.find((n) => n.name === last)?.step === "approval") out.push(delivery);
    out.push(to);
  };
  if (timeline.some((e) => e.kind.type === "captured" || e.kind.type === "imported")) go("Inbox");
  for (const e of timeline) {
    if (e.kind.type === "moved") {
      go(e.kind.from);
      go(e.kind.to);
    }
  }
  go(phase);
  return out;
}
