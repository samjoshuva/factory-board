import { useCallback, useEffect, useState, useSyncExternalStore } from "react";
import { factories, repoSync, type FactorySummary } from "@/lib/engine";
import { writePref } from "@/lib/prefs";
import { writeConnection } from "@/lib/repoFolder";
import { navigate } from "@/lib/route";

/**
 * Counts the Factories opened in this window. The board is mounted under it as a key, so a new
 * Factory starts with nothing of the last one's (cards, open pages, polling) left behind.
 */
let epoch = 0;
const listeners = new Set<() => void>();
const subscribe = (l: () => void) => {
  listeners.add(l);
  return () => void listeners.delete(l);
};
export const useFactoryEpoch = () => useSyncExternalStore(subscribe, () => epoch, () => 0);
/** Call when another Factory became the open one (switched to, or just made): the board starts afresh. */
export const factoryOpened = () => {
  writePref("kanban.blueprint", "");
  epoch += 1;
  listeners.forEach((l) => l());
};

/** The Factories and which is open. `open` rejects with the engine's words (work is running, say). */
export function useFactories() {
  const [list, setList] = useState<FactorySummary[]>([]);
  const [openId, setOpenId] = useState("");
  const epochNow = useFactoryEpoch();

  const read = useCallback(() => {
    factories.list().then(
      ([l, id]) => {
        setList(l);
        setOpenId(id);
      },
      () => undefined,
    );
  }, []);
  useEffect(read, [read, epochNow]);

  const open = useCallback(async (id: string) => {
    if (id === openId) return;
    await factories.open(id);
    const [l, now] = await factories.list();
    const made = l.find((f) => f.id === now);
    // What this window remembers about "the connected folder" is the open Factory's first Codebase.
    const first = made?.codebases[0];
    if (first) {
      const slug = await repoSync.status().then((s) => s.repo ?? "", () => "");
      writeConnection(slug, first.folder);
    }
    setList(l);
    setOpenId(now);
    navigate("review");
    factoryOpened();
  }, [openId]);

  /** Take a Factory off the app. When it was the open one, the first left opens in its place. */
  const remove = useCallback(async (id: string) => {
    const wasOpen = id === openId;
    await factories.remove(id);
    const [l, now] = await factories.list();
    setList(l);
    setOpenId(now);
    if (wasOpen) {
      const first = l.find((f) => f.id === now)?.codebases[0];
      if (first) {
        const slug = await repoSync.status().then((s) => s.repo ?? "", () => "");
        writeConnection(slug, first.folder);
      }
      navigate("review");
      factoryOpened();
    }
  }, [openId]);

  return { list, openId, open, remove, reload: read };
}
