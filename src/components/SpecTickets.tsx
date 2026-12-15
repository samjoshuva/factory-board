import { useState } from "react";
import { Pause, Play } from "lucide-react";
import { toast } from "sonner";
import { Button } from "@/components/ui/button";
import { Checkbox } from "@/components/ui/checkbox";
import { Label } from "@/components/ui/label";
import { Textarea } from "@/components/ui/textarea";
import {
  AlertDialog,
  AlertDialogCancel,
  AlertDialogContent,
  AlertDialogDescription,
  AlertDialogFooter,
  AlertDialogHeader,
  AlertDialogTitle,
} from "@/components/ui/alert-dialog";
import { CardNumber } from "@/components/card-bits";
import { ChildStageChip } from "@/components/spec-bits";
import { phaseLabel, useBoard } from "@/lib/board";
import { cardRef, specRuns, type SpecChild } from "@/lib/engine";
import { repoForRun } from "@/lib/repoFolder";
import { cn } from "@/lib/utils";

const refs = (ids: number[]) => ids.map(cardRef).join(", ");

/** The line under a Ticket: what it waits for, what came before it, why it is not built. */
function detail(r: SpecChild, paused: boolean): string {
  if (r.stage === "left_out") return `Not built: ${r.why ?? "left out"}.`;
  if (r.stage === "waiting") return `Waits for ${refs(r.waits_for)} to finish.`;
  if (r.stage === "needs_you") return "Needs you. Open it to answer.";
  if (r.stage === "failed") return "Failed. Open it to see why, then send it on.";
  if (r.stage === "paused") return paused ? "Held while the Spec is paused." : "Paused: nothing new starts on it until you go on.";
  const after = r.blockers.length ? `Comes after ${refs(r.blockers)}.` : "Nothing comes before it.";
  return r.stage === "landed" ? `Merged into the Spec's branch. ${after}` : r.stage === "done" ? `Delivered. ${after}` : after;
}

const message = (e: unknown) => (e instanceof Error ? e.message : String(e));

/**
 * A Spec's Tickets, and its run: one start, what has landed, what is holding the end, leaving a
 * Ticket out, and sending the finished whole back to the Tickets a note is for.
 */
export function SpecTickets({ spec, heading, onOpenCard }: { spec: number; heading: string; onOpenCard: (id: number) => void }) {
  const board = useBoard();
  const progress = board.specs?.find((s) => s.id === spec);
  const [busy, setBusy] = useState(false);
  const [leaving, setLeaving] = useState<{ card: number; waits: number[] } | null>(null);
  const [picked, setPicked] = useState<number[] | null>(null);
  const [note, setNote] = useState("");
  if (!progress) return null;
  // In the order they run; a board that has not sent the order yet shows them as they are.
  const rows: SpecChild[] = progress.order?.length ? progress.order : progress.children.map((c) => ({ id: c.id, stage: "ready" as const, waits_for: [], why: null, blockers: [] }));
  // The parent is a card of its own while the finished whole is checked and approved.
  const ending = progress.running && progress.children.some((c) => c.id !== spec) && board.stage(progress.parent) === "review";

  const act = async (what: () => Promise<unknown>, failed: string) => {
    setBusy(true);
    try {
      await what();
      await board.refresh(true);
      return true;
    } catch (e) {
      toast.error(failed, { description: message(e) });
      return false;
    } finally {
      setBusy(false);
    }
  };
  const leave = async (card: number) => {
    const waits = await specRuns.waitsOn(card).catch(() => []);
    setLeaving({ card, waits });
  };

  return (
    <section aria-label="Tickets" className="flex flex-col gap-2">
      <div className="flex flex-wrap items-center justify-between gap-2">
        <h3 className={heading}>
          {progress.running
            ? `Tickets (${progress.landed.length} of ${progress.total} landed)`
            : `Tickets (${progress.shipped} of ${progress.total} done)`}
        </h3>
        {!progress.running && progress.total > 0 && progress.shipped < progress.total && (
          <Button size="sm" disabled={busy} onClick={() => void act(() => specRuns.start(spec, repoForRun()), "The Spec did not start")}>
            <Play aria-hidden /> Start the Spec
          </Button>
        )}
        {progress.running && !ending && (
          <Button size="sm" variant="outline" disabled={busy} onClick={() => void act(() => specRuns.pause(spec, !progress.paused), progress.paused ? "The Spec did not go on" : "The Spec did not pause")}>
            {progress.paused ? <Play aria-hidden /> : <Pause aria-hidden />} {progress.paused ? "Go on" : "Pause the Spec"}
          </Button>
        )}
        {ending && picked === null && (
          <Button size="sm" variant="outline" onClick={() => setPicked([])}>
            Send back
          </Button>
        )}
      </div>
      {progress.running && progress.paused && (
        <p role="status" className="rounded-md border bg-muted px-3 py-2 text-sm">
          Paused. Work already running carries on, and nothing new starts until you go on.
        </p>
      )}
      {progress.children.length === 0 ? (
        <p className="text-sm text-muted-foreground">No Tickets yet. Add them where the work comes from and sync.</p>
      ) : (
        <ol className="divide-y" aria-label="Tickets in the order they run">
          {rows.map((r, i) => {
            const c = progress.children.find((x) => x.id === r.id);
            if (!c) return null;
            const landed = r.stage === "landed";
            const out = r.stage === "left_out";
            const finished = landed || r.stage === "done";
            return (
              <li key={c.id} className="flex flex-col gap-1 py-2.5">
                <div className="flex flex-wrap items-center gap-x-3 gap-y-1.5 text-sm">
                  {picked !== null && (
                    <Checkbox
                      aria-label={`The note is for ${cardRef(c.id)}`}
                      disabled={!landed}
                      checked={picked.includes(c.id)}
                      onCheckedChange={(on) => setPicked((p) => (on ? [...(p ?? []), c.id] : (p ?? []).filter((x) => x !== c.id)))}
                    />
                  )}
                  <span className="w-5 shrink-0 font-mono text-xs tabular-nums text-muted-foreground" aria-hidden>{i + 1}</span>
                  <CardNumber id={c.id} className="min-w-9" />
                  <Button variant="link" onClick={() => onOpenCard(c.id)} className="h-auto min-h-6 min-w-0 flex-1 basis-40 justify-start p-0 text-left font-normal text-foreground">
                    <span className="truncate">{c.title}</span>
                  </Button>
                  <ChildStageChip stage={r.stage} className="w-24" />
                  <span className="hidden w-24 truncate text-xs text-muted-foreground sm:inline">{finished || out ? "" : phaseLabel(c)}</span>
                  {progress.running && !finished && picked === null && (
                    <span className="flex gap-1">
                      {!out && !progress.paused && (
                        <Button
                          size="sm"
                          variant="ghost"
                          disabled={busy}
                          onClick={() => void act(() => specRuns.pause(c.id, r.stage !== "paused"), r.stage === "paused" ? "It did not go on" : "It was not paused")}
                        >
                          {r.stage === "paused" ? "Go on" : "Pause"}
                          <span className="sr-only"> {cardRef(c.id)}</span>
                        </Button>
                      )}
                      <Button size="sm" variant="ghost" disabled={busy} onClick={() => (out ? void act(() => specRuns.leaveOut(c.id, false), "It was not taken back") : void leave(c.id))}>
                        {out ? "Take back" : "Leave out"}
                        <span className="sr-only"> {cardRef(c.id)}</span>
                      </Button>
                    </span>
                  )}
                </div>
                <p className={cn("pl-8 text-xs sm:pl-[5.25rem]", r.stage === "failed" ? "text-status-danger-fg" : "text-muted-foreground")}>{detail(r, progress.paused)}</p>
              </li>
            );
          })}
        </ol>
      )}
      {picked !== null && (
        <div className="flex flex-col gap-2 rounded-md border bg-muted p-3">
          <Label htmlFor="spec-note">What should the chosen Tickets change?</Label>
          <Textarea id="spec-note" value={note} onChange={(e) => setNote(e.target.value)} className="bg-background" />
          <div className="flex gap-2">
            <Button
              size="sm"
              disabled={busy || picked.length === 0 || !note.trim()}
              onClick={() =>
                void act(() => specRuns.sendBack(spec, picked, note), "It was not sent back").then((ok) => {
                  if (ok) {
                    setPicked(null);
                    setNote("");
                  }
                })
              }
            >
              Send back to {picked.length} {picked.length === 1 ? "Ticket" : "Tickets"}
            </Button>
            <Button size="sm" variant="ghost" onClick={() => setPicked(null)}>
              Cancel
            </Button>
          </div>
        </div>
      )}
      <AlertDialog open={leaving !== null} onOpenChange={(open) => !open && setLeaving(null)}>
        <AlertDialogContent>
          <AlertDialogHeader>
            <AlertDialogTitle>Leave {leaving && cardRef(leaving.card)} out of the Spec?</AlertDialogTitle>
            <AlertDialogDescription>
              It is not built, and the parent stays open after delivery.
              {leaving && leaving.waits.length > 0 && ` ${leaving.waits.map(cardRef).join(", ")} will wait, because ${leaving.waits.length === 1 ? "it depends" : "they depend"} on it.`}
            </AlertDialogDescription>
          </AlertDialogHeader>
          <AlertDialogFooter>
            <AlertDialogCancel autoFocus>Cancel</AlertDialogCancel>
            <Button
              onClick={() => {
                const card = leaving?.card;
                setLeaving(null);
                if (card !== undefined) void act(() => specRuns.leaveOut(card, true), "It was not left out");
              }}
            >
              Leave it out
            </Button>
          </AlertDialogFooter>
        </AlertDialogContent>
      </AlertDialog>
    </section>
  );
}
