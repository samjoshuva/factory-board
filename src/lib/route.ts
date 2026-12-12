import { useSyncExternalStore } from "react";

export type View = "review" | "kanban" | "specs" | "activity" | "retro" | "skills" | "project" | "workflows";
export const VIEWS: readonly View[] = ["review", "kanban", "specs", "activity", "retro", "skills", "project", "workflows"];

export interface Route {
  view: View;
  card: number | null;
}

const listeners = new Set<() => void>();
let snapshot: Route = parse();

function parse(): Route {
  const hash = location.hash.replace(/^#\/?/, "") as View;
  const view = VIEWS.includes(hash) ? hash : "review";
  const raw = new URLSearchParams(location.search).get("card");
  const card = raw && /^\d+$/.test(raw) ? Number(raw) : null;
  return { view, card };
}

function emit() {
  const next = parse();
  if (next.view !== snapshot.view || next.card !== snapshot.card) {
    snapshot = next;
    listeners.forEach((l) => l());
  }
}

window.addEventListener("popstate", emit);
window.addEventListener("hashchange", emit);

const url = (view: View, card: number | null) => `${location.pathname}${card ? `?card=${card}` : ""}#/${view}`;

/** Page changes show at once: no animation, no reload. */
export function navigate(view: View) {
  history.pushState({}, "", url(view, snapshot.card));
  emit();
}

/** Opens a card in the dialog. The URL carries `?card=<n>` so the card can be linked to. */
export function openCard(id: number) {
  if (snapshot.card === id) return;
  history.pushState({ card: true }, "", url(snapshot.view, id));
  emit();
}

/** Closes the dialog, going back when this tab opened it so the browser history stays honest. */
export function closeCard() {
  if (snapshot.card === null) return;
  if (history.state?.card) history.back();
  else {
    history.replaceState({}, "", url(snapshot.view, null));
    emit();
  }
}

export function cardLink(id: number) {
  return `${location.origin}${location.pathname}?card=${id}#/${snapshot.view}`;
}

function subscribe(cb: () => void) {
  listeners.add(cb);
  return () => listeners.delete(cb);
}

export function useRoute(): Route {
  return useSyncExternalStore(subscribe, () => snapshot);
}
