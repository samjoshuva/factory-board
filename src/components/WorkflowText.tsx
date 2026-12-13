import { useCallback, useEffect, useState } from "react";
import { toast } from "sonner";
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
import { Skeleton } from "@/components/ui/skeleton";
import { Textarea } from "@/components/ui/textarea";
import { ErrorState } from "@/components/card-bits";
import { engine } from "@/lib/engine";
import { message } from "@/lib/message";

const FILE = "workflow.toml";

/** Unsaved text per project, so leaving the page and coming back loses nothing. */
const drafts = new Map<string, { text: string; saved: string | null }>();

/** The project's workflow.toml as text, for an exact edit. The engine checks it; an invalid file is never written. */
export function WorkflowText({ folder, onSaved }: { folder: string; onSaved: () => void }) {
  const [text, setText] = useState("");
  /** What is on disk; `null` when there is no file yet, `undefined` until loaded. */
  const [saved, setSaved] = useState<string | null | undefined>(undefined);
  const [problems, setProblems] = useState<string[]>([]);
  const [error, setError] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);
  const [confirm, setConfirm] = useState(false);

  const load = useCallback(
    async (fromDisk: boolean) => {
      setSaved(undefined);
      setError(null);
      setProblems([]);
      const draft = drafts.get(folder);
      if (draft && !fromDisk) {
        setText(draft.text);
        setSaved(draft.saved);
        return;
      }
      try {
        const file = await engine.readWorkflow(folder);
        drafts.delete(folder);
        setText(file.text);
        setSaved(file.on_disk ? file.text : null);
      } catch (e) {
        setError(message(e));
      }
    },
    [folder],
  );
  useEffect(() => {
    void load(false);
  }, [load]);

  const loaded = saved !== undefined;
  const dirty = loaded && saved !== null && text !== saved;

  useEffect(() => {
    if (!loaded) return;
    if (dirty) drafts.set(folder, { text, saved });
    else drafts.delete(folder);
  }, [folder, text, saved, loaded, dirty]);

  // Check while typing, a moment after it stops.
  useEffect(() => {
    if (saved === undefined) return;
    let stale = false;
    const timer = setTimeout(() => {
      engine.checkWorkflowText(text).then((p) => !stale && setProblems(p), () => {});
    }, 300);
    return () => {
      stale = true;
      clearTimeout(timer);
    };
  }, [text, saved]);

  const canSave = loaded && !busy && problems.length === 0 && (saved === null || dirty);
  const save = async () => {
    if (!canSave) return;
    setBusy(true);
    setError(null);
    try {
      await engine.saveWorkflow(folder, text, saved ?? null);
      setSaved(text);
      toast.success(`Saved ${FILE}`, { description: "It applies from the next agent run." });
      onSaved();
    } catch (e) {
      setError(message(e));
    } finally {
      setBusy(false);
    }
  };

  const state = problems.length > 0 ? "Fix the problems to save" : saved === null ? "Not written yet" : dirty ? "Unsaved changes" : "Saved";

  return (
    <div
      className="flex flex-col gap-2"
      onKeyDown={(e) => {
        if ((e.metaKey || e.ctrlKey) && e.key === "s") {
          e.preventDefault();
          void save();
        }
      }}
    >
      {error && <ErrorState message={error} onRetry={loaded ? undefined : () => void load(true)} />}
      {!loaded && !error && <Skeleton role="status" aria-label={`Loading ${FILE}`} className="h-72 w-full" />}
      {loaded && (
        <>
          <div className="flex flex-wrap items-center gap-2">
            <p className="min-w-0 flex-1 text-sm text-muted-foreground">
              <span className="font-mono text-xs">{FILE}</span> <span role="status">{state}</span>
            </p>
            <Button variant="ghost" onClick={() => (dirty ? setConfirm(true) : void load(true))}>
              Reload from disk
            </Button>
            <Button disabled={!canSave} onClick={() => void save()}>
              Save
            </Button>
          </div>
          {saved === null && <p className="text-sm text-muted-foreground">This project has no {FILE}, so the board uses the one shown here.</p>}
          <Textarea
            aria-label={FILE}
            className="h-[60vh] resize-y font-mono leading-relaxed md:text-xs"
            spellCheck={false}
            autoCapitalize="off"
            autoCorrect="off"
            value={text}
            onChange={(e) => setText(e.target.value)}
          />
          <div aria-live="polite" className="text-sm">
            {problems.map((p) => (
              <p key={p} className="whitespace-pre-line text-status-danger-fg">{p}</p>
            ))}
          </div>
        </>
      )}
      <AlertDialog open={confirm} onOpenChange={setConfirm}>
        <AlertDialogContent>
          <AlertDialogHeader>
            <AlertDialogTitle>Discard your changes?</AlertDialogTitle>
            <AlertDialogDescription>Your edits to {FILE} have not been saved.</AlertDialogDescription>
          </AlertDialogHeader>
          <AlertDialogFooter>
            <AlertDialogCancel>Keep editing</AlertDialogCancel>
            <Button
              onClick={() => {
                setConfirm(false);
                void load(true);
              }}
            >
              Discard
            </Button>
          </AlertDialogFooter>
        </AlertDialogContent>
      </AlertDialog>
    </div>
  );
}
