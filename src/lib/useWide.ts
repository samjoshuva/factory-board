import { useSyncExternalStore } from "react";

/** Wide enough for the card and its activity side by side. */
const query = () => window.matchMedia("(min-width: 1100px)");

const subscribe = (change: () => void) => {
  const q = query();
  q.addEventListener("change", change);
  return () => q.removeEventListener("change", change);
};

export const useWide = () => useSyncExternalStore(subscribe, () => query().matches);
