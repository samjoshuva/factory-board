import { useState } from "react";
import { Play } from "lucide-react";
import { toast } from "sonner";
import { Badge } from "@/components/ui/badge";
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
import { CardNumber, StatusDot } from "@/components/card-bits";
import { phaseLabel, useBoard } from "@/lib/board";
import { cardRef, specRuns } from "@/lib/engine";
import { useRepoFolder } from "@/lib/repoFolder";
import { cn } from "@/lib/utils";

const message = (e: unknown) => (e instanceof Error ? e.message : String(e));

/**
 * A Spec's Tickets, and its run: one start, what has landed, what is holding the end, leaving a
 * Ticket out, and sending the finished whole back to the Tickets a note is for.
 */
export function SpecTickets({ spec, heading, onOpenCard }: { spec: number; heading: string; onOpenCard: (id: number) => void }) {
  const board = useBoard();
  const folder = useRepoFolder();
  const progress = board.specs?.find((s) => s.id === spec);
  const [busy, setBusy] = useState(false);
  const [leaving, setLeaving] = useState<{ card: number; waits: number[] } | null>(null);
  const [picked, setPicked] = useState<number[] | null>(null);
  const [note, setNote] = useState("");
  if (!progress) return null;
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
          <Button size="sm" disabled={busy || !folder} onClick={() => void act(() => specRuns.start(spec, folder), "The Spec did not start")}>
            <Play aria-hidden /> Start the Spec
          </Button>
        )}
        {ending && picked === null && (
          <Button size="sm" variant="outline" onClick={() => setPicked([])}>
            Send back
          </Button>
        )}
      </div>
      {progress.children.length === 0 ? (
        <p className="text-sm text-muted-foreground">No Tickets yet. Add them where the work comes from and sync.</p>
      ) : (
        <ul className="divide-y">
          {progress.children.map((c) => {
            const landed = progress.landed.includes(c.id);
            const held = progress.held[c.id];
            const out = held?.includes("you left it out") ?? false;
            return (
              <li key={c.id} className="flex flex-col gap-1 py-2">
                <div className="flex items-center gap-3 text-sm">
                  {picked !== null && (
                    <Checkbox
                      aria-label={`The note is for ${cardRef(c.id)}`}
                      disabled={!landed}
                      checked={picked.includes(c.id)}
                      onCheckedChange={(on) => setPicked((p) => (on ? [...(p ?? []), c.id] : (p ?? []).filter((x) => x !== c.id)))}
                    />
                  )}
                  <CardNumber id={c.id} className="w-9" />
                  <Button variant="link" onClick={() => onOpenCard(c.id)} className="h-auto min-h-6 min-w-0 flex-1 justify-start p-0 text-left font-normal text-foreground">
                    <span className="truncate">{c.title}</span>
                  </Button>
                  {landed ? <Badge variant="secondary">Landed</Badge> : <span className="text-xs text-muted-foreground">{phaseLabel(c)}</span>}
                  <StatusDot status={c.status} className="w-24" />
                  {progress.running && !landed && picked === null && (
                    <Button
                      size="sm"
                      variant="ghost"
                      disabled={busy}
                      onClick={() => (out ? void act(() => specRuns.leaveOut(c.id, false), "It was not taken back") : void leave(c.id))}
                    >
                      {out ? "Take back" : "Leave out"}
                    </Button>
                  )}
                </div>
                {held && <p className={cn("pl-12 text-xs", held === "Failed" ? "text-status-danger-fg" : "text-muted-foreground")}>{held}</p>}
              </li>
            );
          })}
        </ul>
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
