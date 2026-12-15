import { cardRef } from "@/lib/engine";
import { useState } from "react";
import { CircleStop, Play, RotateCcw } from "lucide-react";
import {
  AlertDialog,
  AlertDialogCancel,
  AlertDialogContent,
  AlertDialogDescription,
  AlertDialogFooter,
  AlertDialogHeader,
  AlertDialogTitle,
} from "@/components/ui/alert-dialog";
import { Button } from "@/components/ui/button";
import { useActions } from "@/lib/actions";
import type { CardPage } from "@/lib/engine";

/** Stop a running agent. No confirm: the run keeps its worktree and session and can resume. */
export function StopRunButton({ cardId, className }: { cardId: number; className?: string }) {
  const actions = useActions();
  const [busy, setBusy] = useState(false);
  return (
    <Button
      size="sm"
      variant="outline"
      className={className}
      aria-label={`Stop the agent on ${cardRef(cardId)}`}
      disabled={busy}
      onClick={async () => {
        setBusy(true);
        await actions.stopRun(cardId);
        setBusy(false);
      }}
    >
      <CircleStop aria-hidden /> Stop
    </Button>
  );
}

/**
 * The ways on from a build that failed or was stopped: resume the stored session, start one
 * when there is no worktree, or throw the worktree away and start again. A row (`primaryOnly`)
 * shows only the way on that deletes nothing.
 */
export function BuildRecovery({ page, primaryOnly }: { page: CardPage; primaryOnly?: boolean }) {
  const actions = useActions();
  const [busy, setBusy] = useState(false);
  const [confirm, setConfirm] = useState(false);
  const { card, run } = page;
  const recovered = page.timeline.some((e) => e.kind.type === "recovered");
  const resume = !!run?.resumable;
  // The engine also starts a fresh run in the same worktree when a crash, or a Stop, left no
  // session.
  const start = !resume && (!run?.has_worktree || recovered || run.state === "stopped");
  const restart = !!run?.discardable;

  const go = async (resuming: boolean) => {
    setBusy(true);
    await actions.startRun(card.id, resuming);
    setBusy(false);
  };

  return (
    <>
      {resume && (
        <Button size="sm" variant={primaryOnly ? "outline" : "default"} disabled={busy} aria-label={`Resume ${cardRef(card.id)}`} onClick={() => void go(true)}>
          <Play aria-hidden /> Resume
        </Button>
      )}
      {start && (
        <Button size="sm" variant={primaryOnly ? "outline" : "default"} disabled={busy} aria-label={`Start the build for ${cardRef(card.id)}`} onClick={() => void go(false)}>
          <Play aria-hidden /> Start the build
        </Button>
      )}
      {restart && !primaryOnly && (
        <Button size="sm" variant="outline" disabled={busy} onClick={() => setConfirm(true)}>
          <RotateCcw aria-hidden /> Restart the build
        </Button>
      )}
      <AlertDialog open={confirm} onOpenChange={setConfirm}>
        <AlertDialogContent>
          <AlertDialogHeader>
            <AlertDialogTitle>Restart the build for {cardRef(card.id)}?</AlertDialogTitle>
            <AlertDialogDescription>
              This deletes the card's worktree and private database, then builds again from the plan. Changes the agent
              had not committed are lost. Commits on the card's branch are kept.
            </AlertDialogDescription>
          </AlertDialogHeader>
          <AlertDialogFooter>
            <AlertDialogCancel autoFocus>Cancel</AlertDialogCancel>
            <Button
              variant="destructive"
              disabled={busy}
              onClick={async () => {
                setBusy(true);
                await actions.restartRun(card.id);
                setBusy(false);
                setConfirm(false);
              }}
            >
              Delete and restart
            </Button>
          </AlertDialogFooter>
        </AlertDialogContent>
      </AlertDialog>
    </>
  );
}
