import type { Diagram, PhaseSummary, StepType } from "@/lib/engine";

export const STEP_LABEL: Record<StepType, string> = {
  agent: "Claude Code works",
  checks: "The board checks",
  approval: "You approve",
  task: "Your task",
  wait: "Waits",
  deliver: "Delivers",
};

const list = (items: string[]) => (items.length < 2 ? items.join("") : `${items.slice(0, -1).join(", ")} and ${items[items.length - 1]}`);

/** What a phase does, as a sentence. Every clause comes from a setting of the phase. `first`: it is the Blueprint's first phase. */
export function phaseSentence(p: PhaseSummary, first = false): string {
  switch (p.step) {
    case "agent":
      // A first agent phase that waits is the one the engine plans in.
      return p.goal?.trim() || (first && p.waits ? "Claude Code reads the project and plans the work." : "Claude Code does the work.");
    case "checks": {
      const does = [
        p.project_checks && "runs the project's checks",
        p.commands?.length && "runs its own commands",
        p.checklist && "scores the work against its checklist",
        p.judge_criteria && "judges whether the evidence shows each acceptance criterion",
        p.review && "has a second agent review the change",
      ].filter((x): x is string => !!x);
      return does.length ? `The board ${list(does)}.` : "The board looks for proof that the work is right.";
    }
    case "approval":
      return p.prompt?.trim() || "You look at the work, then approve it or ask for changes.";
    case "task":
      return p.prompt?.trim() || "Something only you can do.";
    case "wait":
      return `The card waits for: ${p.prompt?.trim() || "your go-ahead"}${p.file ? ` It goes on when ${p.file} is in the card's folder.` : ""}`;
    case "deliver":
      if (p.pull_request) return "The finished work is delivered as a pull request, or merged on this computer when no GitHub repo is connected.";
      if (p.save_to_folder) return "The finished files are saved to a folder you choose.";
      return "Its commands deliver the finished work.";
  }
}

/**
 * Why a step needs you, or null when it goes on by itself. One phrase table for the Summary and
 * the Diagram, always "Stops for ...", so the same stop never has two names.
 */
export function stopFor(step: StepType | null, waits: boolean, file?: string | null): string | null {
  switch (step) {
    case "approval":
      return "Stops for your approval";
    case "task":
      return "Stops until you have done it";
    case "wait":
      return file ? "Stops for the file, or for you" : "Stops for you";
    case "deliver":
      return "Stops for your go-ahead";
    case "agent":
    case "checks":
      return waits ? "Stops for your approval" : null;
    default:
      return null;
  }
}

export const stopsForYou = (p: PhaseSummary): string | null => stopFor(p.step, p.waits, p.file);

/** Where a card can go from `from` when that is not simply the next phase, as sentences. */
export function routesFrom(diagram: Diagram, from: string): string[] {
  const out = diagram.paths.filter((p) => p.from === from && p.kind === "next");
  const next = diagram.nodes[diagram.nodes.findIndex((n) => n.name === from) + 1]?.name;
  if (out.length < 2 && out.every((p) => p.to === next && !p.when)) return [];
  return out.map((p) => (p.when ? `Goes to ${p.to} when ${p.when.replace(/\.$/, "")}.` : `${out.length > 1 ? "Otherwise goes" : "Goes"} to ${p.to}.`));
}
