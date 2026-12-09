import { useCallback, useSyncExternalStore } from "react";

const listeners = new Set<() => void>();

/** A saved preference. Storage can be blocked or full, so every access is guarded. */
export function readPref(key: string): string | null {
  try {
    return localStorage.getItem(key);
  } catch {
    return null;
  }
}

export function writePref(key: string, value: string): void {
  try {
    localStorage.setItem(key, value);
  } catch {
    // The preference lasts for this session only.
    memory.set(key, value);
  }
  memory.set(key, value);
  listeners.forEach((l) => l());
}

const memory = new Map<string, string>();

function read(key: string): string | null {
  return memory.get(key) ?? readPref(key);
}

function subscribe(cb: () => void) {
  listeners.add(cb);
  window.addEventListener("storage", cb);
  return () => {
    listeners.delete(cb);
    window.removeEventListener("storage", cb);
  };
}

/** A string preference shared by every component that reads it, remembered in localStorage. */
export function usePref<T extends string>(key: string, fallback: T, valid: readonly T[]): [T, (value: T) => void] {
  const raw = useSyncExternalStore(
    subscribe,
    () => read(key),
    () => null,
  );
  const value = valid.includes(raw as T) ? (raw as T) : fallback;
  const set = useCallback((next: T) => writePref(key, next), [key]);
  return [value, set];
}

/** A free-form string preference (empty when unset), shared and reactive. */
export function useRawPref(key: string): string {
  return useSyncExternalStore(
    subscribe,
    () => read(key) ?? "",
    () => "",
  );
}

/** True when the user has chosen a value (as opposed to the default applying). */
export function hasPref(key: string): boolean {
  return read(key) !== null;
}

export type Density = "comfortable" | "compact";
export const DENSITY_KEY = "factory-board.density";
export const DENSITIES = ["comfortable", "compact"] as const;

export function useDensity() {
  return usePref<Density>(DENSITY_KEY, "comfortable", DENSITIES);
}
