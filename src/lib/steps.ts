import type { Deliver, Step } from "@/lib/engine";

/** What a step does, as a sentence. */
export function stepSentence(s: Step, plan = false): string {
  if (s.do?.trim()) return s.do.trim();
  if (s.who === "you") return "Something only you can do.";
  return plan ? "An agent reads the project and plans the work." : "An agent does the work.";
}

/** Why a step needs you, or null when it goes on by itself. Always "Stops ...", so a stop never has two names. */
export function stopFor(s: Step, plan = false): string | null {
  if (s.who === "you") return "Stops until you have done it";
  if (!s.approve) return null;
  return plan ? "Stops for you to approve the plan" : "Stops for your approval";
}

const clause = (text: string) => text.trim().replace(/\.$/, "");

/** When a card skips a step, or ends at it. */
export function conditionsOf(s: Step): string[] {
  return [
    s.when?.trim() && `Only when ${clause(s.when)}.`,
    s.end_when?.trim() && `The card ends here, with nothing delivered, when ${clause(s.end_when)}.`,
  ].filter((x): x is string => !!x);
}

/** The two places the board adds by itself, in words. */
export const CHECKS_SENTENCE =
  "Runs the project's checks, compares the work with the acceptance criteria and has a second agent review the change. Work that falls short goes back.";
export const REVIEW_SENTENCE = "You read the result and decide. Nothing is delivered before that.";

export function deliverSentence(deliver: Deliver | null): string {
  if (deliver === null) return "The card is Done once you approve it. Nothing is delivered.";
  if (deliver === "pull request") return "The work is delivered as a pull request, or merged on this computer when no GitHub repo is connected.";
  if (deliver === "folder") return "The finished files are saved to a folder you choose.";
  return "Nothing is delivered. This file has delivery commands, which Factory no longer runs: run them yourself.";
}

/** Which step the board's checks follow: the last one an agent does, when a pull request comes out. */
export const checksAfter = (steps: Step[], deliver: Deliver | null): number =>
  deliver === "pull request" ? steps.map((s) => s.who !== "you").lastIndexOf(true) : -1;

/** A pick in words, or null when everything is the default. */
export function pickSentence(pick: { provider?: string | null; model?: string | null } | null | undefined): string | null {
  const parts = [pick?.provider, pick?.model].filter(Boolean);
  return parts.length ? `Runs on ${parts.join(", ")}.` : null;
}
