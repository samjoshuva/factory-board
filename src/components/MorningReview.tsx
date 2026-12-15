import { cardRef } from "@/lib/engine";
import { BuildAsWritten } from "@/components/BuildAsWritten";
import { Fragment, useEffect, useMemo, useState } from "react";
import { Hammer } from "lucide-react";
import { Button } from "@/components/ui/button";
import { Card, Tray, TrayFooter, TrayHeader } from "@/components/ui/card";
import { IconButton } from "@/components/ui/icon-button";
import { Skeleton } from "@/components/ui/skeleton";
import { Activity } from "lucide-react";
import { OrchestratorPanel } from "@/components/OrchestratorPanel";
import { QuestionsBand } from "@/components/QuestionsPanel";
import { ErrorState, RunningDot } from "@/components/card-bits";
import { ReviewRow, type BandKey } from "@/components/ReviewRow";
import { ImportHint } from "@/components/SyncRow";
import { ProjectNotReadyRow } from "@/components/ReadinessPanel";
import { navigate } from "@/lib/route";
import { useReadiness } from "@/lib/useReadiness";
import { GettingStarted, useGettingStarted } from "@/components/GettingStarted";
import { useActions } from "@/lib/actions";
import { ageOf } from "@/lib/age";
import { useBoard } from "@/lib/board";
import { focusCapture, useQueue, useUi } from "@/lib/ui";
import { repoForRun, useRepoFolder } from "@/lib/repoFolder";
import { useSetup } from "@/lib/useSetup";
import { needsSetup, SetupSteps } from "@/components/SetupSteps";
import { cn } from "@/lib/utils";
import type { Card as CardData } from "@/lib/engine";

interface Band {
  key: BandKey;
  label: string;
  empty: string;
  /** Summary clause, e.g. "need you". */
  clause: (n: number) => string;
  dot: string;
  footer?: (cards: CardData[], since: Record<number, number>) => string;
}

const oldest = (cards: CardData[], since: Record<number, number>) => {
  const times = cards.map((c) => since[c.id] ?? c.created_at);
  return times.length > 0 ? ageOf(Math.min(...times)).label : "";
};

const BANDS: Band[] = [
  { key: "needs_you", label: "Needs you", empty: "Nothing is waiting on you.", clause: (n) => `${n} ${n === 1 ? "needs" : "need"} you`, dot: "bg-status-warning", footer: (c, since) => `Oldest waiting ${oldest(c, since)}` },
  { key: "failed", label: "Failed", empty: "Nothing has failed.", clause: (n) => `${n} failed`, dot: "bg-status-danger", footer: (c, since) => `Oldest ${oldest(c, since)}` },
  { key: "inbox_ideas", label: "Inbox ideas", empty: "No ideas in the inbox.", clause: (n) => `${n} ${n === 1 ? "idea" : "ideas"}`, dot: "bg-muted-foreground", footer: (c, since) => `Oldest ${oldest(c, since)}` },
  { key: "ready", label: "Ready", empty: "Nothing is ready to build.", clause: (n) => `${n} ready`, dot: "bg-muted-foreground", footer: () => "Top card builds first. Drag rows or use the arrows" },
  { key: "in_review", label: "In review", empty: "Nothing is waiting for review.", clause: (n) => `${n} in review`, dot: "bg-muted-foreground", footer: (c, since) => `Oldest ${oldest(c, since)}` },
  { key: "running", label: "Running", empty: "Nothing is running.", clause: (n) => `${n} running`, dot: "bg-status-info", footer: () => "Live progress is in Run activity" },
];

function BandSkeleton({ rows }: { rows: number }) {
  return (
    <div className="rounded-xl border bg-muted p-1" aria-hidden>
      <div className="flex items-center justify-between px-3 py-2">
        <Skeleton className="h-3 w-24" />
        <Skeleton className="h-3 w-4" />
      </div>
      <div className="divide-y rounded-lg border bg-card">
        {Array.from({ length: rows }, (_, i) => (
          <div key={i} className="flex items-center gap-3 px-3 py-3">
            <Skeleton className="h-3 w-8" />
            <Skeleton className="h-5 w-16 rounded-full" />
            <Skeleton className="h-4 flex-1" />
            <Skeleton className="h-3 w-20" />
            <Skeleton className="h-8 w-28" />
          </div>
        ))}
      </div>
    </div>
  );
}

/** The morning briefing: a ranked list of bands, each row with its decision inline. */
export function MorningReview() {
  const { review, kanban, error, refresh, reorderReady, cardById } = useBoard();
  const actions = useActions();
  const { toggleActivity, activityOpen, setFocusedId } = useUi();
  useRepoFolder();
  const folder = repoForRun();
  const setup = useSetup(folder);
  const readiness = useReadiness(folder);
  const held = readiness.data?.waiting;
  // The board moved (a Card started, a try ended): who waits may have changed.
  const reloadReadiness = readiness.reload;
  const waiting = useMemo(() => new Map((held ?? []).map((w) => [w.card, w.waits])), [held]);
  useEffect(() => {
    void reloadReadiness();
  }, [review, reloadReadiness]);
  const [dragId, setDragId] = useState<number | null>(null);
  const [overIndex, setOverIndex] = useState<number | null>(null);

  const ids = useMemo(() => (review ? BANDS.flatMap((b) => review[b.key].map((c) => c.id)) : []), [review]);
  useQueue(ids);

  const total = kanban?.columns.reduce((n, c) => n + c.cards.length, 0) ?? null;
  const firstVisit = review !== null && total === 0;
  const settingUp = firstVisit && needsSetup(folder, setup);
  const starting = useGettingStarted(firstVisit) && !settingUp && !!folder && review !== null;
  const counts = review ? BANDS.map((b) => ({ band: b, n: review[b.key].length })).filter((x) => x.n > 0) : [];

  const jump = (band: Band) => {
    document.getElementById(`band-${band.key}`)?.scrollIntoView({ block: "start" });
    const first = review?.[band.key][0];
    if (first) setFocusedId(first.id);
  };

  return (
    <div className="flex min-h-0 flex-1 flex-col">
      <header className="flex flex-wrap items-center gap-x-4 gap-y-2 border-b px-4 py-3 sm:px-6">
        <h1 className="text-xl font-semibold">{settingUp ? "Set up" : "Morning review"}</h1>
        <div aria-live="polite" className="min-w-0 flex-1 basis-48 text-sm text-muted-foreground">
          {review === null ? (
            error ? "The board did not load." : <Skeleton className="h-4 w-48 max-w-full" />
          ) : counts.length === 0 ? (
            firstVisit ? (settingUp ? "Three steps. Nothing is written until the last one." : "The board is empty.") : (review.questions ?? []).length > 0 ? "A question is waiting for you." : "All clear. Nothing needs you."
          ) : (
            counts.map(({ band, n }, i) => (
              <Fragment key={band.key}>
              <span className="whitespace-nowrap">
                <Button
                  variant="link"
                  onClick={() => jump(band)}
                  className="h-auto min-h-6 gap-1.5 p-0 align-baseline text-sm font-normal text-foreground underline decoration-border underline-offset-4 hover:decoration-foreground"
                >
                  {band.key === "running" ? <RunningDot /> : <span className={cn("size-2 rounded-full", band.dot)} aria-hidden />}
                  {band.clause(n)}
                </Button>
                {i < counts.length - 1 ? "," : "."}
              </span>{" "}
              </Fragment>
            ))
          )}
        </div>
        {/* Before the project works there is nowhere for work to go. */}
        {!settingUp && (
          <>
            <IconButton label={activityOpen ? "Hide run activity" : "Show run activity"} shortcut="a" variant={activityOpen ? "secondary" : "ghost"} aria-pressed={activityOpen} onClick={toggleActivity}>
              <Activity />
            </IconButton>
          </>
        )}
      </header>

      {settingUp ? (
        <SetupSteps folder={folder} setup={setup} />
      ) : (
      <div className="min-h-0 flex-1 overflow-y-auto p-4 sm:p-6">
        {error && !review ? (
          <ErrorState message={error} onRetry={() => void refresh()} />
        ) : review === null ? (
          <div className="flex flex-col gap-4" role="status" aria-label="Loading the review">
            <BandSkeleton rows={3} />
            <BandSkeleton rows={2} />
            <span className="sr-only">Loading the board. It appears in a moment.</span>
          </div>
        ) : firstVisit ? (
          starting ? (
            <div className="mx-auto flex max-w-3xl flex-col gap-4">
              <GettingStarted folder={folder} hasWork={false} />
              <ImportHint />
            </div>
          ) : (
            <div className="mx-auto flex max-w-sm flex-col items-center gap-4 py-20 text-center">
              <p className="text-base font-medium">Nothing on the board yet. Start with one idea.</p>
              <ImportHint />
              <Button onClick={focusCapture}>Add your first piece of work</Button>
            </div>
          )
        ) : (
          <div className="@container mx-auto flex max-w-[1400px] flex-col gap-4">
            {starting && <GettingStarted folder={folder} hasWork />}
            <div className="grid grid-cols-1 items-start gap-4 @5xl:grid-cols-[minmax(0,1fr)_22rem]">
            <div className="flex min-w-0 flex-col gap-4 @5xl:order-1">
            <ProjectNotReadyRow onOpen={() => navigate("workflows")} />
            <QuestionsBand questions={review.questions ?? []} title={(id) => cardById(id)?.title ?? `Card ${cardRef(id)}`} />
            {BANDS.map((band) => {
              const cards = review[band.key];
              if (cards.length === 0) {
                return (
                  <div key={band.key} id={`band-${band.key}`} className="flex items-center gap-3 px-3 text-sm text-muted-foreground">
                    <h2 className="w-24 font-mono text-xs uppercase tracking-widest">{band.label}</h2>
                    <span>{band.empty}</span>
                    {band.key === "ready" && <BuildAsWritten />}
                  </div>
                );
              }
              const isReady = band.key === "ready";
              return (
                <Tray key={band.key} id={`band-${band.key}`} className="scroll-mt-4">
                  <TrayHeader>
                    <h2>{band.label}</h2>
                    <span className="flex items-center gap-3">
                      {isReady && <BuildAsWritten />}
                      {isReady && (
                        <Button size="sm" variant="outline" className="h-7 font-sans normal-case tracking-normal" onClick={() => void actions.runBuilder()}>
                          <Hammer /> Run builder
                        </Button>
                      )}
                      {cards.length}
                    </span>
                  </TrayHeader>
                  <Card className="overflow-hidden">
                    <ul className="divide-y" aria-label={band.label}>
                      {cards.map((c, i) => (
                        <ReviewRow
                          key={c.id}
                          card={c}
                          since={review.since[c.id]}
                          band={band.key}
                          waits={waiting.get(c.id)}
                          ready={
                            isReady
                              ? {
                                  index: i,
                                  count: cards.length,
                                  onMove: (d) => void reorderReady(c.id, d === "up" ? i - 1 : i + 1),
                                  dropping: dragId !== null && dragId !== c.id && overIndex === i,
                                  drag: {
                                    draggable: true,
                                    onDragStart: (e) => {
                                      e.dataTransfer.setData("text/plain", String(c.id));
                                      e.dataTransfer.effectAllowed = "move";
                                      setDragId(c.id);
                                    },
                                    onDragOver: (e) => {
                                      if (dragId === null) return;
                                      e.preventDefault();
                                      setOverIndex(i);
                                    },
                                    onDragEnd: () => {
                                      setDragId(null);
                                      setOverIndex(null);
                                    },
                                    onDrop: (e) => {
                                      e.preventDefault();
                                      const id = dragId;
                                      setDragId(null);
                                      setOverIndex(null);
                                      if (id !== null && id !== c.id) void reorderReady(id, i);
                                    },
                                  },
                                }
                              : undefined
                          }
                        />
                      ))}
                    </ul>
                  </Card>
                  {band.footer && <TrayFooter>{band.footer(cards, review.since)}</TrayFooter>}
                </Tray>
              );
            })}
            </div>
            <aside className="order-first @5xl:sticky @5xl:top-0 @5xl:order-2">
              <OrchestratorPanel />
            </aside>
            </div>
          </div>
        )}
      </div>
      )}
    </div>
  );
}
