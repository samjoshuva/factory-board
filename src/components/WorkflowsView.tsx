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
import { SegmentedControl } from "@/components/ui/segmented";
import { Skeleton } from "@/components/ui/skeleton";
import { Textarea } from "@/components/ui/textarea";
import { ErrorState } from "@/components/card-bits";
import { PhaseEditor } from "@/components/PhaseEditor";
import { WorkflowDiagramView } from "@/components/WorkflowDiagram";
import { ImportWorkflowButton, ShareWorkflowButton } from "@/components/WorkflowShare";
import { engine } from "@/lib/engine";
import { message } from "@/lib/message";
import { repoForRun, repoName, useRepoFolder } from "@/lib/repoFolder";
import { useUi } from "@/lib/ui";


const FILE = "workflow.toml";

/** Unsaved text per repo, so leaving the page and coming back loses nothing. */
const drafts = new Map<string, { text: string; saved: string | null }>();

/**
 * The connected repo's workflow.toml as a page. The engine validates it; an invalid file is never
 * written. It opens as fields per phase; the text view edits the same file. factory.toml has its
 * own page.
 */
export function WorkflowsView() {
  useRepoFolder();
  const folder = repoForRun();
  const { setConnectOpen } = useUi();
  const [text, setText] = useState("");
  /** What is on disk; `null` when the repo has no file yet. `undefined` until loaded. */
  const [saved, setSaved] = useState<string | null | undefined>(undefined);
  const [problems, setProblems] = useState<string[]>([]);
  const [error, setError] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);
  const [confirm, setConfirm] = useState(false);
  const [view, setView] = useState<"phases" | "diagram" | "text">("phases");

  const load = useCallback(
    async (fromDisk: boolean) => {
      setSaved(undefined);
      setError(null);
      setProblems([]);
      if (!folder) return;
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

  // Check as the founder types, a moment after they stop.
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
    } catch (e) {
      setError(message(e));
    } finally {
      setBusy(false);
    }
  };

  const state = !loaded ? "" : problems.length > 0 ? "Fix the problems to save" : saved === null ? "Not written yet" : dirty ? "Unsaved changes" : "Saved";

  return (
    <div
      className="flex min-h-0 flex-1 flex-col"
      onKeyDown={(e) => {
        if ((e.metaKey || e.ctrlKey) && e.key === "s") {
          e.preventDefault();
          void save();
        }
      }}
    >
      <header className="flex flex-wrap items-center gap-x-3 gap-y-2 border-b px-4 py-3 sm:px-6">
        <h1 className="text-xl font-semibold">Workflows</h1>
        <span className="font-mono text-xs text-muted-foreground">{folder ? `${repoName(folder)}/${FILE}` : ""}</span>
        <span className="flex-1" />
        {folder && (
          <>
            <span role="status" className="text-sm text-muted-foreground">{state}</span>
            <SegmentedControl
              label="View"
              value={view}
              onChange={setView}
              options={[
                { value: "phases", label: "Phases" },
                { value: "diagram", label: "Diagram" },
                { value: "text", label: "Text" },
              ]}
            />
            <Button variant="ghost" onClick={() => (dirty ? setConfirm(true) : void load(true))}>
              Reload from disk
            </Button>
            <Button disabled={!canSave} onClick={() => void save()}>
              Save
            </Button>
          </>
        )}
      </header>

      {!folder ? (
        <div className="mx-auto flex max-w-md flex-col items-center gap-3 px-4 py-20 text-center">
          <p className="text-base font-medium">No repo connected.</p>
          <p className="text-sm text-muted-foreground">Connect a repo to set the skills and instructions for each kind of work.</p>
          <Button onClick={() => setConnectOpen(true)}>Connect a repo</Button>
        </div>
      ) : (
        <div className="min-h-0 flex-1 overflow-y-auto px-4 py-6 sm:px-6">
          <div className="mx-auto flex max-w-3xl flex-col gap-4 pb-16">
            <p className="max-w-[65ch] text-sm text-muted-foreground">
              Skills and instructions for each kind of work. Each phase is one step a card goes through. Changes apply from the next agent run.
            </p>
            {error && <ErrorState message={error} onRetry={loaded ? undefined : () => void load(true)} />}
            {!loaded ? (
              !error && <Skeleton role="status" aria-label="Loading workflow.toml" className="h-72 w-full" />
            ) : view === "phases" ? (
              <PhaseEditor
                text={text}
                onChange={setText}
                folder={folder}
                toolbar={(workflow) => (
                  // Share and Import read and write the file on disk, so they wait for the text to match it.
                  <>
                    {workflow && <ShareWorkflowButton folder={folder} workflow={workflow} disabled={dirty} />}
                    <ImportWorkflowButton folder={folder} disabled={dirty} onImported={() => void load(true)} />
                    {dirty && <span className="text-sm text-muted-foreground">Save your changes to share or import.</span>}
                  </>
                )}
              />
            ) : view === "diagram" ? (
              <WorkflowDiagramView text={text} />
            ) : (
              <div className="flex flex-col gap-2">
                {saved === null && (
                  <p className="text-sm text-muted-foreground">
                    This repo has no workflow.toml, so the board uses the one shown here. Nothing is written until you save.
                  </p>
                )}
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
              </div>
            )}
          </div>
        </div>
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
