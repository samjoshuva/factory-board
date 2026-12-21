import { readFlows, writeFlows, type FlowFile } from "@/lib/mock/blueprintFile";
import type { AgentPick, Step, StepEdit } from "@/lib/engine";

/** The demo's stand-in for the engine's step editor, with its main refusals. */
function open(text: string, blueprint: string): { file: FlowFile; steps: Step[] } {
  const file = readFlows(text);
  const found = file.blueprints[blueprint];
  if (!found) throw new Error(`there is no blueprint "${blueprint}".`);
  return { file, steps: found.steps };
}

export function applyStep(text: string, e: StepEdit): string {
  const { file, steps } = open(text, e.blueprint);
  const name = e.step.name.trim();
  if (!name) throw new Error("give the step a name.");
  if (steps.some((s) => s.name === name && e.original !== name)) throw new Error(`there is already a step called "${name}". Fix: pick another name.`);
  const step = { ...e.step, name };
  if (e.original) {
    const at = steps.findIndex((s) => s.name === e.original);
    if (at < 0) throw new Error(`there is no step "${e.original}". Fix: reload, then edit again.`);
    steps[at] = step;
  } else {
    const after = steps.findIndex((s) => s.name === e.after);
    steps.splice(e.after && after >= 0 ? after + 1 : e.after ? steps.length : 0, 0, step);
  }
  return writeFlows(file);
}

export function reshapeStep(text: string, blueprint: string, step: string, how: "up" | "down" | "remove"): string {
  const { file, steps } = open(text, blueprint);
  const at = steps.findIndex((s) => s.name === step);
  if (at < 0) throw new Error(`there is no step "${step}". Fix: reload, then try again.`);
  if (how === "remove") {
    if (steps.length < 2) throw new Error("a Blueprint needs at least one step.");
    steps.splice(at, 1);
  } else {
    const to = how === "up" ? at - 1 : at + 1;
    if (to < 0) throw new Error(`"${step}" is already the first step.`);
    if (to >= steps.length) throw new Error(`"${step}" is already the last step.`);
    [steps[at], steps[to]] = [steps[to], steps[at]];
  }
  return writeFlows(file);
}

export function applyChecker(text: string, blueprint: string, pick: AgentPick): string {
  const { file } = open(text, blueprint);
  file.blueprints[blueprint].checker = pick.provider || pick.model ? pick : null;
  return writeFlows(file);
}
