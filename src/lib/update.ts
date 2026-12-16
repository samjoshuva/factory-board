import { useEffect, useSyncExternalStore } from "react";
import { updater, type UpdateInfo } from "@/lib/engine";

/** One answer shared by the sidebar and Settings, so both say the same. */
let info: UpdateInfo | null = null;
const listeners = new Set<() => void>();

const subscribe = (on: () => void) => {
  listeners.add(on);
  return () => void listeners.delete(on);
};

export async function checkForUpdate(): Promise<UpdateInfo> {
  info = await updater.check();
  listeners.forEach((on) => on());
  return info;
}

const EVERY = 6 * 60 * 60 * 1000;
let timer: ReturnType<typeof setInterval> | undefined;

/** What the last look found. Looks at start and every six hours; a failed look stays quiet. */
export function useUpdate(): UpdateInfo | null {
  useEffect(() => {
    if (timer) return;
    const look = () => void checkForUpdate().catch(() => undefined);
    look();
    timer = setInterval(look, EVERY);
  }, []);
  return useSyncExternalStore(subscribe, () => info);
}
