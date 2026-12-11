import { useCallback, useEffect, useRef, useState } from "react";
import { useBoard } from "@/lib/board";
import { engine, type CardPage } from "@/lib/engine";

// The last page seen per card, so a card opens at once and refreshes behind the scenes.
const cache = new Map<number, CardPage>();

/** Fetch a card's page before it is asked for (pointer or focus on its row), so it opens filled. */
export function prefetchCardPage(id: number) {
  void engine.cardPage(id).then(
    (page) => cache.set(id, page),
    () => undefined, // Opening the card reports the error.
  );
}

/**
 * A card's page. Shows the last copy straight away, looks again when the board changes (or on a
 * timer with `pollMs`), and keeps the old copy on screen when a refresh fails.
 */
export function useCardPage(id: number | null, opts: { pollMs?: number } = {}) {
  const { version } = useBoard();
  const [loaded, setPage] = useState<CardPage | null>(null);
  // Never another card's page: until this card's own arrives, its last copy stands in.
  const page = loaded && loaded.card.id === id ? loaded : id !== null ? cache.get(id) ?? null : null;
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

/**
 * Several cards' pages at once, in the order asked. `unread` names the ones that could not be
 * fetched; `loading` holds until each has either arrived or failed.
 */
export function useCardPages(ids: number[]) {
  const { version } = useBoard();
  const key = ids.join(",");
  const [got, setGot] = useState<{ key: string; pages: CardPage[]; unread: number[] } | null>(null);
  useEffect(() => {
    let live = true;
    const wanted = key ? key.split(",").map(Number) : [];
    void Promise.allSettled(wanted.map((id) => engine.cardPage(id))).then((results) => {
      if (!live) return;
      const pages: CardPage[] = [];
      const unread: number[] = [];
      results.forEach((r, i) => {
        if (r.status === "fulfilled") {
          cache.set(wanted[i], r.value);
          pages.push(r.value);
        } else unread.push(wanted[i]);
      });
      const next = { key, pages, unread };
      setGot((prev) => (JSON.stringify(prev) === JSON.stringify(next) ? prev : next));
    });
    return () => {
      live = false;
    };
  }, [key, version]);
  const current = got?.key === key ? got : null;
  return { pages: current?.pages ?? [], unread: current?.unread ?? [], loading: current === null };
}
