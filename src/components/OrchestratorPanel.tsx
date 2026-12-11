import { Settings } from "lucide-react";
import { OrchestratorSettingsDialog } from "@/components/OrchestratorSettingsDialog";
import { Button } from "@/components/ui/button";
import { Switch } from "@/components/ui/switch";
import { Tooltip, TooltipContent, TooltipTrigger } from "@/components/ui/tooltip";
import { agoOf } from "@/lib/age";
import { useOrchestrator } from "@/lib/orchestrator";
import { cn } from "@/lib/utils";

/** The Orchestrator's switch, whether it is working, and why its last turn failed. */
export function OrchestratorPanel() {
  const { status, busy, set, wake } = useOrchestrator();
  const on = status?.enabled ?? false;
  const failure = status?.failure ?? null;
  const state = status?.working ? "Working" : failure ? "Stopped" : status?.last_turn_at ? `Looked ${agoOf(status.last_turn_at)}` : "Waiting";
  return (
    <section aria-label="Orchestrator" className={cn("flex flex-col gap-2 rounded-xl border px-4 py-3", failure && "border-status-danger-border bg-status-danger-muted")}>
      <div className="flex flex-wrap items-center gap-x-3 gap-y-2">
        <Tooltip>
          <TooltipTrigger asChild>
            <label className="flex cursor-pointer items-center gap-2 text-sm font-medium">
              <Switch checked={on} disabled={status === null || busy} onCheckedChange={set} aria-label="Orchestrator" />
              <span>Orchestrator</span>
            </label>
          </TooltipTrigger>
          <TooltipContent className="max-w-64 whitespace-normal">
            An agent reads the board and records on a card what it would do next. It cannot change anything. Each look is a paid model run.
          </TooltipContent>
        </Tooltip>
        <span aria-live="polite" className="font-mono text-xs uppercase tracking-widest text-muted-foreground">
          {on ? state : "Off"}
        </span>
        <OrchestratorSettingsDialog>
          <Button size="sm" variant="ghost" className="ml-auto" aria-label="Orchestrator settings">
            <Settings className="h-4 w-4" aria-hidden />
            Settings
          </Button>
        </OrchestratorSettingsDialog>
        {on && (
          <Button size="sm" variant="outline" disabled={busy || status?.working} onClick={wake}>
            Wake
          </Button>
        )}
      </div>
      {on && failure && <p className="text-sm">{failure}</p>}
    </section>
  );
}
