import { useCallback, useEffect, useState } from "react";
import { onRunEvent, readiness, type ProjectReadiness } from "@/lib/engine";
import { repoForRun } from "@/lib/repoFolder";
import { message } from "@/lib/message";

/** How often a running try is read again, so the time on the running item moves. */
const WHILE_TRYING_MS = 1000;

export interface ReadinessState {
  data: ProjectReadiness | null;
  error: string | null;
  reload: () => Promise<void>;
  tryNow: () => Promise<void>;
  stop: () => Promise<void>;
}

/** The Project's Readiness, read again when the board reports, and every second while a try runs. */
export function useReadiness(folder: string = repoForRun()): ReadinessState {
  const [data, setData] = useState<ProjectReadiness | null>(null);
  const [error, setError] = useState<string | null>(null);

  const reload = useCallback(async () => {
    if (!folder) return;
    try {
      setData(await readiness.read(folder));
      setError(null);
    } catch (e) {
      setError(message(e));
    }
  }, [folder]);

  useEffect(() => {
    void reload();
    return onRunEvent(() => void reload());
  }, [reload]);

  const trying = data?.trying != null;
  useEffect(() => {
    if (!trying) return;
    const timer = setInterval(() => void reload(), WHILE_TRYING_MS);
    return () => clearInterval(timer);
  }, [trying, reload]);

  const tryNow = useCallback(async () => {
    if (!folder) return;
    await readiness.tryNow(folder);
    await reload();
  }, [folder, reload]);

  const stop = useCallback(async () => {
    await readiness.stop();
    await reload();
  }, [reload]);

  return { data, error, reload, tryNow, stop };
}
