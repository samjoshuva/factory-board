import { checksAfter } from "@/lib/steps";
import type { AgentPick, BlueprintOutline, Deliver, Step } from "@/lib/engine";

/**
 * The demo's stand-in for the engine reading and writing a Blueprint file: enough TOML for the files
 * it makes itself, and the engine's main refusals. Writing drops comments.
 */
export interface FlowFile {
  default: string;
  blueprints: Record<string, { labels: string[]; deliver: Deliver | null; checker: AgentPick | null; steps: Step[] }>;
}

export const OLD_FORMAT = "This file uses the old format. Start from a Template or describe how you work.";

type Table = Record<string, unknown>;

function readToml(text: string): Table {
  let at = 0;
  const skip = () => {
    const found = /^(?:\s|,|#[^\n]*)*/.exec(text.slice(at));
    at += found![0].length;
  };
  const take = (rx: RegExp): string => {
    const found = rx.exec(text.slice(at));
    if (!found) throw new Error(`line ${text.slice(0, at).split("\n").length}: cannot be read.`);
    at += found[0].length;
    return found[0];
  };
  const value = (): unknown => {
    skip();
    if (text.startsWith('"""', at)) return take(/^"""[\s\S]*?"""/).slice(3, -3).replace(/^\n/, "");
    if (text[at] === '"') return JSON.parse(take(/^"(?:[^"\\\n]|\\.)*"/));
    if (text[at] === "[" || text[at] === "{") {
      const list = text[at++] === "[";
      const out: unknown[] = [];
      const table: Table = {};
      for (skip(); text[at] !== (list ? "]" : "}"); skip()) {
        if (list) out.push(value());
        else {
          const key = take(/^[\w-]+/);
          take(/^\s*=/);
          table[key] = value();
        }
      }
      at++;
      return list ? out : table;
    }
    const word = take(/^(true|false|-?\d+)/);
    return word === "true" ? true : word === "false" ? false : Number(word);
  };
  const root: Table = {};
  let here = root;
  for (skip(); at < text.length; skip()) {
    if (text[at] === "[") {
      const [, open, path] = /^(\[+)([^\]]+)\]+/.exec(take(/^\[+[^\]\n]+\]+/))!;
      const keys = path.split(".").map((k) => k.trim().replace(/^"|"$/g, ""));
      const last = keys.pop()!;
      const parent = keys.reduce<Table>((t, k) => (t[k] ??= {}) as Table, root);
      if (open === "[[") ((parent[last] ??= []) as Table[]).push((here = {}));
      else here = (parent[last] ??= {}) as Table;
    } else {
      const key = take(/^[\w-]+/);
      take(/^\s*=/);
      here[key] = value();
    }
  }
  return root;
}

/** The file's Blueprints, or a thrown reason why it cannot be read. */
export function readFlows(text: string): FlowFile {
  const t = readToml(text);
  if (t.version !== 2) throw new Error(OLD_FORMAT);
  const blueprints: FlowFile["blueprints"] = {};
  for (const [name, b] of Object.entries((t.blueprints ?? {}) as Record<string, Table>)) {
    blueprints[name] = {
      labels: (b.labels ?? []) as string[],
      deliver: (b.deliver ?? null) as Deliver | null,
      checker: (b.checker ?? null) as AgentPick | null,
      steps: (b.steps ?? []) as Step[],
    };
  }
  const names = Object.keys(blueprints);
  const dflt = (t.default as string | undefined) ?? (names.length === 1 ? names[0] : "");
  return { default: dflt, blueprints };
}

const q = (v: unknown): string => {
  if (Array.isArray(v)) return `[${v.map(q).join(", ")}]`;
  if (v && typeof v === "object")
    return `{ ${Object.entries(v)
      .filter(([, x]) => x !== null && x !== undefined && x !== "")
      .map(([k, x]) => `${k} = ${q(x)}`)
      .join(", ")} }`;
  return JSON.stringify(v);
};

const STEP_KEYS = ["name", "who", "when", "do", "skills", "check", "approve", "end_when", "tools", "provider", "model"] as const;

export function writeFlows(file: FlowFile): string {
  const out = ["version = 2"];
  if (file.default && Object.keys(file.blueprints).length > 1) out.push(`default = ${q(file.default)}`);
  for (const [name, b] of Object.entries(file.blueprints)) {
    out.push("", `[blueprints.${name}]`);
    if (b.labels.length) out.push(`labels = ${q(b.labels)}`);
    if (b.deliver) out.push(`deliver = ${q(b.deliver)}`);
    if (b.checker && Object.values(b.checker).some(Boolean)) out.push(`checker = ${q(b.checker)}`);
    for (const step of b.steps) {
      out.push("", `[[blueprints.${name}.steps]]`);
      for (const key of STEP_KEYS) {
        const v = step[key];
        if (v === undefined || v === null || v === false || v === "" || (Array.isArray(v) && !v.length) || (key === "who" && v === "agent")) continue;
        out.push(key === "check" ? `check = [\n${(v as string[]).map((c) => `  ${q(c)},`).join("\n")}\n]` : `${key} = ${q(v)}`);
      }
    }
  }
  return `${out.join("\n")}\n`;
}

const RESERVED = ["inbox", "checks", "review", "done"];

/** What the engine's outline says of this text. `stepProblems` adds what only the board knows, such as a missing skill. */
export function outlineFlows(text: string, stepProblems: (step: Step) => string[] = () => []): Omit<BlueprintOutline, "on_disk"> {
  let file: FlowFile;
  try {
    file = readFlows(text);
  } catch (e) {
    const why = [(e as Error).message];
    return { blueprints: [], problems: why, file_problems: why };
  }
  const fileProblems: string[] = [];
  if (!file.blueprints[file.default]) fileProblems.push(`default blueprint "${file.default}" is not defined. Fix: name one of the blueprints.`);
  const onSteps: string[] = [];
  const blueprints = Object.entries(file.blueprints)
    .sort(([a], [b]) => a.localeCompare(b))
    .map(([name, b]) => {
      if (!b.steps.length) fileProblems.push(`blueprint "${name}" has no steps. Fix: add one.`);
      const after = checksAfter(b.steps, b.deliver);
      const steps = b.steps.map((step, i) => {
        const problems = stepProblems(step);
        if (!step.name?.trim()) problems.push("the name is empty.");
        else if (RESERVED.includes(step.name.trim().toLowerCase())) problems.push("Inbox, Checks, Review and Done are places the board keeps. Fix: pick another name.");
        if (b.steps.findIndex((s) => s.name === step.name) < i) problems.push("two steps have this name.");
        if (step.provider && step.provider !== "claude") problems.push(`the board cannot run an agent called "${step.provider}". Fix: use claude, or remove provider.`);
        onSteps.push(...problems.map((p) => `blueprint "${name}", step "${step.name}": ${p}`));
        const plan = i === 0 && !!step.approve && step.who !== "you" && b.steps.slice(1).some((s) => s.who !== "you");
        return { step, plan, checks_follow: i === after, problems };
      });
      return { name, is_default: name === file.default, labels: b.labels, deliver: b.deliver, checker: b.checker, steps };
    });
  return fileProblems.length
    ? { blueprints: [], problems: fileProblems, file_problems: fileProblems }
    : { blueprints, problems: onSteps, file_problems: [] };
}

/** The file with one more thing that must be true of the last step's result, as a change in words adds. */
export function addCheck(text: string, sentence: string): string {
  const file = readFlows(text);
  const steps = file.blueprints[file.default]?.steps ?? [];
  const last = steps[steps.length - 1];
  if (last) last.check = [...(last.check ?? []), sentence];
  return writeFlows(file);
}
