import { invoke } from "@tauri-apps/api/core";

export type Phase = "inbox" | "planning" | "ready" | "building" | "proving" | "review" | "shipped";
export type Status = "idle" | "running" | "needs_you" | "failed" | "blocked";

export interface Card {
  id: number;
  title: string;
  phase: Phase;
  status: Status;
  created_at: number;
}

export interface MorningReview {
  needs_you: Card[];
  failed: Card[];
  inbox_ideas: Card[];
  ready: Card[];
  running: Card[];
}

export const engine = {
  morningReview: () => invoke<MorningReview>("morning_review"),
  captureIdea: (title: string) => invoke("dispatch", { command: { type: "capture_idea", title } }),
  connectRepo: (repo: string) => invoke("dispatch", { command: { type: "connect_repo", repo } }),
  sync: () => invoke("dispatch", { command: { type: "sync" } }),
};
