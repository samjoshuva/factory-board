import { useState } from "react";
import { Hand } from "lucide-react";
import { Age, CardNumber } from "@/components/card-bits";
import { Button } from "@/components/ui/button";
import { Popover, PopoverContent, PopoverTrigger } from "@/components/ui/popover";
import { useBoard } from "@/lib/board";
import { cardRef } from "@/lib/engine";
import { openCard } from "@/lib/route";

/** How many cards wait for you, in every Blueprint, and the way to open each one. */
export function NeedsYouList() {
  const { review } = useBoard();
  const [open, setOpen] = useState(false);
  const cards = review?.needs_you ?? [];
  if (cards.length === 0) {
    return (
      <span className="inline-flex items-center gap-1.5 rounded-full border px-2.5 py-0.5 font-mono text-xs tabular-nums text-muted-foreground">
        <Hand className="size-3" aria-hidden />0 need you
      </span>
    );
  }
  return (
    <Popover open={open} onOpenChange={setOpen}>
      <PopoverTrigger asChild>
        <Button
          variant="outline"
          size="sm"
          className="h-6 gap-1.5 rounded-full border-status-warning-border bg-status-warning-muted px-2.5 font-mono text-xs font-normal tabular-nums text-status-warning-fg"
        >
          <Hand className="!size-3" aria-hidden />
          {cards.length} {cards.length === 1 ? "needs" : "need"} you
        </Button>
      </PopoverTrigger>
      <PopoverContent align="end" aria-label="Cards that need you" className="w-96 max-w-[calc(100vw-2rem)] p-1">
        <ul className="max-h-80 overflow-y-auto">
          {cards.map((c) => (
            <li key={c.id}>
              <Button
                variant="ghost"
                aria-label={`Open ${cardRef(c.id)}: ${c.title}`}
                className="h-auto w-full justify-start gap-2 px-2 py-1.5 text-left font-normal"
                onClick={() => {
                  setOpen(false);
                  openCard(c.id);
                }}
              >
                <CardNumber id={c.id} className="min-w-9 shrink-0" />
                <span className="min-w-0 flex-1">
                  <span className="block truncate">{c.title}</span>
                  {review?.why?.[c.id] ? <span className="block whitespace-normal text-xs text-muted-foreground">{review.why[c.id]}</span> : null}
                </span>
                <Age since={review?.since[c.id] ?? c.created_at} />
              </Button>
            </li>
          ))}
        </ul>
      </PopoverContent>
    </Popover>
  );
}
