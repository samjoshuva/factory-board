import { useCallback, useEffect, useState } from "react";
import { engine, onSetup, type SetupView, type WayOfWorking } from "@/lib/engine";
import { message } from "@/lib/message";

/** The last lines the drafting agent reported. Kept outside the page, so leaving it loses none. */
const SHOWN_LINES = 5;
let lines: string[] = [];
const listeners = new Set<(changed: boolean) => void>();
let listening = false;

function listen() {
  if (listening) return;
  listening = true;
  onSetup((news) => {
    if (news.type === "progress") lines = [...lines, news.text].slice(-SHOWN_LINES);
    listeners.forEach((l) => l(news.type === "changed"));
  });
}

export interface Setup {
  /** How the project works now; null until read. */
  way: WayOfWorking | null;
  /** The draft being worked out, or null. */
  view: SetupView | null;
  /** The first read is over. */
  loaded: boolean;
  error: string | null;
  progress: string[];
  reload: () => Promise<void>;
  /** Ask for a draft or a change. Rejects with the reason when it cannot start. */
  draft: (words: string) => Promise<void>;
}

/** How a project works and the setup being drafted for it, read again whenever either changes. */
export function useSetup(folder: string): Setup {
  const [state, setState] = useState<{ folder: string; way: WayOfWorking; view: SetupView | null } | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [progress, setProgress] = useState(lines);

  const reload = useCallback(async () => {
    if (!folder) return;
    try {
      const [way, view] = await Promise.all([engine.wayOfWorking(folder), engine.setupView(folder)]);
      setState({ folder, way, view });
      setError(null);
    } catch (e) {
      setError(message(e));
    }
  }, [folder]);

  useEffect(() => {
    listen();
    void reload();
    const on = (changed: boolean) => {
      setProgress(lines);
      if (changed) void reload();
    };
    listeners.add(on);
    // Someone may have edited the files in another program.
    const onFocus = () => void reload();
    window.addEventListener("focus", onFocus);
    return () => {
      listeners.delete(on);
      window.removeEventListener("focus", onFocus);
    };
  }, [reload]);

  const draft = useCallback(
    async (words: string) => {
      lines = [];
      setProgress(lines);
      await engine.draftSetup(folder, words);
      await reload();
    },
    [folder, reload],
  );

  // Never show one project's setup under another's name.
  const mine = state?.folder === folder ? state : null;
  return { way: mine?.way ?? null, view: mine?.view ?? null, loaded: mine !== null, error, progress, reload, draft };
}
