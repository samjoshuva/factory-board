import { useCallback, useEffect, useState } from "react";
import { toast } from "sonner";
import { agoOf } from "@/lib/age";
import { onSyncStatus, repoSync, type SyncSnapshot } from "@/lib/engine";

// One shared copy of the sync status, so the sidebar row, the empty-board hint and the import
// panel always agree. The shell pushes `sync-status` after every pass; we also read it on mount.
let current: SyncSnapshot | null = null;
let started = false;
const listeners = new Set<(s: SyncSnapshot | null) => void>();
const refreshers = new Set<() => void>();

function publish(s: SyncSnapshot | null) {
  current = s;
  listeners.forEach((l) => l(s));
}

function start() {
  if (started) return;
  started = true;
  void repoSync.status().then(publish, () => undefined);
  onSyncStatus((s) => {
    publish(s);
    // A finished pass may have added cards.
    if (!s.syncing) refreshers.forEach((r) => r());
  });
}

/** Call when the board should re-read after a pass (the board provider registers itself). */
export function onSyncSettled(cb: () => void): () => void {
  refreshers.add(cb);
  return () => void refreshers.delete(cb);
}

/** The sync snapshot; `null` until the first read. */
export function useSyncSnapshot(): SyncSnapshot | null {
  const [s, setS] = useState<SyncSnapshot | null>(current);
  useEffect(() => {
    listeners.add(setS);
    start();
    setS(current);
    return () => void listeners.delete(setS);
  }, []);
  return s;
}

/** Run one pull now and say how it went. Returns the snapshot. */
export async function syncNow(opts: { quiet?: boolean } = {}): Promise<SyncSnapshot | null> {
  if (current) publish({ ...current, syncing: true });
  try {
    const s = await repoSync.now();
    publish(s);
    refreshers.forEach((r) => r());
    if (!opts.quiet) toastResult(s);
    return s;
  } catch (e) {
    publish(current ? { ...current, syncing: false } : null);
    if (!opts.quiet) toast.error("Sync did not run", { description: `${e instanceof Error ? e.message : String(e)} Try Sync now again.` });
    return null;
  }
}

export function toastResult(s: SyncSnapshot) {
  const r = s.status.last_result;
  if (r && typeof r === "object" && "error" in r) {
    toast.error("Sync failed", { description: r.error });
  } else if (r && typeof r === "object" && "imported" in r && r.imported > 0) {
    toast.success(`Imported ${r.imported} ${r.imported === 1 ? "issue" : "issues"}`);
  } else {
    toast.success("Synced", { description: "GitHub had nothing new for this filter." });
  }
}

export type SyncTone = "ok" | "busy" | "failed" | "off";

export interface SyncView {
  tone: SyncTone;
  /** The status as words: never colour alone. */
  label: string;
  /** One line under the label in the details. */
  detail: string;
  error: string | null;
}

/** The status as text. `nowMs` is a parameter so the label can tick. */
export function describeSync(s: SyncSnapshot | null, nowMs = Date.now()): SyncView {
  if (!s || !s.repo) return { tone: "off", label: "Not connected", detail: "Connect a repo to pull its issues.", error: null };
  if (s.syncing) return { tone: "busy", label: "Syncing...", detail: "Reading GitHub now.", error: null };
  const { last_result: r, last_success_at: ok, last_attempt_at: tried } = s.status;
  if (r && typeof r === "object" && "error" in r) {
    return {
      tone: "failed",
      label: "Sync failed",
      detail: ok ? `Last worked ${agoOf(ok, nowMs)}.` : "It has not worked yet.",
      error: r.error,
    };
  }
  if (!tried || !ok) return { tone: "ok", label: "Waiting for first sync", detail: "The first pull runs within a minute.", error: null };
  return { tone: "ok", label: `Synced ${agoOf(ok, nowMs)}`, detail: r === "unchanged" ? "GitHub had nothing new." : "Pulled changes from GitHub.", error: null };
}

/** Re-render every 30 seconds so "2m ago" stays true. */
export function useNow(intervalMs = 30_000): number {
  const [now, setNow] = useState(() => Date.now());
  useEffect(() => {
    const t = setInterval(() => setNow(Date.now()), intervalMs);
    return () => clearInterval(t);
  }, [intervalMs]);
  return now;
}

// The import filter panel opens from the sync popover, the palette and the empty-board hint.
let panelOpen = false;
const panelListeners = new Set<(open: boolean) => void>();

export function setImportPanelOpen(open: boolean) {
  panelOpen = open;
  panelListeners.forEach((l) => l(open));
}

export function useImportPanel(): [boolean, (open: boolean) => void] {
  const [open, setOpen] = useState(panelOpen);
  useEffect(() => {
    panelListeners.add(setOpen);
    return () => void panelListeners.delete(setOpen);
  }, []);
  return [open, useCallback((o: boolean) => setImportPanelOpen(o), [])];
}
