import { Markdown } from "@/components/Markdown";
import { useState } from "react";
import { NotebookPen, Settings } from "lucide-react";
import { OrchestratorInstructionsDialog } from "@/components/OrchestratorInstructionsDialog";
import { OrchestratorSettingsDialog } from "@/components/OrchestratorSettingsDialog";
import { Button } from "@/components/ui/button";
import { Textarea } from "@/components/ui/textarea";
import { Switch } from "@/components/ui/switch";
import { Tooltip, TooltipContent, TooltipTrigger } from "@/components/ui/tooltip";
import { agoOf } from "@/lib/age";
import { useOrchestrator } from "@/lib/orchestrator";
import { cn } from "@/lib/utils";

const usd = (n: number) => `$${n.toFixed(2)}`;

/** The Orchestrator's switch, whether it is working, and why its last turn failed. */
export function OrchestratorPanel() {
  const { status, busy, set, wake, instruct, askStuck } = useOrchestrator();
  const [text, setText] = useState("");
  const messages = (status?.messages ?? []).slice(-6).reverse();
  const on = status?.enabled ?? false;
  const quiet = !on && (status?.messages ?? []).length === 0;
  const stopped = status?.status.state === "stopped";
  const paused = status?.status.state === "paused";
  const reason = on && (stopped || paused) ? (status?.status.reason ?? null) : null;
  const state = status?.status.state === "working" ? "Working" : paused ? "Paused" : stopped ? "Stopped" : status?.last_turn_at ? `Waiting, looked ${agoOf(status.last_turn_at)}` : "Waiting";
  return (
    <section aria-label="Orchestrator" className={cn("flex flex-col gap-2 rounded-xl border px-4 py-3", reason && (paused ? "border-status-info-border bg-status-info-muted" : "border-status-danger-border bg-status-danger-muted"))}>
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
        {/* Off and never used, it is one switch: the rest is noise until it is on. */}
        {!quiet && <OrchestratorInstructionsDialog>
          <Button size="sm" variant="ghost" className="ml-auto" aria-label="Orchestrator instructions">
            <NotebookPen className="h-4 w-4" aria-hidden />
            Instructions
          </Button>
        </OrchestratorInstructionsDialog>}
        <OrchestratorSettingsDialog>
          <Button size="sm" variant="ghost" className={cn(quiet && "ml-auto")} aria-label="Orchestrator settings">
            <Settings className="h-4 w-4" aria-hidden />
            Settings
          </Button>
        </OrchestratorSettingsDialog>
        {on && (
          <Button size="sm" variant="outline" disabled={busy || !status?.status.can_wake} onClick={wake}>
            Wake
          </Button>
        )}
      </div>
      {reason && <p className="text-sm">{reason}</p>}
      {!quiet && <form
        className="flex flex-col gap-2"
        onSubmit={async (e) => {
          e.preventDefault();
          if (!text.trim()) return;
          if (await instruct(text)) setText("");
        }}
      >
        <label htmlFor="orchestrator-instruction" className="sr-only">
          Instruction for the Orchestrator
        </label>
        <Textarea
          id="orchestrator-instruction"
          rows={2}
          placeholder="Tell it how to work, for example: do the login work first. It keeps this in every later turn."
          value={text}
          onChange={(e) => setText(e.target.value)}
        />
        <div className="flex flex-wrap gap-2">
          <Button type="submit" size="sm" disabled={busy || !text.trim()}>
            Send instruction
          </Button>
          <Button type="button" size="sm" variant="outline" disabled={busy} onClick={() => void askStuck()}>
            What is stuck?
          </Button>
        </div>
      </form>}
      {messages.length > 0 && (
        <ul aria-label="Messages with the Orchestrator" className="flex flex-col gap-2 text-sm">
          {messages.map((m) => (
            <li key={m.id} className="rounded-md border bg-card p-3">
              <p className="font-mono text-xs uppercase tracking-widest text-muted-foreground">
                {m.from === "founder" ? (m.kind === "ask" ? "You asked" : "You said") : "Orchestrator"}, {agoOf(m.at)}
              </p>
              <Markdown text={m.text} className="mt-1" />
            </li>
          ))}
        </ul>
      )}
    </section>
  );
}
