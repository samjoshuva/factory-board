import { useSyncExternalStore } from "react";

export type View = "review" | "kanban" | "specs" | "activity" | "retro" | "workflows" | "settings" | "new-factory";
export const VIEWS: readonly View[] = ["review", "kanban", "specs", "activity", "retro", "workflows", "settings", "new-factory"];

/** The parts of the Settings page, in the order its list shows them. */
export type SettingsSection = "project" | "file" | "skills" | "secrets" | "orchestrator" | "computer" | "appearance";
export const SETTINGS_SECTIONS: readonly SettingsSection[] = ["project", "file", "skills", "secrets", "orchestrator", "computer", "appearance"];

export interface Route {
  view: View;
  card: number | null;
  /** The Settings section shown; null on every other page. */
  section: SettingsSection | null;
  /** The Spec whose page is shown on the Specs page; null for the list. */
  spec: number | null;
}

/** Pages that became Settings sections: their old addresses still lead there. */
const MOVED: Record<string, SettingsSection> = { project: "file", skills: "skills" };

const listeners = new Set<() => void>();
let snapshot: Route = parse();

function parse(): Route {
  const [head, sub] = location.hash.replace(/^#\/?/, "").split("/");
  const raw = new URLSearchParams(location.search).get("card");
  const card = raw && /^\d+$/.test(raw) ? Number(raw) : null;
  if (MOVED[head]) return { view: "settings", card, section: MOVED[head], spec: null };
  const view = VIEWS.includes(head as View) ? (head as View) : "review";
  const section = view !== "settings" ? null : SETTINGS_SECTIONS.includes(sub as SettingsSection) ? (sub as SettingsSection) : "project";
  const spec = view === "specs" && sub && /^\d+$/.test(sub) ? Number(sub) : null;
  return { view, card, section, spec };
}

function emit() {
  const next = parse();
  if (next.view !== snapshot.view || next.card !== snapshot.card || next.section !== snapshot.section || next.spec !== snapshot.spec) {
    snapshot = next;
    listeners.forEach((l) => l());
  }
}

window.addEventListener("popstate", emit);
window.addEventListener("hashchange", emit);

const path = (view: View, section: SettingsSection | null, spec: number | null = null) =>
  view === "settings" ? `settings/${section ?? "project"}` : view === "specs" && spec ? `specs/${spec}` : view;
const url = (view: View, card: number | null, section: SettingsSection | null = null, spec: number | null = null) =>
  `${location.pathname}${card ? `?card=${card}` : ""}#/${path(view, section, spec)}`;

/** Page changes show at once: no animation, no reload. */
export function navigate(view: View) {
  history.pushState({}, "", url(view, snapshot.card));
  emit();
}

/** Opens a Spec's own page: its Tickets in order, where each is, and what holds the rest. */
export function openSpec(id: number) {
  history.pushState({}, "", url("specs", snapshot.card, null, id));
  emit();
}

/** Opens Settings at one section. */
export function openSettings(section: SettingsSection = "project") {
  history.pushState({}, "", url("settings", snapshot.card, section));
  emit();
}

/** Opens a card in the dialog. The URL carries `?card=<n>` so the card can be linked to. */
export function openCard(id: number) {
  if (snapshot.card === id) return;
  history.pushState({ card: true }, "", url(snapshot.view, id, snapshot.section, snapshot.spec));
  emit();
}

/** Closes the dialog, going back when this tab opened it so the browser history stays honest. */
export function closeCard() {
  if (snapshot.card === null) return;
  if (history.state?.card) history.back();
  else {
    history.replaceState({}, "", url(snapshot.view, null, snapshot.section, snapshot.spec));
    emit();
  }
}

export function cardLink(id: number) {
  return `${location.origin}${location.pathname}?card=${id}#/${path(snapshot.view, snapshot.section, snapshot.spec)}`;
}

function subscribe(cb: () => void) {
  listeners.add(cb);
  return () => listeners.delete(cb);
}

export function useRoute(): Route {
  return useSyncExternalStore(subscribe, () => snapshot);
}
