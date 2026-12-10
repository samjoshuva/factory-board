import { useEffect, useState } from "react";
import { ArrowUpLeft, CalendarClock, Check, FlaskConical, Hand, Pause, Play, TriangleAlert } from "lucide-react";
import { Button } from "@/components/ui/button";
import { useActions } from "@/lib/actions";
import { Badge } from "@/components/ui/badge";
import { Skeleton } from "@/components/ui/skeleton";
import { SegmentedControl } from "@/components/ui/segmented";
import { SecretFields } from "@/components/SecretFields";
import { ImportWorkflowButton, ShareWorkflowButton } from "@/components/WorkflowShare";
import { engine, type PhaseCommands, type SecretStatus, type StepType, type WorkflowOutline } from "@/lib/engine";

export const STEP_LABEL: Record<StepType, string> = {
  agent: "Agent run",
  checks: "Checks and proof",
  approval: "Approval",
  task: "A person's task",
  wait: "Wait",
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
  const [commands, setCommands] = useState<PhaseCommands[]>([]);
  const [secrets, setSecrets] = useState<SecretStatus[]>([]);
  const [approveError, setApproveError] = useState<string | null>(null);

  const readCommands = () => engine.commandApprovals(folder).then(setCommands, () => setCommands([]));
  const readSecrets = () => engine.secrets(folder).then(setSecrets, () => setSecrets([]));
  const approve = (p: PhaseCommands) =>
    engine
      .approveCommands(folder, p.workflow, p.phase, p.commands.map((c) => c.command))
      .then(() => setApproveError(null), (e) => setApproveError(e instanceof Error ? e.message : String(e)))
      .then(readCommands);

  const [reads, setReads] = useState(0);
  const reload = () => setReads((n) => n + 1);

  useEffect(() => {
    let stale = false;
    setError(null);
    setApproveError(null);
    readCommands();
    readSecrets();
    engine.workflowOutline(folder).then(
      (o) => !stale && setOutline(o),
      (e) => !stale && setError(e instanceof Error ? e.message : String(e)),
    );
    return () => {
      stale = true;
    };
  }, [folder, version, reads]);

  if (error) return <p className="text-sm text-status-danger-fg">{error}</p>;
  if (!outline) return <Skeleton className="h-[50vh] w-full" />;

  const shown = outline.workflows.find((w) => w.name === picked) ?? outline.workflows.find((w) => w.is_default) ?? outline.workflows[0];

  const phaseSecrets = (workflow: string, phase: string) => secrets.filter((s) => s.used_by.includes(`${workflow} / ${phase}`));
  const commandsOf = (workflow: string, phase: string) => commands.find((c) => c.workflow === workflow && c.phase === phase);

  return (
    <div className="flex h-[50vh] flex-col gap-3 overflow-y-auto">
      {approveError && <p role="alert" className="text-sm text-status-danger-fg">{approveError}</p>}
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
          {shown.schedule && (
            <div className="flex flex-wrap items-center gap-2 rounded-md border bg-card px-3 py-2">
              <CalendarClock className="size-4 shrink-0 text-muted-foreground" aria-hidden />
              <div className="min-w-0 flex-1">
                <p className="text-sm font-medium">Creates a Card {shown.schedule.every}: {shown.schedule.title}</p>
                <p className="font-mono text-xs uppercase tracking-wide text-muted-foreground">
                  {shown.schedule.paused
                    ? "Paused"
                    : `Next ${new Date(shown.schedule.next_due * 1000).toLocaleDateString(undefined, { timeZone: "UTC", dateStyle: "medium" })}`}
                </p>
              </div>
              <Button
                size="sm"
                variant="outline"
                onClick={() => void actions.setSchedulePaused(folder, shown.name, !shown.schedule!.paused).then(() => engine.workflowOutline(folder).then(setOutline))}
              >
                {shown.schedule.paused ? <Play /> : <Pause />} {shown.schedule.paused ? "Resume" : "Pause"}
              </Button>
            </div>
          )}
          <div className="flex flex-wrap items-center gap-2">
            <Button size="sm" variant="outline" disabled={outline.problems.length > 0} onClick={() => void actions.startTestCard(folder, shown.name)}>
              <FlaskConical /> Try this Workflow
            </Button>
            <p className="text-sm text-muted-foreground">Makes a test Card that walks every phase and delivers nothing.</p>
          </div>
          <div className="flex flex-wrap items-center gap-2">
            <ShareWorkflowButton folder={folder} workflow={shown.name} />
            <ImportWorkflowButton folder={folder} onImported={reload} />
          </div>
          <ol className="flex flex-col gap-2">
            {shown.phases.map((p, i) => (
              <li key={p.name} className="flex flex-wrap items-start gap-3 rounded-md border bg-card px-3 py-2">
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
                {(() => {
                  const own = commandsOf(shown.name, p.name);
                  if (!own) return null;
                  const pending = own.commands.some((c) => !c.approved);
                  return (
                    <div className="mt-2 flex w-full basis-full flex-col gap-1.5 border-t pt-2">
                      <p className="text-xs text-muted-foreground">
                        {p.step === "deliver" ? "Runs when you deliver, by the board." : "Runs with the checks, by the board."} Nothing runs until you approve
                        the exact commands. A changed command asks again.
                      </p>
                      {own.commands.map((c) => (
                        <div key={c.command} className="flex items-center gap-2">
                          <code className="min-w-0 flex-1 break-all rounded-md bg-muted px-2 py-1 font-mono text-xs">{c.command}</code>
                          {c.approved ? (
                            <Badge variant="secondary" className="gap-1">
                              <Check className="size-3" aria-hidden /> Approved
                            </Badge>
                          ) : (
                            <Badge variant="outline">Not approved</Badge>
                          )}
                        </div>
                      ))}
                      {pending && (
                        <Button size="sm" className="w-fit" onClick={() => approve(own)}>
                          Approve {own.commands.length === 1 ? "this command" : "these commands"}
                        </Button>
                      )}
                      {phaseSecrets(shown.name, p.name).length > 0 && (
                        <div className="mt-1 flex flex-col gap-1.5">
                          <p className="text-xs text-muted-foreground">
                            Secrets for these commands. Kept in your keychain, given only to the approved command when you deliver, never to an agent.
                          </p>
                          <SecretFields folder={folder} secrets={phaseSecrets(shown.name, p.name)} onChange={readSecrets} />
                        </div>
                      )}
                    </div>
                  );
                })()}
              </li>
            ))}
          </ol>
        </>
      )}
    </div>
  );
}
