import { invoke } from "@tauri-apps/api/core";

export type Phase = "inbox" | "planning" | "ready" | "building" | "proving" | "review" | "shipped";
export type Status = "idle" | "running" | "needs_you" | "failed" | "blocked";

export type CardKind = "idea" | "ticket" | "spec" | "review";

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

export interface ConfigDraft {
  repo: string;
  text: string;
  notes: string[];
}

export type CriterionState = "pending" | "proved" | "unproved" | "not_applicable";
export type TimelineKind =
  | "captured"
  | "promoted"
  | "comment"
  | "criterion_updated"
  | "comments_delivered";

export interface Criterion {
  number: number;
  text: string;
  state: CriterionState;
  evidence: string | null;
}

export interface TimelineEntry {
  at: number;
  kind: TimelineKind;
  text: string;
  delivered: boolean;
}

export interface CardPage {
  card: Card;
  criteria: Criterion[];
  timeline: TimelineEntry[];
  pending_comments: TimelineEntry[];
  carries: Card[];
}

export const engine = {
  cardPage: (card: number) => invoke<CardPage>("card_page", { card }),
  addComment: (card: number, text: string) =>
    invoke("dispatch", { command: { type: "add_comment", card, text } }),
  setCriterion: (card: number, number: number, state: CriterionState, evidence: string | null) =>
    invoke("dispatch", { command: { type: "set_criterion", card, number, state, evidence } }),
  pendingConfigs: async () =>
    (await invoke<{ pending_configs?: ConfigDraft[] }>("board_state")).pending_configs ?? [],
  proposeConfig: (repo: string) => invoke("dispatch", { command: { type: "propose_config", repo } }),
  approveConfig: (repo: string) => invoke("dispatch", { command: { type: "approve_config", repo } }),
  morningReview: () => invoke<MorningReview>("morning_review"),
  specs: () => invoke<SpecProgress[]>("specs"),
  promoteToTicket: (card: number, criteria: string[]) =>
    invoke("dispatch", { command: { type: "promote_to_ticket", card, criteria } }),
  captureIdea: (title: string) => invoke("dispatch", { command: { type: "capture_idea", title } }),
  connectRepo: (repo: string) => invoke("dispatch", { command: { type: "connect_repo", repo } }),
  sync: () => invoke("dispatch", { command: { type: "sync" } }),
};
