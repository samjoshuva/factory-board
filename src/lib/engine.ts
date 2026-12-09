import { invoke } from "@tauri-apps/api/core";

export type Phase = "inbox" | "planning" | "ready" | "building" | "proving" | "review" | "shipped";
export type Status = "idle" | "running" | "needs_you" | "failed" | "blocked";

export type CardKind = "idea" | "ticket" | "spec";

export interface SpecProgress {
  id: number;
  title: string;
  shipped: number;
  total: number;
}

export interface Card {
  id: number;
  title: string;
  phase: Phase;
  status: Status;
  kind: CardKind;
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
  specs: () => invoke<SpecProgress[]>("specs"),
  promoteToTicket: (card: number, criteria: string[]) =>
    invoke("dispatch", { command: { type: "promote_to_ticket", card, criteria } }),
  captureIdea: (title: string) => invoke("dispatch", { command: { type: "capture_idea", title } }),
  connectRepo: (repo: string) => invoke("dispatch", { command: { type: "connect_repo", repo } }),
  sync: () => invoke("dispatch", { command: { type: "sync" } }),
};
