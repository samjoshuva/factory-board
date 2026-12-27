import { openCard } from "@/lib/route";
import { createContext, useCallback, useContext, useEffect, useMemo, useRef, useState } from "react";
import { toast } from "sonner";
import { useRawPref, writePref } from "@/lib/prefs";
import { askForDeliverySecrets, DeliverySecretsDialog } from "@/components/DeliverySecrets";
import { cardRef, engine, onRunEvent, source, type Card, type Kanban, type KanbanColumn, type MorningReview, type Phase, type SpecProgress } from "@/lib/engine";

/**
 * What a card is doing, by the kind of place it is at: the Blueprint names the steps, the board decides
 * what each kind lets a person do. Mirrors the engine's `Stage`.
 */
export type Stage = "inbox" | "planning" | "waiting" | "building" | "proving" | "review" | "task" | "done";

/** The stage of a card, from the board's columns (the engine says which column is which step). */
export function stageIn(columns: KanbanColumn[] | undefined, card: Card): Stage {
  if (card.phase === "Inbox") return "inbox";
  if (card.phase === "Done") return "done";
  const col = columns?.find((c) => c.name === card.phase);
  switch (col?.step) {
    case "agent":
      return col.plan ? "planning" : card.waiting ? "waiting" : "building";
    case "checks":
      return "proving";
    case "approval":
      return "review";
    case "task":
      return "task";
    default:
      return "inbox";
  }
}

/** A phase as a person reads it: its name, and that the card is queued when it is. */
export function phaseLabel(card: Pick<Card, "phase" | "waiting">): string {
  return card.waiting ? `${card.phase}, waiting` : card.phase;
}

interface BoardState {
  review: MorningReview | null;
  kanban: Kanban | null;
  /** Show another Blueprint's board. The choice is remembered. */
  chooseBlueprint: (name: string) => void;
  specs: SpecProgress[] | null;
  /** Set only while nothing has loaded yet. */
  error: string | null;
  /** Bumps whenever the board data changed, so card pages know to look again. */
  version: number;
  cards: Card[];
  cardById: (id: number) => Card | undefined;
  /** What a card is doing, by its phase's step type. */
  stage: (card: Card) => Stage;
  refresh: (force?: boolean) => Promise<void>;
  /** Optimistic: the idea shows at once. Resolves with the new card's number, or null when the engine refused it. */
  capture: (title: string) => Promise<number | null>;
  /** Optimistic move with an Undo toast that moves the card back. */
  move: (id: number, to: Phase) => Promise<boolean>;
  /** Move to a Kanban column by its position, with an Undo toast. A card dropped on the build column from Planning waits there. */
  moveToColumn: (id: number, column: number) => Promise<boolean>;
  /** Optimistic reorder among the cards waiting to build, from an index to an index. */
  reorderReady: (id: number, toIndex: number) => Promise<boolean>;
}

/** The Blueprint the Kanban shows, remembered between visits. */
const BLUEPRINT_PREF = "kanban.blueprint";

/** The most often a stream of engine events reloads the board. */
const EVENT_REFRESH_MS = 250;

const Ctx = createContext<BoardState | null>(null);

export function useBoard(): BoardState {
  const value = useContext(Ctx);
  if (!value) throw new Error("useBoard needs a BoardProvider");
  return value;
}

const message = (e: unknown) => (e instanceof Error ? e.message : String(e));

/** Scroll a card that has just appeared into view and ring it for a moment. */
function pointOut(card: number) {
  setTimeout(() => {
    const el = document.querySelector(`[data-card-row="${card}"]`);
    if (!el) return;
    el.scrollIntoView({ block: "nearest", inline: "nearest" });
    el.classList.add("ring-2", "ring-ring");
    setTimeout(() => el.classList.remove("ring-2", "ring-ring"), 2500);
  }, 100);
}

export function BoardProvider({ children }: { children: React.ReactNode }) {
  const [review, setReview] = useState<MorningReview | null>(null);
  const [kanban, setKanban] = useState<Kanban | null>(null);
  const [specs, setSpecs] = useState<SpecProgress[] | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [version, setVersion] = useState(0);
  const last = useRef("");
  const chosen = useRawPref(BLUEPRINT_PREF);
  const chosenRef = useRef(chosen);
  chosenRef.current = chosen;
  // While an optimistic change is waiting for the engine, a poll must not overwrite it.
  const pending = useRef(0);

  const refresh = useCallback(async (force = false) => {
    try {
      const [r, k, s] = await Promise.all([engine.morningReview(), engine.kanban(chosenRef.current || undefined), engine.specs()]);
      if (pending.current > 0) return;
      const sig = JSON.stringify([r, k, s]);
      if (force && sig === last.current) setVersion((v) => v + 1);
      if (sig !== last.current) {
        last.current = sig;
        setReview(r);
        setKanban(k);
        setSpecs(s);
        setVersion((v) => v + 1);
      }
      setError(null);
    } catch (e) {
      setError(`Could not load the board: ${message(e)}. Check that the app is running, then try again.`);
    }
  }, []);

  // Another Blueprint's board is another set of cards: look again at once.
  useEffect(() => {
    void refresh(true);
  }, [chosen, refresh]);

  const chooseBlueprint = useCallback((name: string) => writePref(BLUEPRINT_PREF, name), []);

  useEffect(() => {
    const timer = setInterval(() => void refresh(), 5000);
    const onFocus = () => void refresh();
    window.addEventListener("focus", onFocus);
    // Background work says when it changes something, so the board does not wait for the poll.
    // A busy run reports many times a second: look at most once per interval.
    let queued: ReturnType<typeof setTimeout> | undefined;
    const off = onRunEvent(() => {
      queued ??= setTimeout(() => {
        queued = undefined;
        void refresh(true);
      }, EVENT_REFRESH_MS);
    });
    return () => {
      off();
      clearTimeout(queued);
      clearInterval(timer);
      window.removeEventListener("focus", onFocus);
    };
  }, [refresh]);

  // Cards of every Blueprint the board has shown or that wait in another, not only the open board's.
  const cards = useMemo(() => {
    const seen = new Map<number, Card>();
    const lists = review ? [review.needs_you, review.failed, review.running, review.inbox_ideas, review.ready, review.in_review] : [];
    for (const card of [...lists.flat(), ...(kanban?.columns.flatMap((c) => c.cards) ?? [])]) seen.set(card.id, card);
    return [...seen.values()];
  }, [kanban, review]);
  const cardById = useCallback((id: number) => cards.find((c) => c.id === id), [cards]);
  const stage = useCallback((card: Card) => stageIn(kanban?.columns, card), [kanban]);

  /** Runs `change` on the screen at once; on failure puts the previous screen back. */
  const optimistic = useCallback(
    async (apply: () => void, run: () => Promise<unknown>): Promise<{ ok: true } | { ok: false; error: string }> => {
      const before = { review, kanban };
      pending.current += 1;
      apply();
      try {
        await run();
        pending.current -= 1;
        last.current = "";
        await refresh();
        return { ok: true };
      } catch (e) {
        pending.current -= 1;
        setReview(before.review);
        setKanban(before.kanban);
        last.current = "";
        void refresh();
        return { ok: false, error: message(e) };
      }
    },
    [review, kanban, refresh],
  );

  const capture = useCallback(
    async (title: string) => {
      const text = title.trim();
      if (!text) return null;
      const temp: Card = { id: -Date.now(), title: text, phase: "Inbox", waiting: false, status: "idle", kind: "idea", created_at: Date.now() / 1000 , origin: { source: "board", key: "", label: "", url: null }};
      let added: number | undefined;
      let same: { key: string; label: string } | undefined;
      const result = await optimistic(
        () => {
          setReview((r) => (r ? { ...r, inbox_ideas: [...r.inbox_ideas, temp] } : r));
          setKanban((k) =>
            k ? { ...k, columns: k.columns.map((c) => (c.phase === "Inbox" ? { ...c, cards: [...c.cards, temp] } : c)) } : k,
          );
        },
        async () => {
          const events = await engine.captureIdea(text);
          added = events?.find((e) => e.type === "card_captured")?.card?.id;
          const found = events?.find((e) => e.type === "same_name_found");
          same = found && { key: found.key ?? "", label: found.label ?? "That Task" };
        },
      );
      if (result.ok && same) {
        // Nothing was made: the founder chooses.
        void refresh();
        toast.warning(`${same.label} already has this name`, {
          description: `Nothing was added. Sync to work on ${same.label}, or make a second Task.`,
          duration: 12000,
          action: {
            label: "Make a second",
            onClick: () => void source.captureAsNew(text).then(() => refresh(), (e) => toast.error("Could not make the Task", { description: String(e) })),
          },
        });
        return null;
      }
      if (result.ok) {
        const id = added;
        toast.success("Idea captured", {
          description: `"${text}" is in the Inbox.`,
          action: id === undefined ? undefined : { label: "Open", onClick: () => openCard(id) },
        });
        if (id !== undefined) pointOut(id);
      } else toast.error("Could not capture the idea", { description: `${result.error} Your text is back in the box; try again.` });
      return result.ok ? (added ?? null) : null;
    },
    [optimistic, refresh],
  );

  const moveOnce = useCallback(
    async (id: number, to: Phase) => {
      return optimistic(
        () =>
          setKanban((k) => {
            if (!k) return k;
            const card = k.columns.flatMap((c) => c.cards).find((c) => c.id === id);
            if (!card) return k;
            return {
              ...k,
              columns: k.columns.map((c) => {
                const rest = c.cards.filter((x) => x.id !== id);
                return c.phase === to ? { ...c, cards: [...rest, { ...card, phase: to, waiting: false }] } : { ...c, cards: rest };
              }),
            };
          }),
        () => engine.moveCard(id, to),
      );
    },
    [optimistic],
  );

  const move = useCallback(
    async (id: number, to: Phase) => {
      const from = cards.find((c) => c.id === id)?.phase;
      if (!from || from === to) return false;
      if (to === "Done") await askForDeliverySecrets();
      const result = await moveOnce(id, to);
      if (!result.ok) {
        toast.error(`Could not move ${cardRef(id)} to ${to}`, {
          description: `${result.error} The card stays in ${from}.`,
        });
        return false;
      }
      toast.success(`${cardRef(id)} moved to ${to}`, {
        action: {
          label: "Undo",
          onClick: () => {
            void moveOnce(id, from).then((r) =>
              r.ok
                ? toast.success(`${cardRef(id)} is back in ${from}`)
                : toast.error(`Could not undo the move of ${cardRef(id)}`, { description: `${r.error} The card is still in ${to}.` }),
            );
          },
        },
      });
      return true;
    },
    [cards, moveOnce],
  );

  const moveToColumn = useCallback(
    async (id: number, column: number) => {
      const columns = kanban?.columns ?? [];
      const target = columns[column];
      const fromColumn = columns.find((c) => c.cards.some((x) => x.id === id));
      const card = fromColumn?.cards.find((x) => x.id === id);
      if (!target || !fromColumn || !card || fromColumn === target) return false;
      if (target.name === "Done") await askForDeliverySecrets();
      const result = await optimistic(
        () =>
          setKanban((k) =>
            k
              ? {
                  ...k,
                  columns: k.columns.map((c, i) => {
                    const rest = c.cards.filter((x) => x.id !== id);
                    return i === column ? { ...c, cards: [...rest, card] } : { ...c, cards: rest, waiting: c.waiting.filter((w) => w !== id) };
                  }),
                }
              : k,
          ),
        () => engine.moveToColumn(id, column),
      );
      if (!result.ok) {
        toast.error(`Could not move ${cardRef(id)} to ${target.name}`, { description: `${result.error} The card stays in ${fromColumn.name}.` });
        return false;
      }
      toast.success(`${cardRef(id)} moved to ${target.name}`, {
        action: {
          label: "Undo",
          onClick: () => {
            void moveOnce(id, card.phase).then((r) =>
              r.ok
                ? toast.success(`${cardRef(id)} is back in ${fromColumn.name}`)
                : toast.error(`Could not undo the move of ${cardRef(id)}`, { description: `${r.error} The card is still in ${target.name}.` }),
            );
          },
        },
      });
      return true;
    },
    [kanban, optimistic, moveOnce],
  );

  const reorderReady = useCallback(
    async (id: number, toIndex: number) => {
      const list = review?.ready ?? [];
      const from = list.findIndex((c) => c.id === id);
      if (from < 0 || from === toIndex) return false;
      const steps = Math.abs(toIndex - from);
      const direction = toIndex < from ? "up" : "down";
      const reorder = (cs: Card[]) => {
        const next = [...cs];
        const [item] = next.splice(next.findIndex((c) => c.id === id), 1);
        next.splice(toIndex, 0, item);
        return next;
      };
      const order = reorder(list).map((c) => c.id);
      const result = await optimistic(
        () => {
          setReview((r) => (r ? { ...r, ready: reorder(r.ready) } : r));
          setKanban((k) =>
            k
              ? {
                  ...k,
                  columns: k.columns.map((c) => {
                    if (!c.waiting.includes(id)) return c;
                    // The order runs through every Blueprint; this column holds some of it.
                    const waiting = c.cards.filter((x) => c.waiting.includes(x.id)).sort((a, b) => order.indexOf(a.id) - order.indexOf(b.id));
                    return { ...c, cards: [...c.cards.filter((x) => !c.waiting.includes(x.id)), ...waiting], waiting: waiting.map((x) => x.id) };
                  }),
                }
              : k,
          );
        },
        async () => {
          for (let i = 0; i < steps; i += 1) await engine.moveInReady(id, direction);
        },
      );
      if (result.ok) toast.success(`${cardRef(id)} is now ${toIndex === 0 ? "first" : `number ${toIndex + 1}`} in the build queue`);
      else toast.error(`Could not reorder ${cardRef(id)}`, { description: `${result.error} The order is unchanged.` });
      return result.ok;
    },
    [review, optimistic],
  );

  const value = useMemo<BoardState>(
    () => ({ review, kanban, chooseBlueprint, specs, error, version, cards, cardById, stage, refresh, capture, move, moveToColumn, reorderReady }),
    [review, kanban, chooseBlueprint, specs, error, version, cards, cardById, stage, refresh, capture, move, moveToColumn, reorderReady],
  );
  return (
    <Ctx.Provider value={value}>
      {children}
      <DeliverySecretsDialog />
    </Ctx.Provider>
  );
}
