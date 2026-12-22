import { createContext, useCallback, useContext, useEffect, useMemo, useRef, useState } from "react";
import { closeCard, navigate, openCard, openSettings, useRoute, type SettingsSection, type View } from "@/lib/route";
import { usePref } from "@/lib/prefs";

// Adding work happens in the top bar's command panel, so `c` and every "Add work" button open it.
let openPalette: (() => void) | null = null;

export function focusCapture() {
  openPalette?.();
}

interface UiState {
  paletteOpen: boolean;
  setPaletteOpen: (open: boolean) => void;
  sheetOpen: boolean;
  setSheetOpen: (open: boolean) => void;
  feedbackOpen: boolean;
  setFeedbackOpen: (open: boolean) => void;
  activityOpen: boolean;
  toggleActivity: () => void;
  /** One panel sits beside the page at a time: run activity or the Orchestrator. */
  orchestratorOpen: boolean;
  toggleOrchestrator: () => void;
  /** The card the next message to the Orchestrator is about. */
  chatCard: number | null;
  setChatCard: (id: number | null) => void;
  /** Close the card and open the chat about it. */
  discuss: (id: number) => void;
  sidebarCollapsed: boolean;
  toggleSidebar: () => void;
  focusedId: number | null;
  setFocusedId: (id: number | null) => void;
  /** The current view tells the shell which cards `j` and `k` walk through. */
  setQueue: (ids: number[]) => void;
}

const Ctx = createContext<UiState | null>(null);

export function useUi(): UiState {
  const value = useContext(Ctx);
  if (!value) throw new Error("useUi needs a UiProvider");
  return value;
}

/** Register the ordered card ids of the page so `j` / `k` / Enter work on it. */
export function useQueue(ids: number[]) {
  const { setQueue } = useUi();
  const key = ids.join(",");
  useEffect(() => {
    setQueue(ids);
    return () => setQueue([]);
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [key, setQueue]);
}

export const typing = (t: EventTarget | null) => {
  const el = t as HTMLElement | null;
  if (!el) return false;
  return el.isContentEditable || ["INPUT", "TEXTAREA", "SELECT"].includes(el.tagName) || el.getAttribute?.("role") === "combobox";
};

export const overlayOpen = () => document.querySelector('[role="dialog"],[role="alertdialog"],[role="menu"],[role="listbox"]') !== null;

export function UiProvider({ children }: { children: React.ReactNode }) {
  const [paletteOpen, setPaletteOpen] = useState(false);
  useEffect(() => {
    openPalette = () => setPaletteOpen(true);
    return () => {
      openPalette = null;
    };
  }, []);
  const [sheetOpen, setSheetOpen] = useState(false);
  const [feedbackOpen, setFeedbackOpen] = useState(false);
  const [focusedId, setFocusedId] = useState<number | null>(null);
  const queue = useRef<number[]>([]);
  const focused = useRef<number | null>(null);
  focused.current = focusedId;
  const route = useRoute();

  // Collapsed by default under 1280px until the user picks a state.
  const narrow = typeof window !== "undefined" && window.innerWidth < 1280;
  const [sidebar, setSidebar] = usePref<"open" | "collapsed">("factory-board.sidebar", narrow ? "collapsed" : "open", ["open", "collapsed"]);
  const [panel, setPanel] = usePref<"none" | "activity" | "orchestrator">("factory-board.panel", "none", ["none", "activity", "orchestrator"]);

  const toggleSidebar = useCallback(() => setSidebar(sidebar === "open" ? "collapsed" : "open"), [sidebar, setSidebar]);
  const toggleActivity = useCallback(() => setPanel(panel === "activity" ? "none" : "activity"), [panel, setPanel]);
  const toggleOrchestrator = useCallback(() => setPanel(panel === "orchestrator" ? "none" : "orchestrator"), [panel, setPanel]);
  const [chatCard, setChatCard] = useState<number | null>(null);
  const discuss = useCallback(
    (id: number) => {
      setChatCard(id);
      setPanel("orchestrator");
      closeCard();
    },
    [setPanel],
  );
  const setQueue = useCallback((ids: number[]) => {
    queue.current = ids;
  }, []);

  useEffect(() => {
    let chord = 0;
    const move = (delta: number) => {
      const ids = queue.current;
      if (ids.length === 0) return;
      const i = focused.current === null ? -1 : ids.indexOf(focused.current);
      const next = ids[Math.min(ids.length - 1, Math.max(0, i + delta))];
      setFocusedId(next);
      // Focus moves with the selection, so a screen reader and Tab follow it.
      requestAnimationFrame(() => {
        const row = document.querySelector(`[data-card-row="${next}"]`);
        row?.scrollIntoView({ block: "nearest" });
        row?.querySelector<HTMLElement>('button[aria-label^="Open "]')?.focus({ preventScroll: true });
      });
    };
    const onKey = (e: KeyboardEvent) => {
      if ((e.metaKey || e.ctrlKey) && e.key.toLowerCase() === "k") {
        e.preventDefault();
        setPaletteOpen((o) => !o);
        return;
      }
      if (e.metaKey || e.ctrlKey || e.altKey) return;
      if (typing(e.target)) return;
      if (overlayOpen()) return;
      const key = e.key === "/" && e.shiftKey ? "?" : e.key;
      if (chord && Date.now() - chord < 1200) {
        chord = 0;
        const target: Record<string, View> = { r: "review", k: "kanban", s: "specs", a: "activity", t: "retro", w: "blueprints" };
        const section: Record<string, SettingsSection> = { ",": "project", p: "file", l: "skills", o: "orchestrator" };
        if (target[key]) {
          e.preventDefault();
          navigate(target[key]);
        } else if (section[key]) {
          e.preventDefault();
          openSettings(section[key]);
        }
        return;
      }
      chord = 0;
      // Decide on the selected row: only where that row offers the action, and never on key repeat.
      const decision: Record<string, string> = { y: "approve", d: "deny", p: "promote" };
      if (decision[key] && focused.current !== null) {
        const button = document.querySelector<HTMLButtonElement>(`[data-card-row="${focused.current}"] [data-key="${decision[key]}"]`);
        if (button) {
          e.preventDefault();
          if (!e.repeat) button.click();
        }
        return;
      }
      switch (key) {
        case "g":
          chord = Date.now();
          break;
        case "c":
          e.preventDefault();
          focusCapture();
          break;
        case "j":
        case "ArrowDown":
          if (key === "ArrowDown" && queue.current.length === 0) break;
          e.preventDefault();
          move(1);
          break;
        case "k":
        case "ArrowUp":
          if (key === "ArrowUp" && queue.current.length === 0) break;
          e.preventDefault();
          move(-1);
          break;
        case "Enter":
          if (focused.current !== null && (e.target as HTMLElement).tagName !== "BUTTON") {
            e.preventDefault();
            openCard(focused.current);
          }
          break;
        case "a":
          e.preventDefault();
          toggleActivity();
          break;
        case "?":
          e.preventDefault();
          setSheetOpen(true);
          break;
        case "Escape":
          setFocusedId(null);
          (document.activeElement as HTMLElement | null)?.blur();
          break;
      }
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, [toggleActivity]);

  // Leaving a page clears the row focus; the next page registers its own queue.
  useEffect(() => setFocusedId(null), [route.view]);

  const value = useMemo<UiState>(
    () => ({
      paletteOpen,
      setPaletteOpen,
      sheetOpen,
      setSheetOpen,
      feedbackOpen,
      setFeedbackOpen,
      activityOpen: panel === "activity",
      toggleActivity,
      orchestratorOpen: panel === "orchestrator",
      toggleOrchestrator,
      chatCard,
      setChatCard,
      discuss,
      sidebarCollapsed: sidebar === "collapsed",
      toggleSidebar,
      focusedId,
      setFocusedId,
      setQueue,
    }),
    [paletteOpen, sheetOpen, feedbackOpen, panel, toggleActivity, toggleOrchestrator, chatCard, discuss, sidebar, toggleSidebar, focusedId, setQueue],
  );
  return <Ctx.Provider value={value}>{children}</Ctx.Provider>;
}
