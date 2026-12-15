import { useEffect, useState } from "react";
import { ArrowLeft, Check, CircleDashed, X } from "lucide-react";
import { Button } from "@/components/ui/button";
import { Card, Tray, TrayHeader } from "@/components/ui/card";
import { Progress } from "@/components/ui/progress";
import { Skeleton } from "@/components/ui/skeleton";
import { CardNumber, ErrorState } from "@/components/card-bits";
import { SpecTickets } from "@/components/SpecTickets";
import { useBoard } from "@/lib/board";
import { engine, type Criterion, type SpecProgress } from "@/lib/engine";
import { navigate, openCard } from "@/lib/route";

/** One sentence on where the whole Spec is. */
const finishedOf = (p: SpecProgress) => p.order.filter((c) => c.stage === "landed" || c.stage === "done").length;

function stateOf(p: SpecProgress): string {
  if (!p.running) return p.shipped === p.total && p.total > 0 ? "Done." : "Not started. Starting it runs every Ticket in the order below, on one branch, with one review at the end.";
  if (p.paused) return `Paused with ${finishedOf(p)} of ${p.total} finished.`;
  const live = p.order.filter((c) => c.stage === "running").length;
  const you = p.order.filter((c) => c.stage === "needs_you" || c.stage === "failed").length;
  const bits = [`${finishedOf(p)} of ${p.total} finished`, live ? `${live} running` : null, you ? `${you} need${you === 1 ? "s" : ""} you` : null].filter(Boolean);
  return `${bits.join(", ")}.`;
}

const CRITERION: Record<Criterion["state"], { label: string; icon: typeof Check; text: string }> = {
  proved: { label: "Proved", icon: Check, text: "text-status-success-fg" },
  unproved: { label: "Not proved", icon: X, text: "text-status-danger-fg" },
  pending: { label: "Not judged yet", icon: CircleDashed, text: "text-muted-foreground" },
  not_applicable: { label: "Does not apply", icon: CircleDashed, text: "text-muted-foreground" },
};

/**
 * A Spec on a page of its own: its Tickets in the order they run with where each one is and what
 * holds it back, the buttons to start, pause and leave a Ticket out, and what the whole must do
 * with the result once it is judged.
 */
export function SpecPage({ id }: { id: number }) {
  const board = useBoard();
  const progress = board.specs?.find((s) => s.id === id);
  const [criteria, setCriteria] = useState<Criterion[] | null>(null);
  const [failed, setFailed] = useState<string | null>(null);
  const landed = progress?.landed.length ?? 0;
  const running = progress?.running;
  useEffect(() => {
    let live = true;
    engine.cardPage(id).then(
      (p) => live && setCriteria(p.criteria),
      (e) => live && setFailed(e instanceof Error ? e.message : String(e)),
    );
    return () => {
      live = false;
    };
  }, [id, landed, running]);

  const back = (
    <Button variant="ghost" size="sm" className="-ml-2 w-fit text-muted-foreground" onClick={() => navigate("specs")}>
      <ArrowLeft aria-hidden /> Specs
    </Button>
  );
  return (
    <div className="flex min-h-0 flex-1 flex-col">
      <header className="flex flex-col gap-1 border-b px-4 py-3 sm:px-6">
        {back}
        {progress ? (
          <div className="flex flex-wrap items-baseline gap-x-3 gap-y-1">
            <CardNumber id={progress.id} />
            <h1 className="min-w-0 text-xl font-semibold">{progress.title}</h1>
            <Button variant="link" size="sm" className="h-auto p-0 text-muted-foreground" onClick={() => openCard(progress.id)}>
              Open the card
            </Button>
          </div>
        ) : (
          <h1 className="text-xl font-semibold">Spec</h1>
        )}
      </header>
      <div className="min-h-0 flex-1 overflow-y-auto p-4 sm:p-6">
        <div className="mx-auto flex max-w-3xl flex-col gap-4">
          {board.error && !board.specs ? (
            <ErrorState message={board.error} onRetry={() => void board.refresh()} />
          ) : !board.specs ? (
            <Skeleton role="status" aria-label="Loading the Spec" className="h-64 w-full" />
          ) : !progress ? (
            <p className="text-sm text-muted-foreground">This Spec is not on the board. It may have been removed where it came from.</p>
          ) : (
            <>
              <div className="flex flex-col gap-2">
                <Progress value={finishedOf(progress)} max={Math.max(progress.total, 1)} aria-label={`${progress.title} progress`} />
                <p role="status" className="max-w-[65ch] text-sm text-muted-foreground">{stateOf(progress)}</p>
              </div>
              <Tray>
                <TrayHeader>
                  <h2>Tickets</h2>
                </TrayHeader>
                <Card className="px-4 py-3">
                  <SpecTickets spec={id} heading="sr-only" onOpenCard={openCard} />
                </Card>
              </Tray>
              <Tray>
                <TrayHeader>
                  <h2>What the whole must do</h2>
                  <span className="normal-case tracking-normal">Judged once every Ticket has landed</span>
                </TrayHeader>
                <Card className="px-4 py-3">
                  {failed && !criteria ? (
                    <p role="alert" className="text-sm text-status-danger-fg">{failed}</p>
                  ) : !criteria ? (
                    <Skeleton role="status" aria-label="Loading the criteria" className="h-10 w-full" />
                  ) : criteria.length === 0 ? (
                    <p className="text-sm text-muted-foreground">The parent has no criteria of its own, so the Tickets' own count is all that is checked.</p>
                  ) : (
                    <ol className="flex flex-col divide-y">
                      {criteria.map((c) => {
                        const meta = CRITERION[c.state];
                        const Icon = meta.icon;
                        return (
                          <li key={c.number} className="flex flex-col gap-0.5 py-2 first:pt-0 last:pb-0">
                            <div className="flex items-start gap-3 text-sm">
                              <span className="w-5 shrink-0 font-mono text-xs tabular-nums text-muted-foreground">{c.number}</span>
                              <span className="min-w-0 flex-1">{c.text}</span>
                              <span className={`inline-flex shrink-0 items-center gap-1.5 text-xs font-medium ${meta.text}`}>
                                <Icon className="size-3.5" aria-hidden /> {meta.label}
                              </span>
                            </div>
                            {c.evidence && <p className="break-all pl-8 text-xs text-muted-foreground">{c.evidence}</p>}
                          </li>
                        );
                      })}
                    </ol>
                  )}
                </Card>
              </Tray>
            </>
          )}
        </div>
      </div>
    </div>
  );
}
