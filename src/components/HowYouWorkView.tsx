import { useState } from "react";
import { Button } from "@/components/ui/button";
import { SegmentedControl } from "@/components/ui/segmented";
import { ChangeBox, needsSetup, Scroll, SetupSteps } from "@/components/SetupSteps";
import { pickWorkflow, Problems, WaySummary, WorkflowPicker } from "@/components/WaySummary";
import { WorkflowDiagram } from "@/components/WorkflowDiagram";
import { ImportWorkflowButton, ShareWorkflowButton } from "@/components/WorkflowShare";
import { WorkflowText } from "@/components/WorkflowText";
import { repoForRun, repoName, useRepoFolder } from "@/lib/repoFolder";
import { useSetup } from "@/lib/useSetup";

type Tab = "summary" | "diagram" | "text";

/** How the project works: read it, and change it by saying what should be different. A project with no setup gets one here. */
export function HowYouWorkView() {
  useRepoFolder();
  const folder = repoForRun();
  const setup = useSetup(folder);
  const [tab, setTab] = useState<Tab>("summary");
  // The diagram, the file and sharing are asked for, not shown.
  const [more, setMore] = useState(false);
  const [picked, setPicked] = useState<string | null>(null);
  const { way } = setup;
  const settingUp = !setup.loaded || needsSetup(folder, setup);
  // A failed first try at a change leaves the project's own way on the page.
  const onlyFailed = setup.view?.state === "failed" && !setup.view.way && !!way?.set_up;
  const shown = way && pickWorkflow(way, picked);

  return (
    <div className="flex min-h-0 flex-1 flex-col">
      <header className="flex flex-wrap items-center gap-x-3 gap-y-2 border-b px-4 py-3 sm:px-6">
        <h1 className="text-xl font-semibold">How you work</h1>
        <span className="font-mono text-xs text-muted-foreground">{folder && repoName(folder)}</span>
        <span className="flex-1" />
        {(!settingUp || onlyFailed) && more && (
          <SegmentedControl
            label="View"
            value={tab}
            onChange={setTab}
            options={[
              { value: "summary", label: "Summary" },
              { value: "diagram", label: "Diagram" },
              { value: "text", label: "Text" },
            ]}
          />
        )}
        {(!settingUp || onlyFailed) && (
          <Button
            variant="ghost"
            size="sm"
            aria-expanded={more}
            onClick={() => {
              setMore(!more);
              setTab("summary");
            }}
          >
            {more ? "Less" : "Diagram, file and sharing"}
          </Button>
        )}
      </header>
      {(settingUp && !onlyFailed) || !way ? (
        <SetupSteps folder={folder} setup={setup} />
      ) : (
        <>
          <Scroll>
            <div className="mx-auto flex w-full max-w-3xl flex-col gap-4 pb-8">
              {setup.view?.failure && <Problems title="The last draft did not finish, so nothing changed" problems={[setup.view.failure]} />}
              {tab === "text" ? (
                <WorkflowText folder={folder} onSaved={() => void setup.reload()} />
              ) : (
                <>
                  <div className="flex flex-wrap items-center gap-2">
                    <WorkflowPicker way={way} value={picked} onChange={setPicked} />
                    <span className="flex-1" />
                    {more && shown && <ShareWorkflowButton folder={folder} workflow={shown.name} />}
                    {more && <ImportWorkflowButton folder={folder} onImported={() => void setup.reload()} />}
                  </div>
                  <Problems title="The board cannot run this as it is" problems={way.outline.problems} />
                  {!way.outline.on_disk && (
                    <p className="max-w-[65ch] text-sm text-muted-foreground">
                      This project has not said how it works, so cards go through the built-in phases. Say below what should be different.
                    </p>
                  )}
                  {tab === "summary" ? (
                    <WaySummary way={way} picked={picked} folder={folder} onChanged={() => void setup.reload()} />
                  ) : (
                    shown && <WorkflowDiagram diagram={shown.diagram} label={`State diagram of the ${shown.name} workflow`} />
                  )}
                </>
              )}
            </div>
          </Scroll>
          {tab !== "text" && (
            <ChangeBox folder={folder} setup={setup} button="Draft the change" note="Takes one agent run. You read the change before anything is written." />
          )}
        </>
      )}
    </div>
  );
}
