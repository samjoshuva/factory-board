import { useSyncExternalStore } from "react";

/** The last thing that failed on each card, kept until you dismiss it or something works. */
export interface ActionFailure {
  title: string;
  description: string;
}

let failures: Record<number, ActionFailure> = {};
const listeners = new Set<() => void>();

export function setActionFailure(card: number, failure: ActionFailure | null) {
  if (!failure && !(card in failures)) return;
  const next = { ...failures };
  if (failure) next[card] = failure;
  else delete next[card];
  failures = next;
  listeners.forEach((l) => l());
}

export function useActionFailure(card: number): ActionFailure | null {
  return useSyncExternalStore(
    (l) => {
      listeners.add(l);
      return () => void listeners.delete(l);
    },
    () => failures[card] ?? null,
  );
}
