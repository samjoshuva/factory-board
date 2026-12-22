import { useEffect, useRef, useState } from "react";
import { CircleHelp, NotebookPen, Settings, Square, X, Zap } from "lucide-react";
import { ChatModel } from "@/components/ChatModel";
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
import { cardRef, orchestrator } from "@/lib/engine";
import { useOrchestrator } from "@/lib/orchestrator";
import { openCard, openSettings } from "@/lib/route";
import { useUi } from "@/lib/ui";
import { cn } from "@/lib/utils";

const usd = (n: number) => `$${n.toFixed(2)}`;

/**
 * The Orchestrator beside the page: a chat with it, oldest first, with the questions it (or a phase) is waiting on
 * you for at the end of the thread and one box to write in.
 */
export function OrchestratorPanel() {
  const { status, busy, set, wake, send, dropInstruction, stop, choose, askStuck } = useOrchestrator();
  const { review, kanban } = useBoard();
  const { toggleOrchestrator, chatCard, setChatCard } = useUi();
  const [text, setText] = useState("");
  const [steps, setSteps] = useState<string[]>([]);
  const box = useRef<HTMLTextAreaElement>(null);
  const thread = useRef<HTMLDivElement>(null);
  const messages = status?.messages ?? [];
  const questions = [...(review?.questions ?? [])].sort((a, b) => a.asked_at - b.asked_at || a.id - b.id);
  const on = status?.enabled ?? false;
  const stopped = status?.status.state === "stopped";
  const paused = status?.status.state === "paused";
  const working = status?.status.state === "working";
  // Something you wrote that no turn has taken up: it waits for a running turn, or for the usage limit.
  const queued = (status?.wakes ?? []).some((w) => w.chat);
  const reason = (on || queued) && (stopped || paused) ? (status?.status.reason ?? null) : null;
  const state = working ? "Working" : paused ? "Paused" : stopped ? "Stopped" : status?.last_turn_at ? `Looked ${agoOf(status.last_turn_at)}` : "Waiting";
  const limit = status?.status.daily_limit_usd ?? null;
  const spent = status?.status.spend_today_usd ?? 0;
  const title = (id: number) => kanban?.columns.flatMap((c) => c.cards).find((c) => c.id === id)?.title ?? `Card ${cardRef(id)}`;

  // A chat reads from its end: follow new messages and questions.
  const last = messages[messages.length - 1]?.id;
  useEffect(() => {
    if (thread.current) thread.current.scrollTop = thread.current.scrollHeight;
  }, [last, questions.length, steps.length]);

  // The steps of the running turn. They go when it ends: its answer is what stays.
  useEffect(() => orchestrator.onStep((step) => setSteps((s) => [...s, step.replace(/card #(\d+)/g, (_, id) => cardRef(Number(id)))].slice(-4))), []);
  useEffect(() => {
    if (!working) setSteps([]);
  }, [working]);

  // Opened from a card: ready to type about it, once the card's dialog has given the focus back.
  useEffect(() => {
    if (chatCard === null) return;
    const timer = setTimeout(() => box.current?.focus(), 250);
    return () => clearTimeout(timer);
  }, [chatCard]);

  const sendText = async () => {
    if (!text.trim() || busy) return;
    if (await send(text, chatCard)) {
      setText("");
      setChatCard(null);
    }
  };

  return (
    <aside aria-label="Orchestrator" className="fixed bottom-2 right-2 top-[var(--titlebar)] z-40 flex w-96 max-w-[calc(100vw-1rem)] flex-col overflow-hidden rounded-xl border bg-background shadow-lg min-[1200px]:static min-[1200px]:shrink-0 min-[1200px]:shadow-card">
      <header className="flex items-center gap-2 border-b px-4 py-3">
        <h2 className="font-mono text-xs uppercase tracking-widest text-muted-foreground">Orchestrator</h2>
        <span aria-live="polite" className="flex items-center gap-1.5 text-xs text-muted-foreground">
          {working && <RunningDot />}
          {on || working || queued ? state : "Off"}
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
          <IconButton label="What is stuck?" variant="ghost" disabled={busy} onClick={() => void askStuck()}>
            <CircleHelp />
          </IconButton>
          <IconButton label="Orchestrator settings" variant="ghost" onClick={() => openSettings("orchestrator")}>
            <Settings />
          </IconButton>
        </span>
      </div>

      {reason && <p className={cn("border-b px-4 py-2 text-sm", paused ? "bg-status-info-muted" : "bg-status-danger-muted")}>{reason}</p>}

      <div ref={thread} className="min-h-0 flex-1 overflow-y-auto p-4">
        {messages.length === 0 && questions.length === 0 && (
          <p className="text-sm text-muted-foreground">
            Ask about the board or the code, or say what to add or start. It answers whether it is on or off. Turned on, it also plans, starts builds and sends failures back by itself.
          </p>
        )}
        <ol aria-label="Messages with the Orchestrator" className="flex flex-col gap-4 text-sm">
          {messages.map((m) => (
            <li key={m.id} className={cn("flex flex-col gap-1", m.from === "founder" && "items-end")}>
              <p className="font-mono text-xs uppercase tracking-widest text-muted-foreground">
                {m.from === "founder" ? "You" : "Orchestrator"}, {agoOf(m.at)}
              </p>
              {m.card != null && (
                <button type="button" onClick={() => openCard(m.card as number)} className="max-w-[85%] truncate text-xs text-muted-foreground underline underline-offset-4">
                  About {cardRef(m.card)} {title(m.card)}
                </button>
              )}
              <div className={cn("max-w-full", m.from === "founder" && "max-w-[85%] rounded-lg bg-muted px-3 py-2")}>
                <Markdown text={m.text} />
              </div>
              {m.kind === "instruction" && (
                <p className="flex items-center gap-1 text-xs text-muted-foreground">
                  Kept for every later turn
                  <Button size="sm" variant="ghost" className="h-6 px-2 text-xs" disabled={busy} onClick={() => dropInstruction(m.id)}>
                    Drop
                  </Button>
                </p>
              )}
            </li>
          ))}
          {questions.map((q) => (
            <li key={`q-${q.id}`} className="rounded-lg border border-status-warning-border bg-status-warning-muted p-3">
              <FounderQuestion question={q} title={title(q.card)} />
            </li>
          ))}
        </ol>
        {(working || queued) && (
          <div className="mt-4 flex items-start gap-2 text-sm text-muted-foreground">
            <ul aria-label="What it is doing" aria-live="polite" className="flex min-w-0 flex-1 flex-col gap-1">
              {(steps.length > 0 ? steps : [working ? "Starting" : "Waiting to answer"]).map((step, i, all) => (
                <li key={`${i}-${step}`} className={cn("flex items-center gap-2", i === all.length - 1 && "text-foreground")}>
                  {i === all.length - 1 ? <RunningDot /> : <span className="size-2 shrink-0" aria-hidden />}
                  <span className="min-w-0 truncate" title={step}>
                    {step}
                  </span>
                </li>
              ))}
            </ul>
            {working && (
              <Button size="sm" variant="outline" disabled={busy} onClick={stop}>
                <Square aria-hidden /> Stop
              </Button>
            )}
          </div>
        )}
      </div>

      <div className="flex flex-col gap-2 border-t p-3">
        {chatCard !== null && (
          <p className="flex items-center gap-1 text-xs text-muted-foreground">
            <span className="min-w-0 flex-1 truncate">
              About {cardRef(chatCard)} {title(chatCard)}
            </span>
            <IconButton dense label="Not about this card" onClick={() => setChatCard(null)}>
              <X />
            </IconButton>
          </p>
        )}
        <Composer
          ref={box}
          id="orchestrator-message"
          label="Message the Orchestrator"
          placeholder="Ask, or say what to add or start."
          value={text}
          onChange={setText}
          onSend={() => void sendText()}
          sendLabel="Send"
          busy={busy}
          hint={status && <ChatModel settings={status.settings} disabled={busy} choose={choose} />}
        />
      </div>
    </aside>
  );
}
