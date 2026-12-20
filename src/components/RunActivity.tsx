import { cardRef } from "@/lib/engine";
import { Hammer, X } from "lucide-react";
import { Button } from "@/components/ui/button";
import { IconButton } from "@/components/ui/icon-button";
import { Skeleton } from "@/components/ui/skeleton";
import { Missing } from "@/components/activity-bits";
import { StopRunButton } from "@/components/RunRecovery";
import { CardNumber } from "@/components/card-bits";
import { useActions } from "@/lib/actions";
import { spanOf, usd } from "@/lib/age";
import { phaseLabel, useBoard } from "@/lib/board";
import { navigate, openCard } from "@/lib/route";
import { useUi } from "@/lib/ui";
import { useActivity } from "@/lib/useActivity";
import { useCardPage } from "@/lib/useCardPage";
import type { Card, CardActivity, RunningCard, TimelineEntry } from "@/lib/engine";

const RUN_KINDS = new Set(["run_started", "run_progress", "run_ended", "run_cap_reached"]);

const clock = (at: number) => new Date(at * 1000).toLocaleTimeString(undefined, { hour: "2-digit", minute: "2-digit" });

function RunItem({ card, running, spent }: { card: Card; running: RunningCard | undefined; spent: CardActivity | undefined }) {
  const { page } = useCardPage(card.id, { pollMs: 4000 });
  const stage = useBoard().stage(card);
  const lines: TimelineEntry[] = page ? page.timeline.filter((e) => RUN_KINDS.has(e.kind.type)) : [];
  const shown = lines.slice(-4);
  const startedAt = running?.started_at ?? [...lines].reverse().find((e) => e.kind.type === "run_started")?.at ?? null;
  return (
    <li className="flex flex-col gap-2 rounded-lg border bg-card p-3 shadow-card">
      <div className="flex items-center gap-2">
        <CardNumber id={card.id} />
        <span className="font-mono text-xs uppercase tracking-widest text-muted-foreground">{phaseLabel(card)}</span>
        <span className="flex-1" />
        <span className="font-mono text-xs tabular-nums text-muted-foreground">
          {startedAt ? `Running ${spanOf(Date.now() / 1000 - startedAt)}` : <Missing name="Run time" why="The engine did not report when this run started." />}
        </span>
      </div>
      <Button variant="ghost" onClick={() => openCard(card.id)} className="h-auto justify-start p-0 text-left text-sm font-medium hover:bg-transparent hover:underline">
        <span className="line-clamp-2 whitespace-normal">{card.title}</span>
      </Button>
      {!page ? (
        <div className="flex flex-col gap-1.5" aria-hidden>
          <Skeleton className="h-3 w-full" />
          <Skeleton className="h-3 w-4/5" />
        </div>
      ) : shown.length === 0 ? (
        <p className="text-xs text-muted-foreground">Waiting for the first progress line.</p>
      ) : (
        <ol className="flex flex-col gap-1 border-l pl-3" aria-label={`Progress on ${cardRef(card.id)}`}>
          {shown.map((e, i) => (
            <li key={`${e.at}-${i}`} className="text-xs">
              <span className="mr-2 font-mono tabular-nums text-muted-foreground">{clock(e.at)}</span>
              <span className={i === shown.length - 1 ? "text-foreground" : "text-muted-foreground"}>{e.text}</span>
            </li>
          ))}
        </ol>
      )}
      <div className="flex items-center justify-between gap-2">
        <p className="font-mono text-xs tabular-nums text-muted-foreground">
          {spent ? `${usd(spent.cost_usd)} · ${spent.turns} turns on finished runs` : "No finished runs on this card yet"}
        </p>
        {stage === "building" && <StopRunButton cardId={card.id} />}
      </div>
    </li>
  );
}

/**
 * Run activity: the cards running now, each with the last lines of its run record and what its
 * finished runs cost, from the engine's activity figures. A build can be stopped here; the engine
 * has no per-run turn cap to show.
 */
export function RunActivity() {
  const { cards, kanban } = useBoard();
  const { toggleActivity } = useUi();
  const actions = useActions();
  const { data } = useActivity();
  const running = cards.filter((c) => c.status === "running");
  const ready = kanban?.columns.reduce((n, c) => n + c.waiting.length, 0) ?? 0;
  return (
    <aside aria-label="Run activity" className="fixed bottom-2 right-2 top-[var(--titlebar)] z-40 flex w-80 max-w-[calc(100vw-1rem)] flex-col overflow-hidden rounded-xl border bg-background shadow-lg min-[1200px]:static min-[1200px]:shrink-0 min-[1200px]:shadow-card">
      <header className="flex items-center gap-2 border-b px-4 py-3">
        <h2 className="font-mono text-xs uppercase tracking-widest text-muted-foreground">Run activity</h2>
        <span className="font-mono text-xs tabular-nums text-muted-foreground">{running.length}</span>
        <span className="flex-1" />
        <IconButton dense label="Close" shortcut="a" onClick={toggleActivity}>
          <X />
        </IconButton>
      </header>
      <div className="min-h-0 flex-1 overflow-y-auto p-3">
        {!kanban ? (
          <Skeleton className="h-28 w-full" />
        ) : running.length === 0 ? (
          <div className="flex flex-col items-start gap-3 p-1 text-sm text-muted-foreground">
            <p>Nothing is running.{ready > 0 ? ` ${ready} ${ready === 1 ? "card is" : "cards are"} waiting to build.` : ""}</p>
            {ready > 0 && (
              <Button size="sm" variant="outline" onClick={() => void actions.runBuilder()}>
                <Hammer /> Run builder
              </Button>
            )}
          </div>
        ) : (
          <ul className="flex flex-col gap-3">
            {running.map((c) => (
              <RunItem key={c.id} card={c} running={data?.running.find((r) => r.card === c.id)} spent={data?.cards.find((a) => a.card === c.id)} />
            ))}
          </ul>
        )}
      </div>
      <footer className="flex items-center gap-2 border-t px-4 py-2 font-mono text-xs tabular-nums text-muted-foreground">
        {data ? (
          <>
            <span>Finished today {usd(data.spend.today)}</span>
            <span aria-hidden>·</span>
            <span>Week {usd(data.spend.this_week)}</span>
          </>
        ) : (
          <Skeleton className="h-3 w-32" />
        )}
        <span className="flex-1" />
        <Button variant="link" size="sm" className="h-auto p-0 font-mono text-xs" onClick={() => navigate("activity")}>
          All activity
        </Button>
      </footer>
    </aside>
  );
}
