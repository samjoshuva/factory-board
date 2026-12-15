import { useRef, useState } from "react";
import type { PhaseSummary, StepMove } from "@/lib/engine";
import { FileUp, Share2, X } from "lucide-react";
import { Button } from "@/components/ui/button";
import { Kbd } from "@/components/ui/kbd";
import { IconButton } from "@/components/ui/icon-button";
import { SegmentedControl } from "@/components/ui/segmented";
import { ChangeBox, DraftFailure, Drafting, needsSetup, Scroll, SetupSteps, type ChangeHandle } from "@/components/SetupSteps";
import { pickWorkflow, Problems, WaySummary, WorkflowPicker } from "@/components/WaySummary";
import { StepForm } from "@/components/StepForm";
import { StepReshape } from "@/components/StepReshape";
import { WorkflowDiagram } from "@/components/WorkflowDiagram";
import { ImportWorkflowDialog, ShareWorkflowDialog } from "@/components/WorkflowShare";
import { ReadinessPanel } from "@/components/ReadinessPanel";
import { WorkflowText } from "@/components/WorkflowText";
import { repoForRun, repoName, useRepoFolder } from "@/lib/repoFolder";
import { useSetup } from "@/lib/useSetup";
import { agoOf } from "@/lib/age";
import { dismissUpdate, lastUpdate, type WayChanges } from "@/lib/wayChanges";

type Tab = "summary" | "diagram" | "text";

/** How the project works: read it, and change it by saying what should be different. A project with no setup gets one here. */
export function HowYouWorkView() {
  useRepoFolder();
  const folder = repoForRun();
  const setup = useSetup(folder);
  const [tab, setTab] = useState<Tab>("summary");
  const [picked, setPicked] = useState<string | null>(null);
  const [sharing, setSharing] = useState(false);
  const [importing, setImporting] = useState(false);
  const [, setDismissed] = useState(0);
  /** The step form: a step to change, or where to add one. */
  const [form, setForm] = useState<{ step: PhaseSummary | null; after: string | null; copyOf?: PhaseSummary } | null>(null);
  /** A step being moved or taken out, shown as a change first. */
  const [reshape, setReshape] = useState<{ step: string; how: StepMove } | null>(null);
  const change = useRef<ChangeHandle>(null);
  const { way } = setup;
  // A change being drafted for a project that already works a way leaves that way on the page.
  const changing = !!way?.set_up && setup.view?.state === "drafting";
  const settingUp = !setup.loaded || (needsSetup(folder, setup) && !changing);
  // A failed first try at a change leaves the project's own way on the page.
  const onlyFailed = setup.view?.state === "failed" && !setup.view.way && !!way?.set_up;
  const shown = way && pickWorkflow(way, picked);
  const reading = !((settingUp && !onlyFailed) || !way);
  const several = (way?.outline.workflows.length ?? 0) > 1;
  const update = lastUpdate(folder);

  return (
    <div className="flex min-h-0 flex-1 flex-col">
      <header className="flex flex-wrap items-center gap-x-3 gap-y-2 border-b px-4 py-3 sm:px-6">
        <div className="flex min-w-0 flex-1 basis-48 items-baseline gap-2">
          {folder && <span className="truncate text-sm text-muted-foreground">{repoName(folder)} /</span>}
          <h1 className="shrink-0 text-xl font-semibold">How you work</h1>
        </div>
        {reading && (
          <div className="flex items-center gap-2">
            <SegmentedControl
              label="View"
              value={tab}
              onChange={setTab}
              options={[
                { value: "summary", label: "Summary" },
                { value: "diagram", label: "Diagram" },
                { value: "text", label: "File" },
              ]}
            />
            <Button size="sm" variant="outline" disabled={!shown} onClick={() => setSharing(true)}>
              <Share2 aria-hidden /> Share{several && shown ? ` ${shown.name}` : ""}
            </Button>
            <Button size="sm" variant="outline" onClick={() => setImporting(true)}>
              <FileUp aria-hidden /> Import
            </Button>
          </div>
        )}
      </header>
      {!reading ? (
        <SetupSteps folder={folder} setup={setup} />
      ) : (
        <>
          <Scroll>
            <div className={`mx-auto flex w-full flex-col gap-4 pb-8 ${tab === "text" ? "max-w-5xl" : "max-w-3xl"}`}>
              {changing && setup.view && <Drafting folder={folder} view={setup.view} progress={setup.progress} onStopped={setup.reload} />}
              <DraftFailure setup={setup} />
              {update && (
                <Updated
                  changes={update}
                  several={several}
                  onDismiss={() => {
                    dismissUpdate(folder);
                    setDismissed((n) => n + 1);
                  }}
                />
              )}
              {tab === "summary" && <ReadinessPanel />}
              {tab === "text" ? (
                <WorkflowText folder={folder} onSaved={() => void setup.reload()} />
              ) : (
                <>
                  {several && (
                    <div className="flex flex-wrap items-center gap-x-3 gap-y-2">
                      <span className="text-sm font-medium" aria-hidden>Workflow</span>
                      <WorkflowPicker way={way} value={picked} onChange={setPicked} />
                      <p className="text-sm text-muted-foreground">One for each kind of work.</p>
                    </div>
                  )}
                  <Problems title="The board cannot run this as it is" problems={way.outline.problems} />
                  {!way.outline.on_disk && !several && (
                    <p className="max-w-[65ch] text-sm text-muted-foreground">
                      Cards go through the built-in phases, because this project has not said how it works. Say what should be different in the box below, or press <Kbd>/</Kbd>.
                    </p>
                  )}
                  {tab === "summary" ? (
                    <WaySummary
                      way={way}
                      picked={picked}
                      folder={folder}
                      onChanged={() => void setup.reload()}
                      onEditPhase={(step) => setForm({ step, after: null })}
                      onAddPhase={(after) => setForm({ step: null, after })}
                      onReshape={(phase, how) => setReshape({ step: phase.name, how })}
                      onCopyPhase={(phase) => setForm({ step: null, after: phase.name, copyOf: phase })}
                    />
                  ) : (
                    shown && (
                      <WorkflowDiagram
                        diagram={shown.diagram}
                        label={`State diagram of the ${shown.name} workflow`}
                        onOpen={(step) => {
                          setTab("summary");
                          requestAnimationFrame(() => {
                            const row = document.querySelector<HTMLElement>(`[data-step="${CSS.escape(step)}"]`);
                            row?.scrollIntoView({ block: "center" });
                            row?.querySelector<HTMLElement>("button")?.focus({ preventScroll: true });
                          });
                        }}
                      />
                    )
                  )}
                </>
              )}
            </div>
          </Scroll>
          <ChangeBox ref={change} folder={folder} setup={setup} about={several && tab !== "text" ? shown?.name : undefined} note="Takes one agent run. You read the change before anything is written." />
          {shown && form && (
            <StepForm
              folder={folder}
              workflow={shown}
              step={form.step}
              after={form.after}
              copyOf={form.copyOf}
              open
              onClose={() => setForm(null)}
              onSaved={() => void setup.reload()}
            />
          )}
          {shown && reshape && <StepReshape folder={folder} workflow={shown.name} step={reshape.step} how={reshape.how} onClose={() => setReshape(null)} onSaved={() => void setup.reload()} />}
          {shown && <ShareWorkflowDialog folder={folder} workflow={shown.name} open={sharing} onClose={() => setSharing(false)} />}
          <ImportWorkflowDialog folder={folder} open={importing} onOpenChange={setImporting} onImported={() => void setup.reload()} />
        </>
      )}
    </div>
  );
}

function Updated({ changes, several, onDismiss }: { changes: WayChanges; several: boolean; onDismiss: () => void }) {
  const at = (key: string) => (several ? key.replace(" / ", ": ") : key.split(" / ")[1]);
  const all = [...Object.entries(changes.phases).map(([name, what]) => `${at(name)} (${what.toLowerCase()})`), ...changes.removed.map((name) => `${at(name)} (removed)`)];
  return (
    <div role="status" className="flex items-start gap-2 rounded-md border border-status-info-border bg-status-info-muted px-3 py-2 text-sm">
      <p className="min-w-0 flex-1">
        <span className="font-medium">Updated {agoOf(changes.at)}.</span> {all.length > 0 ? all.join(", ") : "The phases are the same as before."}
      </p>
      <IconButton label="Dismiss" dense onClick={onDismiss}>
        <X />
      </IconButton>
    </div>
  );
}
