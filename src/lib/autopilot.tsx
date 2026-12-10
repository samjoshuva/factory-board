import { createContext, useCallback, useContext, useEffect, useMemo, useRef, useState } from "react";
import { toast } from "sonner";
import { useBoard } from "@/lib/board";
import { adoptRepoFolder } from "@/lib/repoFolder";
import { autopilot, isDemo, onAutopilotStatus, onNeedsYou, type AutopilotStatus } from "@/lib/engine";
import { readRepoFolder } from "@/lib/repoFolder";
import { openCard } from "@/lib/route";
import { useUi } from "@/lib/ui";

interface AutopilotState {
  status: AutopilotStatus | null;
  /** Set while the status could not be read and nothing has loaded yet. */
  error: string | null;
  busy: boolean;
  /** Turn it on or off for the connected repo. With no repo connected, opens Connect repo instead. */
  set: (enabled: boolean) => Promise<boolean>;
  toggle: () => Promise<boolean>;
  reload: () => Promise<void>;
}

const Ctx = createContext<AutopilotState | null>(null);

export function useAutopilot(): AutopilotState {
  const value = useContext(Ctx);
  if (!value) throw new Error("useAutopilot needs an AutopilotProvider");
  return value;
}

const message = (e: unknown) => (e instanceof Error ? e.message : String(e));

/**
 * Autopilot's status for the whole app. It listens to the engine's `autopilot-status` pushes and
 * `needs_you` run-events inside the Tauri shell, and polls in demo mode, where the demo backend
 * simulates the same pushes. A `needs_you` event raises a toast with an Open action.
 */
export function AutopilotProvider({ children }: { children: React.ReactNode }) {
  const { refresh, cardById } = useBoard();
  const { setConnectOpen } = useUi();
  const [status, setStatus] = useState<AutopilotStatus | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);
  const last = useRef("");
  const titles = useRef(cardById);
  titles.current = cardById;

  const apply = useCallback((next: AutopilotStatus) => {
    const sig = JSON.stringify(next);
    if (sig === last.current) return;
    last.current = sig;
    setStatus(next);
    setError(null);
    adoptRepoFolder(next.repo);
  }, []);

  const reload = useCallback(async () => {
    try {
      apply(await autopilot.status());
    } catch (e) {
      setError(`Could not read autopilot's status: ${message(e)}`);
    }
  }, [apply]);

  useEffect(() => {
    void reload();
    const off = onAutopilotStatus((s) => {
      apply(s);
      void refresh();
    });
    // Pushes are the live path in the shell; polling covers demo mode and a missed push.
    const timer = setInterval(() => void reload(), isDemo ? 4000 : 20000);
    return () => {
      off();
      clearInterval(timer);
    };
  }, [apply, reload, refresh]);

  useEffect(
    () =>
      onNeedsYou((n) => {
        const title = titles.current(n.card)?.title;
        toast(`#${n.card} needs you`, {
          description: title ? `${title}. ${n.reason}` : n.reason,
          action: { label: "Open", onClick: () => openCard(n.card) },
        });
        void refresh(true);
      }),
    [refresh],
  );

  const set = useCallback(
    async (enabled: boolean) => {
      const repo = enabled ? readRepoFolder() : status?.repo ?? readRepoFolder();
      if (enabled && !repo) {
        toast.error("Connect a repo first", {
          description: "Autopilot works in the repo's checkout and reads its factory.toml.",
          action: { label: "Connect a repo", onClick: () => setConnectOpen(true) },
        });
        setConnectOpen(true);
        return false;
      }
      setBusy(true);
      try {
        apply(await autopilot.set(repo, enabled));
        toast.success(enabled ? "Autopilot is on" : "Autopilot is off", {
          description: enabled
            ? "It builds, proves and drafts plans. It stops at every decision that is yours."
            : "Nothing starts by itself. Runs already going finish.",
        });
        await refresh(true);
        return true;
      } catch (e) {
        toast.error(enabled ? "Could not turn autopilot on" : "Could not turn autopilot off", {
          description: `${message(e)} Nothing changed; check the repo folder and try again.`,
        });
        return false;
      } finally {
        setBusy(false);
      }
    },
    [status, apply, refresh, setConnectOpen],
  );

  const toggle = useCallback(() => set(!(status?.enabled ?? false)), [set, status]);

  const value = useMemo<AutopilotState>(() => ({ status, error, busy, set, toggle, reload }), [status, error, busy, set, toggle, reload]);
  return <Ctx.Provider value={value}>{children}</Ctx.Provider>;
}
