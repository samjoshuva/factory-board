import { useEffect, useMemo, useState } from "react";
import { Hand } from "lucide-react";
import { Button } from "@/components/ui/button";
import { Skeleton } from "@/components/ui/skeleton";
import { Tray, TrayHeader } from "@/components/ui/card";
import { CardNumber, ErrorState, StatusDot } from "@/components/card-bits";
import { RetroPanel, RunRetroButton } from "@/components/RetroPanel";
import { useBoard } from "@/lib/board";
import { openCard } from "@/lib/route";
import { useActions } from "@/lib/actions";
import { useCardPage } from "@/lib/useCardPage";
import { cn } from "@/lib/utils";

const day = (at: number) => new Date(at * 1000).toLocaleDateString(undefined, { dateStyle: "medium" });

/** The Retro as a full page: the latest report, and the history of every earlier one. */
export function RetroView() {
  const { cards, kanban, error, refresh } = useBoard();
  const actions = useActions();
  const retros = useMemo(() => cards.filter((c) => c.kind === "retro").sort((a, b) => b.id - a.id), [cards]);
  const [picked, setPicked] = useState<number | null>(null);
  const selected = picked !== null && retros.some((r) => r.id === picked) ? picked : (retros[0]?.id ?? null);
  const { page } = useCardPage(selected, { pollMs: 4000 });
  useEffect(() => {
    if (picked !== null && !retros.some((r) => r.id === picked)) setPicked(null);
  }, [retros, picked]);

  return (
    <div className="flex min-h-0 flex-1 flex-col">
      <header className="flex flex-wrap items-center gap-x-3 gap-y-2 border-b px-4 py-3 sm:px-6">
        <h1 className="text-xl font-semibold">Retro</h1>
        <span className="font-mono text-xs tabular-nums text-muted-foreground">{kanban ? `${retros.length} ${retros.length === 1 ? "report" : "reports"}` : ""}</span>
        <span className="flex-1" />
        <RunRetroButton variant="outline" />
      </header>
      <div className="min-h-0 flex-1 overflow-y-auto p-4 sm:p-6">
        {error && !kanban ? (
          <ErrorState message={error} onRetry={() => void refresh()} />
        ) : !kanban ? (
          <div className="flex flex-col gap-4" role="status" aria-label="Loading the retro">
            <Skeleton className="h-6 w-2/3" />
            <Skeleton className="h-20 w-full" />
            <Skeleton className="h-40 w-full" />
            <span className="sr-only">Loading the retro. It appears in a moment.</span>
          </div>
        ) : retros.length === 0 ? (
          <div className="mx-auto flex max-w-sm flex-col items-center gap-3 py-20 text-center">
            <p className="text-base font-medium">No Retro yet. One runs every two weeks, or run it now.</p>
            <Button onClick={() => void actions.runRetro()}>Run retro now</Button>
          </div>
        ) : (
          <div className="mx-auto flex max-w-[1200px] flex-col gap-6 lg:flex-row">
            <Tray className="shrink-0 lg:w-64 lg:self-start">
              <TrayHeader>
                <span>History</span>
                <span>{retros.length}</span>
              </TrayHeader>
              <ul className="flex flex-col gap-1 rounded-lg border bg-card p-1 max-lg:flex-row max-lg:flex-wrap" aria-label="Retro history">
                {retros.map((r) => (
                  <li key={r.id} className="max-lg:min-w-52 max-lg:flex-1">
                    <Button
                      variant={r.id === selected ? "secondary" : "ghost"}
                      aria-current={r.id === selected ? "true" : undefined}
                      onClick={() => setPicked(r.id)}
                      className={cn("h-auto w-full flex-col items-start gap-1 px-2 py-2 text-left font-normal", r.id === selected && "bg-accent")}
                    >
                      <span className="flex w-full items-center gap-2">
                        <CardNumber id={r.id} />
                        <span className="min-w-0 flex-1 truncate text-sm font-medium">{r.title.replace(/^Retro:\s*/, "")}</span>
                      </span>
                      <span className="flex items-center gap-2">
                        {r.status === "needs_you" && <Hand className="!size-3 text-status-warning-fg" aria-hidden />}
                        <StatusDot status={r.status} />
                        <span className="text-xs text-muted-foreground">{r.phase === "shipped" ? "Done" : "Open"}</span>
                      </span>
                    </Button>
                  </li>
                ))}
              </ul>
            </Tray>
            <section aria-label="Retro report" className="min-w-0 flex-1">
              {!page ? (
                <div className="flex flex-col gap-3" role="status" aria-label="Loading the report">
                  <Skeleton className="h-5 w-1/2" />
                  <Skeleton className="h-16 w-full" />
                  <Skeleton className="h-32 w-full" />
                </div>
              ) : (
                <>
                  <div className="mb-3 flex flex-wrap items-center gap-3">
                    <h2 className="text-lg font-semibold">{page.card.title}</h2>
                    {page.retro && <span className="font-mono text-xs text-muted-foreground">{day(page.retro.at)}</span>}
                    <Button variant="ghost" size="sm" onClick={() => openCard(page.card.id)}>
                      Open card and timeline
                    </Button>
                  </div>
                  <RetroPanel page={page} onOpenCard={openCard} />
                </>
              )}
            </section>
          </div>
        )}
      </div>
    </div>
  );
}
