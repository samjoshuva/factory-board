import { useState } from "react";
import { ChevronDown, ChevronRight } from "lucide-react";
import { Button } from "@/components/ui/button";
import { Card } from "@/components/ui/card";
import { IconButton } from "@/components/ui/icon-button";
import { Progress } from "@/components/ui/progress";
import { Skeleton } from "@/components/ui/skeleton";
import { Age, CardNumber, ErrorState, StatusDot } from "@/components/card-bits";
import { phaseLabel, useBoard } from "@/lib/board";
import { navigate, openCard } from "@/lib/route";
import type { SpecProgress } from "@/lib/engine";

function SpecRow({ spec }: { spec: SpecProgress }) {
  const [open, setOpen] = useState(false);
  const pct = spec.total ? Math.round((spec.shipped / spec.total) * 100) : 0;
  const done = spec.total > 0 && spec.shipped === spec.total;
  return (
    <li>
      <div className="flex flex-wrap items-center gap-x-3 gap-y-2 px-3 py-3">
        <IconButton dense label={open ? "Collapse" : "Expand"} accessibleName={`${open ? "Collapse" : "Expand"} ${spec.title}`} aria-expanded={open} onClick={() => setOpen(!open)}>
          {open ? <ChevronDown /> : <ChevronRight />}
        </IconButton>
        <CardNumber id={spec.id} className="w-9" />
        <Button variant="ghost" onClick={() => openCard(spec.id)} className="h-auto min-h-6 min-w-0 flex-1 basis-48 justify-start p-0 text-left text-sm font-medium hover:bg-transparent hover:underline">
          <span className="truncate">{spec.title}</span>
        </Button>
        <div className="flex w-full items-center gap-3 sm:w-72">
          <Progress value={spec.shipped} max={Math.max(spec.total, 1)} aria-label={`${spec.title} progress`} className="flex-1" />
          <span className="w-28 shrink-0 text-right font-mono text-xs tabular-nums text-muted-foreground">
            {spec.shipped} of {spec.total} shipped
          </span>
        </div>
        <span className="w-10 text-right font-mono text-xs tabular-nums text-muted-foreground">{done ? "Done" : `${pct}%`}</span>
      </div>
      {open &&
        (spec.children ? (
          <ul className="divide-y border-t bg-muted/50">
            {spec.children.map((c) => (
              <li key={c.id} className="flex items-center gap-3 py-2 pl-14 pr-3">
                <CardNumber id={c.id} className="w-9" />
                <Button variant="ghost" onClick={() => openCard(c.id)} className="h-auto min-h-6 min-w-0 flex-1 justify-start p-0 text-left text-sm font-normal hover:bg-transparent hover:underline">
                  <span className="truncate">{c.title}</span>
                </Button>
                <span className="w-20 text-xs text-muted-foreground">{phaseLabel(c)}</span>
                <StatusDot status={c.status} className="w-24" />
                <Age since={c.created_at} className="w-8 text-right" />
              </li>
            ))}
          </ul>
        ) : (
          <div className="flex flex-wrap items-center gap-3 border-t bg-muted/50 py-3 pl-14 pr-3 text-sm text-muted-foreground">
            The engine reports progress for this spec, not its ticket list.
            <Button variant="outline" size="sm" onClick={() => navigate("kanban")}>
              Find the tickets on the Kanban
            </Button>
          </div>
        ))}
    </li>
  );
}

/** Specs: each with shipped of total, expandable into its tickets. */
export function SpecsView() {
  const { specs, error, refresh } = useBoard();
  return (
    <div className="flex min-h-0 flex-1 flex-col">
      <header className="flex flex-wrap items-center gap-x-3 gap-y-2 border-b px-4 py-3 sm:px-6">
        <h1 className="text-xl font-semibold">Specs</h1>
        <span className="font-mono text-xs tabular-nums text-muted-foreground">{specs ? `${specs.length} ${specs.length === 1 ? "spec" : "specs"}` : ""}</span>
      </header>
      <div className="min-h-0 flex-1 overflow-y-auto p-4 sm:p-6">
        {error && !specs ? (
          <ErrorState message={error} onRetry={() => void refresh()} />
        ) : !specs ? (
          <div className="flex flex-col gap-2 rounded-lg border bg-card p-3" role="status" aria-label="Loading specs">
            {[0, 1, 2].map((i) => (
              <div key={i} className="flex items-center gap-3 py-2">
                <Skeleton className="size-7" />
                <Skeleton className="h-4 w-8" />
                <Skeleton className="h-4 flex-1" />
                <Skeleton className="h-2 w-56" />
              </div>
            ))}
            <span className="sr-only">Loading specs. They appear in a moment.</span>
          </div>
        ) : specs.length === 0 ? (
          <div className="mx-auto flex max-w-sm flex-col items-center gap-3 py-20 text-center">
            <p className="text-base font-medium">No spec has tickets yet. A spec appears when a card has sub-tickets.</p>
            <Button onClick={() => navigate("kanban")}>Open the Kanban</Button>
          </div>
        ) : (
          <Card className="mx-auto max-w-[1200px] overflow-hidden">
            <ul className="divide-y" aria-label="Specs">
              {specs.map((s) => (
                <SpecRow key={s.id} spec={s} />
              ))}
            </ul>
          </Card>
        )}
      </div>
    </div>
  );
}
