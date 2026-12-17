import { useCallback, useEffect, useState } from "react";
import { factories, type DraftView, type FactoryCommand } from "@/lib/engine";
import { message } from "@/lib/message";

/**
 * The new Factory being made, as the engine reads it. Every change is a command to the engine,
 * which keeps the draft (so a reload finds it) and writes nothing until Create.
 */
export function useFactoryDraft() {
  const [view, setView] = useState<DraftView | null>(null);
  const [loaded, setLoaded] = useState(false);
  const [loadError, setLoadError] = useState<string | null>(null);

  const reload = useCallback(async () => {
    try {
      setView(await factories.draft());
      setLoadError(null);
    } catch (e) {
      setLoadError(message(e));
    } finally {
      setLoaded(true);
    }
  }, []);

  useEffect(() => {
    void reload();
  }, [reload]);

  /** Send commands one after the other, then read the draft again. Rejects with the engine's words. */
  const run = useCallback(
    async (...commands: FactoryCommand[]) => {
      try {
        for (const command of commands) await factories.dispatch(command);
      } finally {
        await reload();
      }
    },
    [reload],
  );

  return { view, loaded, loadError, reload, run };
}

/** Whether nothing is set up yet, so the app opens the new-factory flow. Null until known. */
export function useFirstVisit() {
  const [first, setFirst] = useState<boolean | null>(null);
  const read = useCallback(() => {
    factories.firstVisit().then(setFirst, () => setFirst(false));
  }, []);
  useEffect(read, [read]);
  return { first, read };
}
