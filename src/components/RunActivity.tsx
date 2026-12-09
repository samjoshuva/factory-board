import { Hammer, X } from "lucide-react";
import { Button } from "@/components/ui/button";
import { IconButton } from "@/components/ui/icon-button";
import { Skeleton } from "@/components/ui/skeleton";
import { CardNumber } from "@/components/card-bits";
import { useActions } from "@/lib/actions";
import { PHASE_LABEL, useBoard } from "@/lib/board";
import { openCard } from "@/lib/route";
import { useUi } from "@/lib/ui";
import { useCardPage } from "@/lib/useCardPage";
import type { Card, TimelineEntry } from "@/lib/engine";

const RUN_KINDS = new Set(["run_started", "run_progress", "run_ended", "run_cap_reached"]);

const clock = (at: number) => new Date(at * 1000).toLocaleTimeString(undefined, { hour: "2-digit", minute: "2-digit" });

function since(at: number) {
  const m = Math.max(0, Math.floor((Date.now() / 1000 - at) / 60));
  return m < 60 ? `${m}m` : `${Math.floor(m / 60)}h ${m % 60}m`;
}

function RunItem({ card }: { card: Card }) {
  const { page } = useCardPage(card.id, { pollMs: 4000 });
  const lines: TimelineEntry[] = page ? page.timeline.filter((e) => RUN_KINDS.has(e.kind.type)) : [];
  const started = [...lines].reverse().find((e) => e.kind.type === "run_started");
  const shown = lines.slice(-4);
  return (
    <li className="flex flex-col gap-2 rounded-lg border bg-card p-3 shadow-card">
      <div className="flex items-center gap-2">
        <CardNumber id={card.id} />
        <span className="font-mono text-xs uppercase tracking-widest text-muted-foreground">{PHASE_LABEL[card.phase]}</span>
        <span className="flex-1" />
        {started && <span className="font-mono text-xs tabular-nums text-muted-foreground">Running {since(started.at)}</span>}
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
        <ol className="flex flex-col gap-1 border-l pl-3" aria-label={`Progress on #${card.id}`}>
          {shown.map((e, i) => (
            <li key={`${e.at}-${i}`} className="text-xs">
              <span className="mr-2 font-mono tabular-nums text-muted-foreground">{clock(e.at)}</span>
              <span className={i === shown.length - 1 ? "text-foreground" : "text-muted-foreground"}>{e.text}</span>
            </li>
          ))}
        </ol>
      )}
      <p className="font-mono text-xs tabular-nums text-muted-foreground">{lines.length} run {lines.length === 1 ? "line" : "lines"}</p>
    </li>
  );
}

/**
 * Run activity: the cards running now, each with the last lines of its run record. The engine
 * reports no spend, turn count or cap, so none are shown, and it has no stop command, so there
 * is no Stop button.
 */
export function RunActivity() {
  const { cards, kanban } = useBoard();
  const { toggleActivity } = useUi();
  const actions = useActions();
  const running = cards.filter((c) => c.status === "running");
  const ready = kanban?.columns.find((c) => c.phase === "ready")?.cards.length ?? 0;
  return (
    <aside aria-label="Run activity" className="hidden w-80 shrink-0 flex-col overflow-hidden rounded-xl border bg-background shadow-card md:flex">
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
            <p>Nothing is running.{ready > 0 ? ` ${ready} ${ready === 1 ? "card is" : "cards are"} Ready to build.` : ""}</p>
            {ready > 0 && (
              <Button size="sm" variant="outline" onClick={() => void actions.runBuilder()}>
                <Hammer /> Run builder
              </Button>
            )}
          </div>
        ) : (
          <ul className="flex flex-col gap-3">
            {running.map((c) => (
              <RunItem key={c.id} card={c} />
            ))}
          </ul>
        )}
      </div>
      <footer className="border-t px-4 py-2 font-mono text-xs text-muted-foreground">Spend, turns and caps are not reported yet</footer>
    </aside>
  );
}
