import { useEffect, useRef, useState } from "react";
import { NotebookPen, Settings, X, Zap } from "lucide-react";
import { Markdown } from "@/components/Markdown";
import { RunningDot } from "@/components/card-bits";
import { OrchestratorInstructionsDialog } from "@/components/OrchestratorInstructionsDialog";
import { FounderQuestion } from "@/components/QuestionsPanel";
import { Button } from "@/components/ui/button";
import { IconButton } from "@/components/ui/icon-button";
import { Composer } from "@/components/ui/composer";
import { Switch } from "@/components/ui/switch";
import { Tooltip, TooltipContent, TooltipTrigger } from "@/components/ui/tooltip";
import { agoOf } from "@/lib/age";
import { useBoard } from "@/lib/board";
import { cardRef } from "@/lib/engine";
import { useOrchestrator } from "@/lib/orchestrator";
import { openSettings } from "@/lib/route";
import { useUi } from "@/lib/ui";
import { cn } from "@/lib/utils";

const usd = (n: number) => `$${n.toFixed(2)}`;

/**
 * The Orchestrator beside the page: a chat with it, oldest first, with the questions it (or a phase) is waiting on
 * you for at the end of the thread and one box to write in.
 */
export function OrchestratorPanel() {
  const { status, busy, set, wake, instruct, askStuck } = useOrchestrator();
  const { review, kanban } = useBoard();
  const { toggleOrchestrator } = useUi();
  const [text, setText] = useState("");
  const thread = useRef<HTMLDivElement>(null);
  const messages = status?.messages ?? [];
  const questions = [...(review?.questions ?? [])].sort((a, b) => a.asked_at - b.asked_at || a.id - b.id);
  const on = status?.enabled ?? false;
  const stopped = status?.status.state === "stopped";
  const paused = status?.status.state === "paused";
  const working = status?.status.state === "working";
  const reason = on && (stopped || paused) ? (status?.status.reason ?? null) : null;
  const state = working ? "Working" : paused ? "Paused" : stopped ? "Stopped" : status?.last_turn_at ? `Looked ${agoOf(status.last_turn_at)}` : "Waiting";
  const limit = status?.status.daily_limit_usd ?? null;
  const spent = status?.status.spend_today_usd ?? 0;
  const title = (id: number) => kanban?.columns.flatMap((c) => c.cards).find((c) => c.id === id)?.title ?? `Card ${cardRef(id)}`;

  // A chat reads from its end: follow new messages and questions.
  const last = messages[messages.length - 1]?.id;
  useEffect(() => {
    if (thread.current) thread.current.scrollTop = thread.current.scrollHeight;
  }, [last, questions.length]);

  const send = async () => {
    if (!text.trim() || busy) return;
    if (await instruct(text)) setText("");
  };

  return (
    <aside aria-label="Orchestrator" className="fixed bottom-2 right-2 top-[var(--titlebar)] z-40 flex w-96 max-w-[calc(100vw-1rem)] flex-col overflow-hidden rounded-xl border bg-background shadow-lg min-[1200px]:static min-[1200px]:shrink-0 min-[1200px]:shadow-card">
      <header className="flex items-center gap-2 border-b px-4 py-3">
        <h2 className="font-mono text-xs uppercase tracking-widest text-muted-foreground">Orchestrator</h2>
        <span aria-live="polite" className="flex items-center gap-1.5 text-xs text-muted-foreground">
          {working && <RunningDot />}
          {on ? state : "Off"}
        </span>
        <span className="flex-1" />
        <IconButton dense label="Close" onClick={toggleOrchestrator}>
          <X />
        </IconButton>
      </header>

      <div className="flex items-center gap-3 border-b px-4 py-2">
        <Tooltip>
          <TooltipTrigger asChild>
            <label className="flex cursor-pointer items-center gap-2 text-sm font-medium">
              <Switch checked={on} disabled={status === null || busy} onCheckedChange={set} aria-label="Orchestrator" />
              <span>{on ? "On" : "Turn on"}</span>
            </label>
          </TooltipTrigger>
          <TooltipContent className="max-w-64 whitespace-normal">
            An agent that directs the board: it drafts plans, starts a Worker on each ready card, runs the Checks and sends failures back. It never approves, merges or completes your tasks, and opens the draft pull request only where the project file lets it. Each look is a paid model run.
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
          <OrchestratorInstructionsDialog>
            <Button size="icon" variant="ghost" aria-label="Orchestrator instructions" title="Instructions per blueprint">
              <NotebookPen aria-hidden />
            </Button>
          </OrchestratorInstructionsDialog>
          <IconButton label="Orchestrator settings" variant="ghost" onClick={() => openSettings("orchestrator")}>
            <Settings />
          </IconButton>
        </span>
      </div>

      {reason && <p className={cn("border-b px-4 py-2 text-sm", paused ? "bg-status-info-muted" : "bg-status-danger-muted")}>{reason}</p>}

      <div ref={thread} className="min-h-0 flex-1 overflow-y-auto p-4">
        {messages.length === 0 && questions.length === 0 && (
          <p className="text-sm text-muted-foreground">
            {on ? "Nothing yet. Its notes and answers appear here." : "Off. Turn it on to have it plan, start builds and send failures back."}
          </p>
        )}
        <ol aria-label="Messages with the Orchestrator" className="flex flex-col gap-4 text-sm">
          {messages.map((m) => (
            <li key={m.id} className={cn("flex flex-col gap-1", m.from === "founder" && "items-end")}>
              <p className="font-mono text-xs uppercase tracking-widest text-muted-foreground">
                {m.from === "founder" ? "You" : "Orchestrator"}, {agoOf(m.at)}
              </p>
              <div className={cn("max-w-full", m.from === "founder" && "max-w-[85%] rounded-lg bg-muted px-3 py-2")}>
                <Markdown text={m.text} />
              </div>
            </li>
          ))}
          {questions.map((q) => (
            <li key={`q-${q.id}`} className="rounded-lg border border-status-warning-border bg-status-warning-muted p-3">
              <FounderQuestion question={q} title={title(q.card)} />
            </li>
          ))}
        </ol>
      </div>

      <div className="border-t p-3">
        <Composer
          id="orchestrator-instruction"
          label="Message the Orchestrator"
          placeholder="Ask or steer, for example: do the login work first."
          value={text}
          onChange={setText}
          onSend={() => void send()}
          sendLabel="Send"
          busy={busy}
          hint="Kept for every later turn."
          actions={
            <Button type="button" size="sm" variant="ghost" disabled={busy} onClick={() => void askStuck()}>
              What is stuck?
            </Button>
          }
        />
      </div>
    </aside>
  );
}
