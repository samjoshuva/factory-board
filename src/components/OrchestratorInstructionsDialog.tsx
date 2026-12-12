import { useCallback, useEffect, useState, type ReactNode } from "react";
import { AlertTriangle } from "lucide-react";
import { toast } from "sonner";
import { Button } from "@/components/ui/button";
import { Dialog, DialogContent, DialogDescription, DialogFooter, DialogHeader, DialogTitle, DialogTrigger } from "@/components/ui/dialog";
import { Label } from "@/components/ui/label";
import { Select, SelectContent, SelectItem, SelectTrigger, SelectValue } from "@/components/ui/select";
import { Textarea } from "@/components/ui/textarea";
import { engine, type WorkflowInstructions } from "@/lib/engine";
import { repoForRun } from "@/lib/repoFolder";

const message = (e: unknown) => (e instanceof Error ? e.message : String(e));

/**
 * How the Orchestrator should run each kind of work: one file per Workflow, kept in the Project. A card keeps the
 * instructions it started with until it is moved to the newer version. They guide the Orchestrator and never widen
 * what it may do.
 */
export function OrchestratorInstructionsDialog({ children }: { children: ReactNode }) {
  const folder = repoForRun();
  const [open, setOpen] = useState(false);
  const [all, setAll] = useState<WorkflowInstructions[] | null>(null);
  const [picked, setPicked] = useState<string | null>(null);
  const [text, setText] = useState("");
  const [error, setError] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);

  const load = useCallback(
    async (keep?: string) => {
      if (!folder) {
        setAll([]);
        return;
      }
      try {
        const list = await engine.orchestratorInstructions(folder);
        setAll(list);
        const name = keep ?? list[0]?.workflow ?? null;
        setPicked(name);
        setText(list.find((i) => i.workflow === name)?.content ?? "");
      } catch (e) {
        setAll([]);
        setError(message(e));
      }
    },
    [folder],
  );

  useEffect(() => {
    if (open) {
      setError(null);
      void load();
    }
  }, [open, load]);

  const current = all?.find((i) => i.workflow === picked) ?? null;
  const saved = current?.content ?? "";

  const save = async () => {
    if (!folder || !current) return;
    setBusy(true);
    setError(null);
    try {
      await engine.saveOrchestratorInstructions(folder, current.workflow, text, current.content);
      toast.success(`Saved the instructions for ${current.workflow}`);
      await load(current.workflow);
    } catch (e) {
      setError(message(e));
    } finally {
      setBusy(false);
    }
  };

  return (
    <Dialog open={open} onOpenChange={setOpen}>
      <DialogTrigger asChild>{children}</DialogTrigger>
      <DialogContent className="max-w-xl">
        <DialogHeader>
          <DialogTitle>Orchestrator instructions</DialogTitle>
          <DialogDescription>
            Say how this kind of work should run: what to do first, when to rework, when to ask you. A card keeps the instructions it started with until you move it to the newer version. They never let the Orchestrator approve, merge or deliver.
          </DialogDescription>
        </DialogHeader>
        {!folder ? (
          <p className="text-sm text-muted-foreground">Connect a project folder first. The instructions are kept in it.</p>
        ) : (
          <div className="flex flex-col gap-3">
            <div className="flex flex-col gap-2">
              <Label htmlFor="instructions-workflow">Workflow</Label>
              <Select
                value={picked ?? ""}
                onValueChange={(name) => {
                  setPicked(name);
                  setText(all?.find((i) => i.workflow === name)?.content ?? "");
                  setError(null);
                }}
              >
                <SelectTrigger id="instructions-workflow">
                  <SelectValue placeholder="Choose a workflow" />
                </SelectTrigger>
                <SelectContent>
                  {all?.map((i) => (
                    <SelectItem key={i.workflow} value={i.workflow}>
                      {i.workflow}
                    </SelectItem>
                  ))}
                </SelectContent>
              </Select>
            </div>
            <div className="flex flex-col gap-2">
              <Label htmlFor="instructions-text">Instructions</Label>
              <Textarea
                id="instructions-text"
                rows={10}
                value={text}
                placeholder="For example: plan first. Rework a failed card once, then ask me. Ask me before touching billing."
                onChange={(e) => setText(e.target.value)}
                spellCheck
              />
              {current && <p className="font-mono text-xs uppercase tracking-widest text-muted-foreground">{current.path}</p>}
            </div>
            {(error || (current?.problems.length ?? 0) > 0) && (
              <p role="alert" className="flex items-start gap-2 text-sm text-destructive">
                <AlertTriangle className="mt-0.5 h-4 w-4 shrink-0" aria-hidden />
                <span>{error ?? current?.problems.join(" ")}</span>
              </p>
            )}
          </div>
        )}
        <DialogFooter>
          <Button variant="outline" onClick={() => setOpen(false)}>
            Close
          </Button>
          <Button disabled={busy || !current || text === saved} onClick={() => void save()}>
            Save
          </Button>
        </DialogFooter>
      </DialogContent>
    </Dialog>
  );
}
