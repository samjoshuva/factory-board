import { useEffect, useState } from "react";
import { Card, Tray, TrayFooter, TrayHeader } from "@/components/ui/card";
import { SegmentedControl } from "@/components/ui/segmented";
import { Skeleton } from "@/components/ui/skeleton";
import { Missing, Stat } from "@/components/activity-bits";
import { spanOf, usd } from "@/lib/age";
import { useBoard } from "@/lib/board";
import { deliveryFigures, type DeliveryFigures as Figures } from "@/lib/engine";
import { STOP_LABEL } from "@/lib/stops";

type Range = "7" | "30" | "90" | "all";
const RANGES: { value: Range; label: string }[] = [
  { value: "7", label: "7 days" },
  { value: "30", label: "30 days" },
  { value: "90", label: "90 days" },
  { value: "all", label: "All" },
];
/** How many stop kinds are listed. */
const TOP = 5;

/** Cost, time and stops per delivered card, over a range you pick. */
export function DeliveryFigures() {
  const { version } = useBoard();
  const [range, setRange] = useState<Range>("30");
  const [data, setData] = useState<Figures | null>(null);
  const [error, setError] = useState<string | null>(null);

  useEffect(() => {
    let current = true;
    deliveryFigures(range === "all" ? null : Number(range)).then(
      (next) => {
        if (!current) return;
        setData(next);
        setError(null);
      },
      (e) => current && setError(e instanceof Error ? e.message : String(e)),
    );
    return () => {
      current = false;
    };
  }, [range, version]);

  const none = "No idea or ticket reached Done in this range, so there is no figure to show.";
  return (
    <Tray aria-label="Delivered cards">
      <TrayHeader>
        <h2>Delivered cards</h2>
        <SegmentedControl label="Range" value={range} onChange={setRange} options={RANGES} className="normal-case tracking-normal" />
      </TrayHeader>
      <Card>
        {error && !data ? (
          <p className="p-4 text-sm text-muted-foreground">Could not load these figures: {error}. Pick another range to try again.</p>
        ) : data === null ? (
          <Skeleton className="m-4 h-16" />
        ) : (
          <>
            <dl className="grid grid-cols-2 divide-x divide-y md:grid-cols-4 md:divide-y-0">
              <Stat name="Delivered" value={String(data.delivered)} why="" />
              <Stat
                name="Cost per delivered"
                value={data.cost_per_delivered_usd === null ? null : usd(data.cost_per_delivered_usd)}
                why={none}
                note={`Estimate: ${usd(data.cost_usd)} spent on all cards`}
              />
              <Stat
                name="Time to delivered"
                value={data.avg_secs_to_delivered === null ? null : spanOf(data.avg_secs_to_delivered)}
                why={none}
                note="Average, capture to Done"
              />
              <Stat
                name="Stops per delivered"
                value={data.stops_per_delivered === null ? null : data.stops_per_delivered.toFixed(1)}
                why="No card has been delivered in this range since stops began to be counted."
                note={`${data.stops} ${data.stops === 1 ? "stop" : "stops"} on all cards`}
              />
            </dl>
            {data.kinds.length > 0 && (
              <ul className="divide-y border-t" aria-label="Most frequent stops">
                {data.kinds.slice(0, TOP).map((k) => (
                  <li key={k.kind} className="flex items-baseline gap-3 px-4 py-2 text-sm">
                    <span className="min-w-0 flex-1 truncate">{STOP_LABEL[k.kind]}</span>
                    <span className="font-mono text-xs tabular-nums text-muted-foreground">
                      {k.count} {k.count === 1 ? "stop" : "stops"}, waited {spanOf(k.waited_secs)}
                    </span>
                  </li>
                ))}
              </ul>
            )}
          </>
        )}
      </Card>
      <TrayFooter>
        <span>Costs are estimates, not an invoice</span>
        <span>{data?.stops_since ? `Stops counted since ${new Date(data.stops_since * 1000).toLocaleDateString(undefined, { dateStyle: "medium" })}` : ""}</span>
      </TrayFooter>
    </Tray>
  );
}
