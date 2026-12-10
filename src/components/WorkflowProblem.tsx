import { useCallback, useEffect, useState } from "react";
import { TriangleAlert } from "lucide-react";
import { Button } from "@/components/ui/button";
import { engine, isDemo } from "@/lib/engine";
import { repoForRun, useRepoFolder } from "@/lib/repoFolder";
import { useUi } from "@/lib/ui";

/** A broken workflow.toml stops every run, so say so before one is started. */
export function WorkflowProblem() {
  const folder = useRepoFolder();
  const { configOpen, setConfigOpen, setConfigKind } = useUi();
  const [problem, setProblem] = useState<string | null>(null);

  const check = useCallback(() => {
    if (!folder && !isDemo) return setProblem(null);
    void engine.checkWorkflow(repoForRun()).then(setProblem, () => setProblem(null));
  }, [folder]);

  // Look again when the editor closes, or the window is back in front after an outside edit.
  useEffect(() => {
    check();
    window.addEventListener("focus", check);
    return () => window.removeEventListener("focus", check);
  }, [check, configOpen]);

  if (!problem) return null;
  return (
    <div role="alert" className="flex gap-2 border-b bg-status-warning-muted px-4 py-3 text-sm text-foreground">
      <TriangleAlert className="mt-0.5 size-4 shrink-0" aria-hidden />
      <div className="min-w-0 flex-1">
        <p className="font-medium">workflow.toml has a problem, so runs will not start</p>
        <p className="whitespace-pre-line text-muted-foreground">{problem}</p>
      </div>
      <Button
        size="sm"
        variant="outline"
        className="shrink-0 self-start"
        onClick={() => {
          setConfigKind("workflow");
          setConfigOpen(true);
        }}
      >
        Edit file
      </Button>
    </div>
  );
}
