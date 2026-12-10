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
import { Dialog, DialogContent, DialogDescription, DialogFooter, DialogHeader, DialogTitle } from "@/components/ui/dialog";
import { Skeleton } from "@/components/ui/skeleton";
import { Textarea } from "@/components/ui/textarea";
import { engine } from "@/lib/engine";
import { repoForRun, repoName } from "@/lib/repoFolder";
import { useUi } from "@/lib/ui";

const message = (e: unknown) => (e instanceof Error ? e.message : String(e));

/** Edit the connected repo's factory.toml. The engine validates it; an invalid file is never written. */
export function ProjectFileDialog() {
  const { configOpen, setConfigOpen, setConnectOpen } = useUi();
  const folder = repoForRun();
  const [text, setText] = useState("");
  /** What is on disk; `null` when the repo has no file yet. `undefined` until loaded. */
  const [saved, setSaved] = useState<string | null | undefined>(undefined);
  const [problems, setProblems] = useState<string[]>([]);
  const [error, setError] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);
  const [confirm, setConfirm] = useState<"discard" | "reload" | null>(null);

  const load = useCallback(async () => {
    setSaved(undefined);
    setError(null);
    setProblems([]);
    if (!folder) return;
    try {
      const file = await engine.readConfig(folder);
      setText(file.text);
      setSaved(file.on_disk ? file.text : null);
    } catch (e) {
      setError(message(e));
    }
  }, [folder]);

  useEffect(() => {
    if (configOpen) void load();
  }, [configOpen, load]);

  // Check as the founder types, a moment after they stop.
  useEffect(() => {
    if (saved === undefined) return;
    let stale = false;
    const timer = setTimeout(() => {
      engine.checkConfig(text).then((p) => !stale && setProblems(p), () => {});
    }, 300);
    return () => {
      stale = true;
      clearTimeout(timer);
    };
  }, [text, saved]);

  const loaded = saved !== undefined;
  const dirty = loaded && saved !== null && text !== saved;

  const save = async () => {
    if (saved === undefined) return;
    setBusy(true);
    setError(null);
    try {
      await engine.saveConfig(folder, text, saved);
      setSaved(text);
      toast.success("Saved factory.toml", { description: "It applies from the next agent run." });
    } catch (e) {
      setError(message(e));
    } finally {
      setBusy(false);
    }
  };

  return (
    <>
      <Dialog open={configOpen} onOpenChange={(open) => (!open && dirty ? setConfirm("discard") : setConfigOpen(open))}>
        <DialogContent className="max-w-3xl">
          <DialogHeader>
            <DialogTitle>Edit factory.toml</DialogTitle>
            <DialogDescription>
              {folder ? `How the board builds and checks ${repoName(folder)}: agent, setup, checks, gates and limits.` : "Connect a repo first."}
            </DialogDescription>
          </DialogHeader>
          {!folder ? (
            <Button
              className="self-start"
              onClick={() => {
                setConfigOpen(false);
                setConnectOpen(true);
              }}
            >
              Connect a repo
            </Button>
          ) : (
            <div className="flex flex-col gap-2">
              {saved === null && (
                <p className="text-sm text-muted-foreground">This repo has no factory.toml yet. This is a draft; nothing is written until you save.</p>
              )}
              {loaded ? (
                <Textarea
                  aria-label="factory.toml"
                  className="h-[50vh] resize-none font-mono leading-relaxed md:text-xs"
                  spellCheck={false}
                  autoCapitalize="off"
                  autoCorrect="off"
                  value={text}
                  onChange={(e) => setText(e.target.value)}
                  onKeyDown={(e) => {
                    if ((e.metaKey || e.ctrlKey) && e.key === "s") {
                      e.preventDefault();
                      if (!busy && problems.length === 0) void save();
                    }
                  }}
                />
              ) : (
                !error && <Skeleton className="h-[50vh] w-full" />
              )}
              <div aria-live="polite" className="text-sm">
                {error && <p className="text-status-danger-fg">{error}</p>}
                {problems.map((p) => (
                  <p key={p} className="text-status-danger-fg">{p}</p>
                ))}
              </div>
            </div>
          )}
          <DialogFooter>
            {folder && (
              <Button variant="ghost" onClick={() => (dirty ? setConfirm("reload") : void load())}>
                Reload from disk
              </Button>
            )}
            <Button disabled={!loaded || busy || problems.length > 0 || (saved !== null && !dirty)} onClick={() => void save()}>
              Save
            </Button>
          </DialogFooter>
        </DialogContent>
      </Dialog>
      <AlertDialog open={confirm !== null} onOpenChange={(open) => !open && setConfirm(null)}>
        <AlertDialogContent>
          <AlertDialogHeader>
            <AlertDialogTitle>Discard your changes?</AlertDialogTitle>
            <AlertDialogDescription>Your edits to factory.toml have not been saved.</AlertDialogDescription>
          </AlertDialogHeader>
          <AlertDialogFooter>
            <AlertDialogCancel>Keep editing</AlertDialogCancel>
            <Button
              onClick={() => {
                if (confirm === "reload") void load();
                else setConfigOpen(false);
                setConfirm(null);
              }}
            >
              Discard
            </Button>
          </AlertDialogFooter>
        </AlertDialogContent>
      </AlertDialog>
    </>
  );
}
