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
import { SegmentedControl } from "@/components/ui/segmented";
import { Skeleton } from "@/components/ui/skeleton";
import { Textarea } from "@/components/ui/textarea";
import { PhaseEditor } from "@/components/PhaseEditor";
import { engine } from "@/lib/engine";
import { repoForRun, repoName } from "@/lib/repoFolder";
import { useUi } from "@/lib/ui";

const message = (e: unknown) => (e instanceof Error ? e.message : String(e));

const FILES = {
  factory: {
    name: "factory.toml",
    about: "agent, setup, checks, gates and limits",
    missing: "This repo has no factory.toml yet. This is a draft; nothing is written until you save.",
    read: engine.readConfig,
    check: engine.checkConfig,
    save: engine.saveConfig,
  },
  workflow: {
    name: "workflow.toml",
    about: "skills and instructions for each kind of work",
    missing: "This repo has no workflow.toml, so the board uses the one shown here. Nothing is written until you save.",
    read: engine.readWorkflow,
    check: engine.checkWorkflowText,
    save: engine.saveWorkflow,
  },
};

/**
 * Edit the connected repo's two files. The engine validates them; an invalid file is never written.
 * workflow.toml opens as fields per phase; both views edit the same text and save the same file.
 */
export function ProjectFileDialog() {
  const { configOpen, setConfigOpen, setConnectOpen, configKind, setConfigKind } = useUi();
  const file = FILES[configKind];
  const folder = repoForRun();
  const [text, setText] = useState("");
  /** What is on disk; `null` when the repo has no file yet. `undefined` until loaded. */
  const [saved, setSaved] = useState<string | null | undefined>(undefined);
  const [problems, setProblems] = useState<string[]>([]);
  const [error, setError] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);
  const [confirm, setConfirm] = useState<"discard" | "reload" | "switch" | null>(null);
  /** workflow.toml opens as a list of phases; the text is one click away. */
  const [view, setView] = useState<"phases" | "text">("phases");
  const listing = configKind === "workflow" && view === "phases";

  const load = useCallback(async () => {
    setSaved(undefined);
    setText("");
    setError(null);
    setProblems([]);
    if (!folder) return;
    try {
      const loadedFile = await file.read(folder);
      setText(loadedFile.text);
      setSaved(loadedFile.on_disk ? loadedFile.text : null);
    } catch (e) {
      setError(message(e));
    }
  }, [folder, file]);

  useEffect(() => {
    if (configOpen) void load();
  }, [configOpen, load]);

  // Check as the founder types, a moment after they stop.
  useEffect(() => {
    if (saved === undefined) return;
    let stale = false;
    const timer = setTimeout(() => {
      file.check(text).then((p) => !stale && setProblems(p), () => {});
    }, 300);
    return () => {
      stale = true;
      clearTimeout(timer);
    };
  }, [text, saved, file]);

  const loaded = saved !== undefined;
  const dirty = loaded && saved !== null && text !== saved;

  const save = async () => {
    if (saved === undefined) return;
    setBusy(true);
    setError(null);
    try {
      await file.save(folder, text, saved);
      setSaved(text);
      toast.success(`Saved ${file.name}`, { description: "It applies from the next agent run." });
    } catch (e) {
      setError(message(e));
    } finally {
      setBusy(false);
    }
  };

  const other = configKind === "factory" ? "workflow" : "factory";
  // An untouched draft of a file that does not exist yet is not a change worth asking about.
  const choose = (kind: typeof configKind) => {
    if (kind === configKind) return;
    if (dirty) setConfirm("switch");
    else setConfigKind(kind);
  };

  return (
    <>
      <Dialog open={configOpen} onOpenChange={(open) => (!open && dirty ? setConfirm("discard") : setConfigOpen(open))}>
        <DialogContent className="max-w-3xl">
          <DialogHeader>
            <DialogTitle>Edit {file.name}</DialogTitle>
            <DialogDescription>
              {folder ? `How the board works on ${repoName(folder)}: ${file.about}.` : "Connect a repo first."}
            </DialogDescription>
          </DialogHeader>
          {folder && (
            <SegmentedControl
              className="w-fit"
              label="File"
              value={configKind}
              onChange={choose}
              options={[
                { value: "factory", label: FILES.factory.name },
                { value: "workflow", label: FILES.workflow.name },
              ]}
            />
          )}
          {folder && configKind === "workflow" && (
            <SegmentedControl
              className="w-fit"
              label="View"
              value={view}
              onChange={setView}
              options={[
                { value: "phases", label: "Phases" },
                { value: "text", label: "Text" },
              ]}
            />
          )}
          {listing && folder ? (
            loaded ? (
              <div className="flex flex-col gap-2">
                <PhaseEditor text={text} onChange={setText} folder={folder} />
                <div aria-live="polite" className="text-sm">
                  {error && <p className="text-status-danger-fg">{error}</p>}
                </div>
              </div>
            ) : (
              !error && <Skeleton className="h-[50vh] w-full" />
            )
          ) : !folder ? (
            <Button
              className="w-fit"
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
                <p className="text-sm text-muted-foreground">{file.missing}</p>
              )}
              {loaded ? (
                <Textarea
                  aria-label={file.name}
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
            <AlertDialogDescription>Your edits to {file.name} have not been saved.</AlertDialogDescription>
          </AlertDialogHeader>
          <AlertDialogFooter>
            <AlertDialogCancel>Keep editing</AlertDialogCancel>
            <Button
              onClick={() => {
                if (confirm === "reload") void load();
                else if (confirm === "switch") setConfigKind(other);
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
