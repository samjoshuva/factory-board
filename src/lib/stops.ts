import type { StopKind } from "@/lib/engine";

/** What a card waited on you for, in the words the screens use. */
export const STOP_LABEL: Record<StopKind, string> = {
  plan_approval: "Plan approval",
  question: "A question",
  guard: "Guard approval",
  environment: "Environment problem",
  readiness: "Project not ready",
  send_to_review: "Send to review",
  merge: "Review and merge",
  your_task: "Your task or wait",
  failure: "Failure or limit",
  other: "Something else",
};
