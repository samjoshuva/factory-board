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
  in_review: Card[];
}

export type Mover = "founder" | "agent";

export interface KanbanColumn {
  phase: Phase;
  cards: Card[];
}

export interface Kanban {
  columns: KanbanColumn[];
  need_you: number;
}

export type TimelineKind =
  | { type: "moved"; from: Phase; to: Phase; by: Mover }
  | { type: "move_refused"; from: Phase; to: Phase; by: Mover; reason: string };

export interface TimelineEntry {
  at: number;
  kind: TimelineKind;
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
  kanban: () => invoke<Kanban>("kanban"),
  timeline: (card: number) => invoke<TimelineEntry[]>("timeline", { card }),
  moveCard: (card: number, to: Phase) =>
    invoke("dispatch", { command: { type: "move_card", card, to, by: "founder" } }),
  specs: () => invoke<SpecProgress[]>("specs"),
  promoteToTicket: (card: number, criteria: string[]) =>
    invoke("dispatch", { command: { type: "promote_to_ticket", card, criteria } }),
  captureIdea: (title: string) => invoke("dispatch", { command: { type: "capture_idea", title } }),
  connectRepo: (repo: string) => invoke("dispatch", { command: { type: "connect_repo", repo } }),
  sync: () => invoke("dispatch", { command: { type: "sync" } }),
};
