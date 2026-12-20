import { useEffect, useState } from "react";
import { ArrowRight, Circle, CircleCheck, X } from "lucide-react";
import { Button } from "@/components/ui/button";
import { IconButton } from "@/components/ui/icon-button";
import { Tray, TrayHeader } from "@/components/ui/card";
import { openProjectFileAt } from "@/components/ProjectSettingsView";
import { browser, engine, onBrowserStatus } from "@/lib/engine";
import { useOrchestrator } from "@/lib/orchestrator";
import { useRawPref, writePref } from "@/lib/prefs";
import { openSettings } from "@/lib/route";
import { useSyncSnapshot } from "@/lib/syncStatus";
import { focusCapture } from "@/lib/ui";

const KEY = "factory-board.getting-started";

export const showGettingStarted = () => writePref(KEY, "open");

/** Open after a setup is accepted or when asked for; on an empty board until it is closed. */
export function useGettingStarted(emptyBoard: boolean): boolean {
  const pref = useRawPref(KEY);
  return pref === "open" || (emptyBoard && pref !== "closed");
}

/** What the project file says, as far as this list needs it. Null until read, or when it cannot be. */
function useProjectNeeds(folder: string) {
  const [needs, setNeeds] = useState<{ checks: number; screenshots: boolean } | null>(null);
  useEffect(() => {
    let live = true;
    if (!folder) return;
    engine
      .readConfig(folder)
      .then((file) => engine.configOutlineOf(file.text))
      .then(
        (o) => live && o.values && setNeeds({ checks: o.values.checks.length, screenshots: o.values.proof.screenshot.length > 0 }),
        () => undefined,
      );
    return () => {
      live = false;
    };
  }, [folder]);
  return needs;
}

function useBrowserMissing(): boolean {
  const [missing, setMissing] = useState(false);
  useEffect(() => {
    let live = true;
    browser.status().then((s) => live && setMissing(!s.installed), () => undefined);
    const off = onBrowserStatus((s) => live && setMissing(!s.installed));
    return () => {
      live = false;
      off();
    };
  }, []);
  return missing;
}

interface Step {
  done: boolean;
  title: string;
  detail: string;
  action: string;
  go: () => void;
}

/** What is still worth setting once a project works. Nothing here is required. */
export function GettingStarted({ folder, hasWork }: { folder: string; hasWork: boolean }) {
  const needs = useProjectNeeds(folder);
  const snap = useSyncSnapshot();
  const tasks = snap?.source.kind === "dpaperwork" ? snap.source : null;
  const orchestrator = useOrchestrator();
  const browserMissing = useBrowserMissing();
  const checks = needs?.checks ?? 0;
  const on = orchestrator.status?.enabled ?? false;

  const steps: Step[] = [
    { done: hasWork, title: "Add your first piece of work", detail: "A sentence or two is enough. It goes through the phases you accepted.", action: "Add work", go: focusCapture },
    {
      done: checks > 0,
      title: "Say what done means",
      detail: checks > 0 ? `${checks} ${checks === 1 ? "command" : "commands"} must pass before work counts as done.` : "Add the commands that must pass. Work with no commands relies on the Blueprint's checklist.",
      action: "Checks",
      go: () => openProjectFileAt("checks"),
    },
    {
      done: !!tasks || !!snap?.repo,
      title: "Bring work in from elsewhere (optional)",
      detail: tasks
        ? `Tasks from ${tasks.project_name} become cards.`
        : snap?.repo
          ? `Issues from ${snap.repo} become cards.`
          : "Only if the work comes from GitHub issues or dpaperwork Tasks. A folder works without either.",
      action: "Project and GitHub",
      go: () => openSettings("project"),
    },
    {
      done: on,
      title: "Let the Orchestrator run the board (optional)",
      detail: on ? "It is on." : "It is off, so nothing starts or spends by itself. Set a daily limit before you turn it on.",
      action: "Orchestrator",
      go: () => openSettings("orchestrator"),
    },
    ...(needs?.screenshots && browserMissing
      ? [{ done: false, title: "Install the screenshot browser", detail: "This Project proves work with screenshots.", action: "Install", go: () => openSettings("computer") }]
      : []),
  ];

  return (
    <Tray>
      <TrayHeader>
        <h2>Getting started</h2>
        <IconButton dense label="Close getting started" onClick={() => writePref(KEY, "closed")}>
          <X />
        </IconButton>
      </TrayHeader>
      <ul className="divide-y rounded-lg border bg-card">
        {steps.map((s) => (
          <li key={s.title} className="flex flex-wrap items-center gap-3 px-3 py-3">
            {s.done ? <CircleCheck className="size-4 shrink-0 text-status-success" aria-label="Done" /> : <Circle className="size-4 shrink-0 text-muted-foreground" aria-label="Not done" />}
            <div className="min-w-0 flex-1 basis-60">
              <p className="text-sm font-medium">{s.title}</p>
              <p className="text-sm text-muted-foreground">{s.detail}</p>
            </div>
            <Button size="sm" variant="ghost" onClick={s.go}>
              {s.action} <ArrowRight aria-hidden />
            </Button>
          </li>
        ))}
      </ul>
    </Tray>
  );
}
