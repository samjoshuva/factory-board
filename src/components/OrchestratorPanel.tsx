import { Settings } from "lucide-react";
import { OrchestratorSettingsDialog } from "@/components/OrchestratorSettingsDialog";
import { Button } from "@/components/ui/button";
import { Switch } from "@/components/ui/switch";
import { Tooltip, TooltipContent, TooltipTrigger } from "@/components/ui/tooltip";
import { agoOf } from "@/lib/age";
import { useOrchestrator } from "@/lib/orchestrator";
import { cn } from "@/lib/utils";

const usd = (n: number) => `$${n.toFixed(2)}`;

/** The Orchestrator's switch, whether it is working, and why its last turn failed. */
export function OrchestratorPanel() {
  const { status, busy, set, wake } = useOrchestrator();
  const on = status?.enabled ?? false;
  const stopped = status?.status.state === "stopped";
  const reason = on && stopped ? (status?.status.reason ?? null) : null;
  const state = status?.status.state === "working" ? "Working" : stopped ? "Stopped" : status?.last_turn_at ? `Waiting, looked ${agoOf(status.last_turn_at)}` : "Waiting";
  return (
    <section aria-label="Orchestrator" className={cn("flex flex-col gap-2 rounded-xl border px-4 py-3", reason && "border-status-danger-border bg-status-danger-muted")}>
      <div className="flex flex-wrap items-center gap-x-3 gap-y-2">
        <Tooltip>
          <TooltipTrigger asChild>
            <label className="flex cursor-pointer items-center gap-2 text-sm font-medium">
              <Switch checked={on} disabled={status === null || busy} onCheckedChange={set} aria-label="Orchestrator" />
              <span>Orchestrator</span>
            </label>
          </TooltipTrigger>
          <TooltipContent className="max-w-64 whitespace-normal">
            An agent that directs the board: it drafts plans, starts a Worker on each ready card, runs Proving and sends failures back. It never approves, merges or completes your tasks, and opens the draft pull request only where the project file lets it. Each look is a paid model run.
          </TooltipContent>
        </Tooltip>
        <span aria-live="polite" className="font-mono text-xs uppercase tracking-widest text-muted-foreground">
          {on ? state : "Off"}
        </span>
        {status && (
          <span className="font-mono text-xs uppercase tracking-widest text-muted-foreground" title="What the Orchestrator's own runs cost, apart from the Workers'">
            {usd(status.status.spend_today_usd)} today
            {status.status.daily_limit_usd !== null && ` of ${usd(status.status.daily_limit_usd)}`}
          </span>
        )}
        <OrchestratorSettingsDialog>
          <Button size="sm" variant="ghost" className="ml-auto" aria-label="Orchestrator settings">
            <Settings className="h-4 w-4" aria-hidden />
            Settings
          </Button>
        </OrchestratorSettingsDialog>
        {on && (
          <Button size="sm" variant="outline" disabled={busy || status?.working || stopped} onClick={wake}>
            Wake
          </Button>
        )}
      </div>
      {reason && <p className="text-sm">{reason}</p>}
    </section>
  );
}
