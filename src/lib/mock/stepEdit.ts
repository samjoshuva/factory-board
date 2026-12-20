import type { PhaseSummary, StepEdit, BlueprintSummary } from "@/lib/engine";

/**
 * The demo's stand-in for the engine's step editor: the same rules on the demo's line-based reading
 * of the file. Only the settings that differ are rewritten.
 */
const q = (s: string) => JSON.stringify(s);
const list = (items: string[]) => `[${items.map(q).join(", ")}]`;
const clean = (items: string[]) => items.map((s) => s.trim()).filter(Boolean);
const same = (a: unknown, b: unknown) => JSON.stringify(a) === JSON.stringify(b);

/** Each setting that differs, as TOML; `null` takes the line out. */
function changed(was: Partial<PhaseSummary>, e: StepEdit): Record<string, string | null> {
  const out: Record<string, string | null> = {};
  const text = (key: string, old: string | null | undefined, next: string) => {
    if ((old ?? "").trim() !== next.trim()) out[key] = next.trim() ? q(next.trim()) : null;
  };
  const flag = (key: string, old: boolean | undefined, next: boolean) => {
    if (!!old !== next) out[key] = next ? "true" : null;
  };
  const items = (key: string, old: string[] | undefined, next: string[]) => {
    if (!same(old ?? [], clean(next))) out[key] = clean(next).length ? list(clean(next)) : null;
  };
  const gate = e.step === "approval" || e.step === "deliver";
  if (e.step === "agent") {
    const old = was.goal ?? was.prompt;
    if ((old ?? "").trim() !== e.goal.trim()) {
      out.prompt = null;
      text("goal", old, e.goal);
    }
    text("done_when", was.done_when, e.done_when);
    items("skills", was.skills, e.skills);
    items("tools", was.tools, e.tools);
  }
  if (e.step === "task" || e.step === "wait" || e.step === "approval") text("prompt", was.prompt, e.prompt);
  if (!gate) flag("wait", was.waits, e.wait);
  if (e.step === "agent" || e.step === "checks") {
    const next = e.question?.ask.trim() ? { ask: e.question.ask.trim(), when: e.question.when?.trim() || null } : null;
    if (!same(was.question ?? null, next)) out.question = next && `{ ask = ${q(next.ask)}${next.when ? `, when = ${q(next.when)}` : ""} }`;
  }
  if (!gate && !same(was.paths ?? [], e.paths))
    out.paths = e.paths.length ? `[${e.paths.map((p) => `{ to = ${q(p.to)}${p.when ? `, when = ${q(p.when)}` : ""} }`).join(", ")}]` : null;
  if (e.step === "checks") {
    flag("project_checks", was.project_checks, e.project_checks);
    flag("judge_criteria", was.judge_criteria, e.judge_criteria);
    flag("review", was.review, e.review);
    text("checklist", was.checklist, e.checklist);
    const next = e.back_to ? { back_to: e.back_to, retries: e.retries } : null;
    if (!same(was.on_fail ?? null, next)) out.on_fail = next && `{ back_to = ${q(next.back_to)}${next.retries != null ? `, retries = ${next.retries}` : ""} }`;
  }
  if (e.step === "checks" || e.step === "deliver") items("commands", was.commands, e.commands);
  if (e.step === "wait") text("file", was.file, e.file);
  if (e.step === "deliver") {
    flag("pull_request", was.pull_request, e.pull_request);
    flag("save_to_folder", was.save_to_folder, e.save_to_folder);
  }
  return out;
}

/** Where the block headed `head` starts and ends, in lines. */
function blocks(lines: string[], head: string): [number, number][] {
  const out: [number, number][] = [];
  lines.forEach((line, i) => {
    if (line.trim() !== head) return;
    let end = i + 1;
    while (end < lines.length && !/^\[\[?blueprints\./.test(lines[end].trim())) end++;
    out.push([i, end]);
  });
  return out;
}

/** The block with those settings written, a value that spans lines replaced whole. */
function write(block: string[], keys: Record<string, string | null>): string[] {
  const out = [...block];
  for (const [key, value] of Object.entries(keys)) {
    const at = out.findIndex((l) => new RegExp(`^\\s*${key}\\s*=`).test(l));
    let span = 1;
    if (at >= 0 && /=\s*"""/.test(out[at])) while (at + span < out.length && !out[at + span - 1].slice(span === 1 ? out[at].indexOf('"""') + 3 : 0).includes('"""')) span++;
    else if (at >= 0 && /=\s*\[\s*$/.test(out[at])) while (at + span < out.length && !/^\s*\]/.test(out[at + span - 1])) span++;
    if (at >= 0) out.splice(at, span, ...(value === null ? [] : [`${key} = ${value}`]));
    else if (value !== null) {
      let end = out.length;
      while (end > 1 && !out[end - 1].trim()) end--;
      out.splice(end, 0, `${key} = ${value}`);
    }
  }
  return out;
}

export function applyStep(text: string, e: StepEdit, flow: BlueprintSummary | undefined): string {
  const name = e.name.trim();
  if (!flow) throw new Error(`there is no blueprint "${e.blueprint}".`);
  if (!name) throw new Error("give the step a name.");
  if (flow.phases.some((p) => p.name === name && e.original !== name)) throw new Error(`there is already a step called "${name}". Fix: pick another name.`);
  if (e.step === "checks" && !e.project_checks && !e.judge_criteria && !e.review && !e.checklist.trim() && !clean(e.commands).length)
    throw new Error("this step checks nothing. Fix: run the project's checks, or give it commands or a checklist.");
  let lines = text.split("\n");
  const named = (at: string) => blocks(lines, `[[blueprints.${e.blueprint}.phases]]`).find(([a, b]) => lines.slice(a, b).some((l) => l.trim() === `name = ${q(at)}`));
  if (flow.base) {
    if (!e.original) throw new Error("this Blueprint takes its steps from another, so steps are added there.");
    if (e.original !== name) throw new Error("this Blueprint takes its steps from another, so a step cannot be renamed here. Fix: rename it there.");
    const head = `[blueprints.${e.blueprint}.override.${/^[\w-]+$/.test(name) ? name : q(name)}]`;
    if (!blocks(lines, head).length) lines = [...lines, "", head];
    const [a, b] = blocks(lines, head)[0];
    lines.splice(a, b - a, ...write(lines.slice(a, b), changed(flow.phases.find((p) => p.name === name)!, e)));
  } else if (e.original) {
    const found = named(e.original);
    if (!found) throw new Error(`there is no step "${e.original}". Fix: reload, then edit again.`);
    const [a, b] = found;
    const keys = changed(flow.phases.find((p) => p.name === e.original)!, e);
    if (e.original !== name) keys.name = q(name);
    lines.splice(a, b - a, ...write(lines.slice(a, b), keys));
    if (e.original !== name) lines = lines.map((l) => l.replace(new RegExp(`\\b(to|back_to|approved|changes)(\\s*=\\s*)"${e.original}"`, "g"), `$1$2${q(name)}`));
  } else {
    const all = blocks(lines, `[[blueprints.${e.blueprint}.phases]]`);
    const at = e.after ? (named(e.after)?.[1] ?? lines.length) : (all[0]?.[0] ?? lines.length);
    const fresh = write([`[[blueprints.${e.blueprint}.phases]]`, `name = ${q(name)}`, `step = ${q(e.step)}`], changed({ waits: e.step === "task" || e.step === "wait" ? e.wait : false }, e));
    lines.splice(at, 0, ...fresh, "");
  }
  return lines.join("\n");
}

/** The demo's stand-in for moving a step a place or taking it out, with the engine's refusals. */
export function reshapeStep(text: string, blueprint: string, step: string, how: "up" | "down" | "remove", flow: BlueprintSummary | undefined): string {
  if (!flow) throw new Error(`there is no blueprint "${blueprint}".`);
  if (flow.base) throw new Error("this Blueprint takes its steps from another, so steps are moved and removed there.");
  const at = flow.phases.findIndex((p) => p.name === step);
  if (at < 0) throw new Error(`there is no step "${step}". Fix: reload, then try again.`);
  const head = `[[blueprints.${blueprint}.phases]]`;
  const lines = text.split("\n");
  const all = blocks(lines, head);
  if (all.length !== flow.phases.length) throw new Error("the file cannot be read, so the form cannot change it. Fix: correct it in the File view first.");
  if (how === "remove") {
    if (flow.phases.length < 2) throw new Error("a Blueprint needs at least one step.");
    const pointing = flow.phases.filter((_p, i) => i !== at && new RegExp(`\\b(to|back_to|approved|changes)\\s*=\\s*"${step}"`).test(lines.slice(...all[i]).join("\n"))).map((p) => p.name);
    if (pointing.length) throw new Error(`${pointing.join(", ")} sends cards to "${step}", so it cannot be removed. Fix: change where they go first.`);
    lines.splice(all[at][0], all[at][1] - all[at][0]);
    return lines.join("\n");
  }
  const to = how === "up" ? at - 1 : at + 1;
  if (to < 0) throw new Error(`"${step}" is already the first step.`);
  if (to >= flow.phases.length) throw new Error(`"${step}" is already the last step.`);
  const order = flow.phases.map((p) => p.name);
  [order[at], order[to]] = [order[to], order[at]];
  for (const p of flow.phases) {
    const back = p.on_fail?.back_to;
    if (back && order.indexOf(back) >= order.indexOf(p.name)) throw new Error(`${p.name} goes back to ${back} when it fails, so ${back} has to stay before it. Fix: change that first.`);
  }
  const [lo, hi] = at < to ? [all[at], all[to]] : [all[to], all[at]];
  const first = lines.slice(...lo);
  const second = lines.slice(...hi);
  lines.splice(lo[0], hi[1] - lo[0], ...second, ...first);
  return lines.join("\n");
}
