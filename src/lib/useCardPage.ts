import { useCallback, useEffect, useRef, useState } from "react";
import { useBoard } from "@/lib/board";
import { engine, type CardPage } from "@/lib/engine";

// The last page seen per card, so a card opens at once and refreshes behind the scenes.
const cache = new Map<number, CardPage>();

/**
 * A card's page. Shows the last copy straight away, looks again when the board changes (or on a
 * timer with `pollMs`), and keeps the old copy on screen when a refresh fails.
 */
export function useCardPage(id: number | null, opts: { pollMs?: number } = {}) {
  const { version } = useBoard();
  const [page, setPage] = useState<CardPage | null>(() => (id !== null ? cache.get(id) ?? null : null));
  const [error, setError] = useState<string | null>(null);
  const current = useRef(id);
  current.current = id;

  const load = useCallback(async () => {
    if (id === null) return;
    try {
      const next = await engine.cardPage(id);
      cache.set(id, next);
      if (current.current === id) {
        setPage((prev) => (prev && JSON.stringify(prev) === JSON.stringify(next) ? prev : next));
        setError(null);
      }
    } catch (e) {
      if (current.current === id) setError(e instanceof Error ? e.message : String(e));
    }
  }, [id]);

  useEffect(() => {
    setPage(id !== null ? cache.get(id) ?? null : null);
    setError(null);
  }, [id]);

  useEffect(() => {
    void load();
  }, [load, version]);

  useEffect(() => {
    if (!opts.pollMs || id === null) return;
    const timer = setInterval(() => void load(), opts.pollMs);
    return () => clearInterval(timer);
  }, [load, opts.pollMs, id]);

  return { page, error, reload: load, loading: page === null && error === null };
}
