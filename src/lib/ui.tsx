import { createContext, useCallback, useContext, useEffect, useMemo, useRef, useState } from "react";
import { navigate, openCard, useRoute, type View } from "@/lib/route";
import { usePref } from "@/lib/prefs";

// The capture box registers itself so `c` and the palette can focus it from anywhere.
let captureEl: HTMLInputElement | null = null;
let focusCaptureWhenMounted = false;

export function registerCapture(el: HTMLInputElement | null) {
  captureEl = el;
  if (el && focusCaptureWhenMounted) {
    focusCaptureWhenMounted = false;
    el.focus();
  }
}

export function focusCapture() {
  if (captureEl && captureEl.offsetParent !== null) {
    captureEl.focus();
    captureEl.select();
    return;
  }
  focusCaptureWhenMounted = true;
  navigate("review");
}

export type ConfigKind = "factory" | "workflow";

interface UiState {
  paletteOpen: boolean;
  setPaletteOpen: (open: boolean) => void;
  sheetOpen: boolean;
  setSheetOpen: (open: boolean) => void;
  connectOpen: boolean;
  setConnectOpen: (open: boolean) => void;
  configOpen: boolean;
  setConfigOpen: (open: boolean) => void;
  /** Which of the repo's two files the editor shows. */
  configKind: ConfigKind;
  setConfigKind: (kind: ConfigKind) => void;
  activityOpen: boolean;
  toggleActivity: () => void;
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

const typing = (t: EventTarget | null) => {
  const el = t as HTMLElement | null;
  if (!el) return false;
  return el.isContentEditable || ["INPUT", "TEXTAREA", "SELECT"].includes(el.tagName) || el.getAttribute?.("role") === "combobox";
};

const overlayOpen = () => document.querySelector('[role="dialog"],[role="alertdialog"],[role="menu"],[role="listbox"]') !== null;

export function UiProvider({ children }: { children: React.ReactNode }) {
  const [paletteOpen, setPaletteOpen] = useState(false);
  const [sheetOpen, setSheetOpen] = useState(false);
  const [connectOpen, setConnectOpen] = useState(false);
  const [configOpen, setConfigOpen] = useState(false);
  const [configKind, setConfigKind] = useState<ConfigKind>("factory");
  const [focusedId, setFocusedId] = useState<number | null>(null);
  const queue = useRef<number[]>([]);
  const focused = useRef<number | null>(null);
  focused.current = focusedId;
  const route = useRoute();

  // Collapsed by default under 1280px until the user picks a state.
  const narrow = typeof window !== "undefined" && window.innerWidth < 1280;
  const [sidebar, setSidebar] = usePref<"open" | "collapsed">("factory-board.sidebar", narrow ? "collapsed" : "open", ["open", "collapsed"]);
  const [activity, setActivity] = usePref<"open" | "closed">("factory-board.activity", "closed", ["open", "closed"]);

  const toggleSidebar = useCallback(() => setSidebar(sidebar === "open" ? "collapsed" : "open"), [sidebar, setSidebar]);
  const toggleActivity = useCallback(() => setActivity(activity === "open" ? "closed" : "open"), [activity, setActivity]);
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
        const target: Record<string, View> = { r: "review", k: "kanban", s: "specs", a: "activity", t: "retro", l: "skills" };
        if (target[key]) {
          e.preventDefault();
          navigate(target[key]);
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
          setActivity(activity === "open" ? "closed" : "open");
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
  }, [activity, setActivity]);

  // Leaving a page clears the row focus; the next page registers its own queue.
  useEffect(() => setFocusedId(null), [route.view]);

  const value = useMemo<UiState>(
    () => ({
      paletteOpen,
      setPaletteOpen,
      sheetOpen,
      setSheetOpen,
      connectOpen,
      setConnectOpen,
      configOpen,
      setConfigOpen,
      configKind,
      setConfigKind,
      activityOpen: activity === "open",
      toggleActivity,
      sidebarCollapsed: sidebar === "collapsed",
      toggleSidebar,
      focusedId,
      setFocusedId,
      setQueue,
    }),
    [paletteOpen, sheetOpen, connectOpen, configOpen, configKind, activity, toggleActivity, sidebar, toggleSidebar, focusedId, setQueue],
  );
  return <Ctx.Provider value={value}>{children}</Ctx.Provider>;
}
