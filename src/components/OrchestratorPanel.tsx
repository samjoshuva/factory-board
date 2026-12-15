import { Markdown } from "@/components/Markdown";
import { useState } from "react";
import { ArrowRight, Bot, NotebookPen, Settings, Zap } from "lucide-react";
import { RunningDot } from "@/components/card-bits";
import { OrchestratorInstructionsDialog } from "@/components/OrchestratorInstructionsDialog";
import { Button } from "@/components/ui/button";
import { IconButton } from "@/components/ui/icon-button";
import { Composer } from "@/components/ui/composer";
import { Switch } from "@/components/ui/switch";
import { Tooltip, TooltipContent, TooltipTrigger } from "@/components/ui/tooltip";
import { agoOf } from "@/lib/age";
import { useBoard } from "@/lib/board";
import { useOrchestrator } from "@/lib/orchestrator";
import { openSettings } from "@/lib/route";
import { cn } from "@/lib/utils";

const usd = (n: number) => `$${n.toFixed(2)}`;

/**
 * The Orchestrator as a briefing: what it last said, who it is waiting on, and one box to steer it. The switch,
 * spend and wake stay in one line; the rest of its settings live in Settings.
 */
export function OrchestratorPanel() {
  const { status, busy, set, wake, instruct, askStuck } = useOrchestrator();
  const { review } = useBoard();
  const [text, setText] = useState("");
  const [earlier, setEarlier] = useState(false);
  const all = status?.messages ?? [];
  const said = all.filter((m) => m.from === "orchestrator").slice(-1)[0];
  const history = all.filter((m) => m.id !== said?.id).slice(-8).reverse();
  const on = status?.enabled ?? false;
  const quiet = !on && all.length === 0;
  const stopped = status?.status.state === "stopped";
  const paused = status?.status.state === "paused";
  const working = status?.status.state === "working";
  const reason = on && (stopped || paused) ? (status?.status.reason ?? null) : null;
  const state = working ? "Working" : paused ? "Paused" : stopped ? "Stopped" : status?.last_turn_at ? `Looked ${agoOf(status.last_turn_at)}` : "Waiting";
  const waitingOnYou = review?.needs_you.length ?? 0;
  const limit = status?.status.daily_limit_usd ?? null;
  const spent = status?.status.spend_today_usd ?? 0;

  const send = async () => {
    if (!text.trim() || busy) return;
    if (await instruct(text)) setText("");
  };

  return (
    <section
      aria-label="Orchestrator"
      className={cn("flex min-h-0 flex-col rounded-xl border bg-muted p-1", reason && (paused ? "border-status-info-border" : "border-status-danger-border"))}
    >
      <div className="flex items-center justify-between gap-3 px-3 py-2 font-mono text-xs uppercase tracking-widest text-muted-foreground">
        <h2 className="flex items-center gap-2">
          <Bot className="size-3.5" aria-hidden />
          Orchestrator
        </h2>
        <span aria-live="polite" className="flex items-center gap-2">
          {working && <RunningDot />}
          {on ? state : "Off"}
        </span>
      </div>

      <div className="flex min-h-0 flex-1 flex-col divide-y rounded-lg border bg-card shadow-card">
        <div className="flex items-center gap-3 px-3 py-2.5">
          <Tooltip>
            <TooltipTrigger asChild>
              <label className="flex cursor-pointer items-center gap-2 text-sm font-medium">
                <Switch checked={on} disabled={status === null || busy} onCheckedChange={set} aria-label="Orchestrator" />
                <span>{on ? "On" : "Turn on"}</span>
              </label>
            </TooltipTrigger>
            <TooltipContent className="max-w-64 whitespace-normal">
              An agent that directs the board: it drafts plans, starts a Worker on each ready card, runs Proving and sends failures back. It never approves, merges or completes your tasks, and opens the draft pull request only where the project file lets it. Each look is a paid model run.
            </TooltipContent>
          </Tooltip>
          {status && (
            <span className="font-mono text-xs tabular-nums text-muted-foreground" title="What the Orchestrator's own runs cost, apart from the Workers'">
              {usd(spent)}
              {limit !== null ? ` / ${usd(limit)}` : ""} today
            </span>
          )}
          <span className="ml-auto flex items-center">
            {on && (
              <IconButton label="Wake the Orchestrator now" variant="ghost" disabled={busy || !status?.status.can_wake} onClick={wake}>
                <Zap />
              </IconButton>
            )}
            <IconButton label="Orchestrator settings" variant="ghost" onClick={() => openSettings("orchestrator")}>
              <Settings />
            </IconButton>
          </span>
        </div>

        {reason && <p className={cn("px-3 py-2 text-sm", paused ? "bg-status-info-muted" : "bg-status-danger-muted")}>{reason}</p>}

        {/* Off and never used, it is one switch: the rest is noise until it is on. */}
        {quiet ? (
          <p className="px-3 py-3 text-sm text-muted-foreground">Off. Turn it on to have it plan, start builds and send failures back.</p>
        ) : (
          <>
            <div className="max-h-72 overflow-y-auto px-3 py-3 text-sm">
              <p className="font-mono text-xs uppercase tracking-widest text-muted-foreground">{said ? `Last said, ${agoOf(said.at)}` : "Last said"}</p>
              {said ? <Markdown text={said.text} className="mt-1" /> : <p className="mt-1 text-muted-foreground">Nothing yet. Its notes and answers appear here.</p>}
            </div>

            {waitingOnYou > 0 && (
              <div className="flex items-center justify-between gap-3 px-3 py-2 text-sm">
                <span>
                  Waiting on you: <span className="font-medium tabular-nums">{waitingOnYou}</span> {waitingOnYou === 1 ? "card" : "cards"}
                </span>
                <Button size="sm" variant="ghost" onClick={() => document.getElementById("band-needs_you")?.scrollIntoView({ block: "start" })}>
                  Go <ArrowRight />
                </Button>
              </div>
            )}

            {history.length > 0 && (
              <div className="px-3 py-2">
                <Button variant="link" className="h-auto min-h-6 p-0 text-xs text-muted-foreground" aria-expanded={earlier} onClick={() => setEarlier((v) => !v)}>
                  {earlier ? "Hide earlier" : `Earlier (${history.length})`}
                </Button>
                {earlier && (
                  <ul aria-label="Earlier messages with the Orchestrator" className="mt-2 flex max-h-56 flex-col gap-3 overflow-y-auto text-sm">
                    {history.map((m) => (
                      <li key={m.id}>
                        <p className="font-mono text-xs uppercase tracking-widest text-muted-foreground">
                          {m.from === "founder" ? (m.kind === "ask" ? "You asked" : "You said") : "Orchestrator"}, {agoOf(m.at)}
                        </p>
                        <Markdown text={m.text} className="mt-0.5" />
                      </li>
                    ))}
                  </ul>
                )}
              </div>
            )}

            <div className="p-3">
              <Composer
                id="orchestrator-instruction"
                label="Steer the Orchestrator"
                placeholder="Steer it, for example: do the login work first."
                value={text}
                onChange={setText}
                onSend={() => void send()}
                sendLabel="Steer"
                busy={busy}
                hint="Kept for every later turn."
                actions={
                  <Button type="button" size="sm" variant="ghost" disabled={busy} onClick={() => void askStuck()}>
                    What is stuck?
                  </Button>
                }
              />
            </div>
          </>
        )}
      </div>

      {!quiet && (
        <div className="px-1 pt-1">
          <OrchestratorInstructionsDialog>
            <Button size="sm" variant="ghost" aria-label="Orchestrator instructions">
              <NotebookPen className="h-4 w-4" aria-hidden />
              Instructions per workflow
            </Button>
          </OrchestratorInstructionsDialog>
        </div>
      )}
    </section>
  );
}
