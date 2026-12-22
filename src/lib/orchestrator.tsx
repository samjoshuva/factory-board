import { useCallback, useEffect, useState } from "react";
import { toast } from "sonner";
import { useBoard } from "@/lib/board";
import { onRunEvent, orchestrator, type OrchestratorState } from "@/lib/engine";
import { adoptRepoFolder, readRepoFolder } from "@/lib/repoFolder";
import { openSettings } from "@/lib/route";

const message = (e: unknown) => (e instanceof Error ? e.message : String(e));

/** The Orchestrator's switch and last turn, kept current by run events and polling. */
export function useOrchestrator() {
  const { refresh } = useBoard();
  const [status, setStatus] = useState<OrchestratorState | null>(null);
  const [busy, setBusy] = useState(false);

  const reload = useCallback(async () => {
    try {
      const next = await orchestrator.status();
      setStatus(next);
      adoptRepoFolder(next.repo);
    } catch {
      // The board's own error state covers a board that cannot be read.
    }
  }, []);

  useEffect(() => {
    void reload();
    const off = onRunEvent(() => void reload());
    const timer = setInterval(() => void reload(), 4000);
    return () => {
      off();
      clearInterval(timer);
    };
  }, [reload]);

  const run = useCallback(
    async (act: () => Promise<OrchestratorState>, failed: string) => {
      setBusy(true);
      try {
        setStatus(await act());
        await refresh(true);
        return true;
      } catch (e) {
        toast.error(failed, { description: message(e) });
        return false;
      } finally {
        setBusy(false);
      }
    },
    [refresh],
  );

  const set = useCallback(
    (enabled: boolean) => {
      const repo = enabled ? readRepoFolder() : (status?.repo ?? readRepoFolder());
      if (!repo) {
        toast.error("Connect a project first", { description: "The Orchestrator reads the project's folder." });
        openSettings("project");
        return;
      }
      void run(() => orchestrator.set(repo, enabled), enabled ? "Could not turn the Orchestrator on" : "Could not turn the Orchestrator off");
    },
    [status, run],
  );

  const wake = useCallback(() => void run(orchestrator.wake, "Could not wake the Orchestrator"), [run]);

  const send = useCallback((text: string, card: number | null) => run(() => orchestrator.send(text, card), "Could not send the message"), [run]);
  const dropInstruction = useCallback((id: number) => void run(() => orchestrator.dropInstruction(id), "Could not drop the instruction"), [run]);
  const stop = useCallback(() => void run(orchestrator.stop, "Could not stop it"), [run]);
  /** A setting changed beside the message box: the agent, its model or its effort. */
  const choose = useCallback((act: () => Promise<OrchestratorState>) => void run(act, "Could not change the model"), [run]);
  const askStuck = useCallback(() => run(orchestrator.askStuck, "Could not ask what is stuck"), [run]);

  return { status, busy, set, wake, send, dropInstruction, stop, choose, askStuck };
}
