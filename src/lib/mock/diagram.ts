/**
 * The demo's stand-in for the engine's `diagram.rs`: a Workflow's paths as the board would follow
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

/** The Inbox destinations one Workflow writes: `inbox = [...]`, or `[[workflows.x.inbox]]` tables. */
export function inboxIn(text: string, workflow: string): { to: string; when: string | null }[] {
  const out: { to: string; when: string | null }[] = [];
  let table = "";
  let inList = false;
  for (const raw of text.split("\n")) {
    const line = raw.trim();
    if (line.startsWith("[")) {
      table = line;
      inList = false;
      if (line === `[[workflows.${workflow}.inbox]]`) out.push({ to: "", when: null });
      continue;
    }
    if (table === `[[workflows.${workflow}.inbox]]`) {
      const kv = /^(to|when)\s*=\s*"([^"]*)"/.exec(line);
      if (kv) out[out.length - 1][kv[1] as "to" | "when"] = kv[2];
      continue;
    }
    if (table !== `[workflows.${workflow}]`) continue;
    if (/^inbox\s*=/.test(line)) inList = true;
    if (inList) {
      out.push(...destinations(line));
      if (/\]\s*(#.*)?$/.test(line)) inList = false;
    }
  }
  return out;
}

/** The `paths`, `approved` and `changes` written for each phase of one Workflow (or its override). */
function declaredIn(text: string, workflow: string): Map<string, Declared> {
  const out = new Map<string, Declared>();
  let phase: Declared | null = null;
  let inPaths = false;
  for (const raw of text.split("\n")) {
    const line = raw.trim();
    const override = /^\[workflows\.([^.\]]+)\.override\.([^\]]+)\]$/.exec(line);
    if (line.startsWith("[")) {
      inPaths = false;
      phase = null;
      if (override?.[1] === workflow) out.set(unquote(override[2]), (phase = {}));
      else if (line === `[[workflows.${workflow}.phases]]`) phase = {};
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

export function diagramOf(text: string, workflow: string, base: string | null | undefined, phases: PhaseSummary[]): Diagram {
  const declared = new Map(base ? declaredIn(text, base) : []);
  for (const [name, own] of declaredIn(text, workflow)) declared.set(name, { ...declared.get(name), ...own });
  const delivery = phases.find((p) => p.step === "deliver")?.name;
  const known = (to: string | undefined) => (to === "Done" || phases.some((p) => p.name === to) ? (to === "Done" ? (delivery ?? "Done") : to) : undefined);
  const own = inboxIn(text, workflow);
  const inbox = (own.length || !base ? own : inboxIn(text, base)).filter((x) => known(x.to));
  const paths: DiagramPath[] = inbox.length
    ? inbox.map((x) => ({ from: "Inbox", to: known(x.to)!, kind: "next", when: x.when }))
    : [{ from: "Inbox", to: phases[0]?.name ?? "Done", kind: "next", when: null }];
  phases.forEach((p, i) => {
    const add = (to: string, kind: "next" | "fail", when: string | null = null) => paths.push({ from: p.name, to, kind, when });
    if (p.step === "deliver") return add("Done", "next");
    const own = declared.get(p.name) ?? {};
    const next = phases[i + 1]?.name ?? "Done";
    const agentBefore = phases.slice(0, i).reverse().find((x) => x.step === "agent" && !(x.waits && phases.indexOf(x) === 0))?.name;
    if (p.step === "approval") add(known(own.approved) ?? next, "next");
    else {
      const listed = (own.paths ?? []).filter((x) => known(x.to));
      for (const x of listed) add(known(x.to)!, "next", x.when);
      if (!listed.length) add(next, "next");
    }
    if (p.step === "approval" || p.step === "checks") {
      const back = (p.step === "approval" ? known(own.changes) : known(p.on_fail?.back_to)) ?? agentBefore;
      if (back) add(back, "fail");
    }
  });
  return {
    nodes: [{ name: "Inbox", step: null, waits: false }, ...phases.map((p) => ({ name: p.name, step: p.step, waits: p.waits })), { name: "Done", step: null, waits: false }],
    paths,
  };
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
