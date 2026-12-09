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

export interface ConfigDraft {
  repo: string;
  text: string;
  notes: string[];
}

export const engine = {
  pendingConfigs: async () =>
    (await invoke<{ pending_configs?: ConfigDraft[] }>("board_state")).pending_configs ?? [],
  proposeConfig: (repo: string) => invoke("dispatch", { command: { type: "propose_config", repo } }),
  approveConfig: (repo: string) => invoke("dispatch", { command: { type: "approve_config", repo } }),
  morningReview: () => invoke<MorningReview>("morning_review"),
  captureIdea: (title: string) => invoke("dispatch", { command: { type: "capture_idea", title } }),
  connectRepo: (repo: string) => invoke("dispatch", { command: { type: "connect_repo", repo } }),
  sync: () => invoke("dispatch", { command: { type: "sync" } }),
};
