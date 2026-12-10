import { useEffect, useState } from "react";
import { ArrowUpLeft, FlaskConical, Hand, TriangleAlert } from "lucide-react";
import { Button } from "@/components/ui/button";
import { useActions } from "@/lib/actions";
import { Skeleton } from "@/components/ui/skeleton";
import { SegmentedControl } from "@/components/ui/segmented";
import { engine, type StepType, type WorkflowOutline } from "@/lib/engine";

export const STEP_LABEL: Record<StepType, string> = {
  agent: "Agent run",
  checks: "Checks and proof",
  approval: "Approval",
  deliver: "Deliver",
};

/**
 * A Project's Workflows as a list of phases: name, Step type, whether it waits for a person and
 * where a failure goes. Read only: it asks the engine, which reads the file the board runs.
 * `version` changes when the file may have, so the list is read again.
 */
export function WorkflowPhases({ folder, version }: { folder: string; version?: string | null }) {
  const [outline, setOutline] = useState<WorkflowOutline | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [picked, setPicked] = useState<string | null>(null);
  const actions = useActions();

  useEffect(() => {
    let stale = false;
    setError(null);
    engine.workflowOutline(folder).then(
      (o) => !stale && setOutline(o),
      (e) => !stale && setError(e instanceof Error ? e.message : String(e)),
    );
    return () => {
      stale = true;
    };
  }, [folder, version]);

  if (error) return <p className="text-sm text-status-danger-fg">{error}</p>;
  if (!outline) return <Skeleton className="h-[50vh] w-full" />;

  const shown = outline.workflows.find((w) => w.name === picked) ?? outline.workflows.find((w) => w.is_default) ?? outline.workflows[0];

  return (
    <div className="flex h-[50vh] flex-col gap-3 overflow-y-auto">
      {!outline.on_disk && (
        <p className="text-sm text-muted-foreground">This repo has no workflow.toml, so the board uses its built-in Workflow.</p>
      )}
      {outline.problems.length > 0 && (
        <div role="alert" className="flex gap-2 rounded-md border border-status-warning-border bg-status-warning-muted px-3 py-2 text-sm">
          <TriangleAlert className="mt-0.5 size-4 shrink-0" aria-hidden />
          <div className="min-w-0">
            <p className="font-medium">
              {outline.workflows.length === 0 ? "workflow.toml cannot be read" : "The board cannot run all of workflow.toml"}
            </p>
            {outline.problems.map((p) => (
              <p key={p} className="whitespace-pre-line text-muted-foreground">{p}</p>
            ))}
          </div>
        </div>
      )}
      {outline.workflows.length > 1 && (
        <SegmentedControl
          className="w-fit"
          label="Workflow"
          value={shown?.name ?? ""}
          onChange={setPicked}
          options={outline.workflows.map((w) => ({ value: w.name, label: w.is_default ? `${w.name} (default)` : w.name }))}
        />
      )}
      {shown && (
        <>
          {shown.base && (
            <p className="text-sm text-muted-foreground">
              Based on {shown.base}. Phases marked Differs change a setting of the base.
            </p>
          )}
          {shown.labels.length > 0 && (
            <p className="text-sm text-muted-foreground">Cards labelled {shown.labels.join(", ")} take this Workflow.</p>
          )}
          <div className="flex flex-wrap items-center gap-2">
            <Button size="sm" variant="outline" disabled={outline.problems.length > 0} onClick={() => void actions.startTestCard(folder, shown.name)}>
              <FlaskConical /> Try this Workflow
            </Button>
            <p className="text-sm text-muted-foreground">Makes a test Card that walks every phase and delivers nothing.</p>
          </div>
          <ol className="flex flex-col gap-2">
            {shown.phases.map((p, i) => (
              <li key={p.name} className="flex items-start gap-3 rounded-md border bg-card px-3 py-2">
                <span className="mt-0.5 w-5 shrink-0 font-mono text-xs text-muted-foreground">{i + 1}</span>
                <div className="min-w-0 flex-1">
                  <p className="text-sm font-medium">
                    {p.name}
                    {p.changed.length > 0 && (
                      <span className="ml-2 font-mono text-xs uppercase tracking-wide text-status-info-fg">
                        Differs: {p.changed.join(", ")}
                      </span>
                    )}
                  </p>
                  <p className="font-mono text-xs uppercase tracking-wide text-muted-foreground">{STEP_LABEL[p.step]}</p>
                </div>
                <div className="flex flex-col items-end gap-1 text-xs text-muted-foreground">
                  {p.waits && (
                    <span className="inline-flex items-center gap-1">
                      <Hand className="size-3" aria-hidden /> Waits for a person
                    </span>
                  )}
                  {p.on_fail ? (
                    <span className="inline-flex items-center gap-1">
                      <ArrowUpLeft className="size-3" aria-hidden /> On failure back to {p.on_fail.back_to}
                      {p.on_fail.retries != null && `, ${p.on_fail.retries} ${p.on_fail.retries === 1 ? "try" : "tries"}`}
                    </span>
                  ) : (
                    <span>On failure stops and asks</span>
                  )}
                </div>
              </li>
            ))}
          </ol>
        </>
      )}
    </div>
  );
}
