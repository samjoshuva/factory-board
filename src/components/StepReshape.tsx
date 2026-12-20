import { useEffect, useState } from "react";
import { toast } from "sonner";
import { Button } from "@/components/ui/button";
import { Dialog, DialogContent, DialogDescription, DialogFooter, DialogHeader, DialogTitle } from "@/components/ui/dialog";
import { Skeleton } from "@/components/ui/skeleton";
import { DiffLines } from "@/components/DiffLines";
import { engine, type StepChange, type StepMove } from "@/lib/engine";
import { lineDiff } from "@/lib/lineDiff";
import { message } from "@/lib/message";

const TITLE: Record<StepMove, (step: string) => string> = {
  up: (s) => `Move ${s} up`,
  down: (s) => `Move ${s} down`,
  remove: (s) => `Remove ${s}`,
};

/**
 * Moving a step a place or taking it out, read as a change to blueprint.toml before it is written.
 * The engine refuses what the board could not run, with the reason, and that reason is shown.
 */
export function StepReshape({ folder, blueprint, step, how, onClose, onSaved }: { folder: string; blueprint: string; step: string; how: StepMove; onClose: () => void; onSaved: () => void }) {
  const [change, setChange] = useState<StepChange | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);

  useEffect(() => {
    let live = true;
    setChange(null);
    setError(null);
    engine.stepReshape(folder, blueprint, step, how).then(
      (c) => live && setChange(c),
      (e) => live && setError(message(e)),
    );
    return () => {
      live = false;
    };
  }, [folder, blueprint, step, how]);

  const write = async () => {
    if (!change) return;
    setBusy(true);
    try {
      await engine.saveBlueprint(folder, change.after, change.before);
      toast.success(how === "remove" ? `Removed ${step}` : `Moved ${step} ${how}`, { description: "Cards that start from now use it. Cards already under way keep their version." });
      onSaved();
      onClose();
    } catch (x) {
      setError(message(x));
    } finally {
      setBusy(false);
    }
  };

  return (
    <Dialog open onOpenChange={(o) => !o && onClose()}>
      <DialogContent className="max-h-[88vh] max-w-2xl grid-rows-[auto_minmax(0,1fr)_auto] overflow-hidden">
        <DialogHeader>
          <DialogTitle>{TITLE[how](step)}</DialogTitle>
          <DialogDescription>This is what changes in blueprint.toml. Nothing is written until you say so.</DialogDescription>
        </DialogHeader>
        <div className="-mx-6 flex min-h-0 flex-col gap-3 overflow-y-auto px-6 py-0.5">
          {!change && !error && <Skeleton role="status" aria-label="Reading the change" className="h-32 w-full" />}
          {change && (
            <div className="flex min-w-0 flex-col gap-2">
              {change.before === null && <p className="text-sm text-muted-foreground">This project has no blueprint.toml yet, so this writes the whole file.</p>}
              <DiffLines lines={lineDiff(change.before ?? "", change.after).lines} className="max-h-80" />
            </div>
          )}
          {error && <p role="alert" className="whitespace-pre-line text-sm text-status-danger-fg">{error}</p>}
        </div>
        <DialogFooter>
          <Button variant="outline" onClick={onClose}>{error && !change ? "Close" : "Cancel"}</Button>
          {change && (
            <Button variant={how === "remove" ? "destructive" : "default"} disabled={busy} onClick={() => void write()}>
              {busy ? "Writing" : how === "remove" ? "Remove it" : "Write the file"}
            </Button>
          )}
        </DialogFooter>
      </DialogContent>
    </Dialog>
  );
}
