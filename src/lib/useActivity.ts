import { useCallback, useEffect, useRef, useState } from "react";
import { useBoard } from "@/lib/board";
import { activity, type Activity } from "@/lib/engine";

/** The board's activity figures: loads at once, looks again when the board changes and every few seconds. */
export function useActivity(pollMs = 5000) {
  const { version } = useBoard();
  const [data, setData] = useState<Activity | null>(null);
  const [error, setError] = useState<string | null>(null);
  const last = useRef("");

  const load = useCallback(async () => {
    try {
      const next = await activity();
      const sig = JSON.stringify(next);
      if (sig !== last.current) {
        last.current = sig;
        setData(next);
      }
      setError(null);
    } catch (e) {
      setError(e instanceof Error ? e.message : String(e));
    }
  }, []);

  useEffect(() => {
    void load();
  }, [load, version]);

  useEffect(() => {
    const timer = setInterval(() => void load(), pollMs);
    return () => clearInterval(timer);
  }, [load, pollMs]);

  return { data, error, reload: load };
}
