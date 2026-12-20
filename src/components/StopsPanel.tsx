import { Hand } from "lucide-react";
import { spanOf } from "@/lib/age";
import { STOP_LABEL } from "@/lib/stops";
import type { CardPage } from "@/lib/engine";

const when = (at: number) => new Date(at * 1000).toLocaleString(undefined, { dateStyle: "medium", timeStyle: "short" });

/** Each time this card waited on you, and for how long. Shown only when it has. */
export function StopsPanel({ page }: { page: CardPage }) {
  if (page.stops.length === 0) return null;
  const total = page.stops.reduce((n, s) => n + s.waited_secs, 0);
  return (
    <section aria-label="Stops" className="mb-5 flex flex-col gap-3 rounded-lg border bg-card p-4 shadow-card">
      <h3 className="flex items-center gap-2 font-mono text-xs uppercase tracking-widest text-muted-foreground">
        <Hand className="size-4" aria-hidden />
        Stops
      </h3>
      <ul className="flex flex-col divide-y rounded-md border">
        {page.stops.map((s, i) => (
          <li key={i} className="flex items-baseline gap-3 px-3 py-2 text-sm">
            <span className="min-w-0 flex-1">
              {STOP_LABEL[s.kind]}
              <span className="block text-xs text-muted-foreground">{when(s.started)}</span>
            </span>
            <span className="whitespace-nowrap font-mono text-xs tabular-nums text-muted-foreground">
              {s.open ? "waiting " : ""}
              {spanOf(s.waited_secs)}
            </span>
          </li>
        ))}
      </ul>
      <p className="text-xs text-muted-foreground">
        Waited on you {page.stops.length} {page.stops.length === 1 ? "time" : "times"}, {spanOf(total)} in all.
      </p>
    </section>
  );
}
