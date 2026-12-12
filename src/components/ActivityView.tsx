import { cardRef } from "@/lib/engine";
import { Card, Tray, TrayFooter, TrayHeader } from "@/components/ui/card";
import { Button } from "@/components/ui/button";
import { Skeleton } from "@/components/ui/skeleton";
import { Table, TableBody, TableCell, TableHead, TableHeader, TableRow } from "@/components/ui/table";
import { Tooltip, TooltipContent, TooltipTrigger } from "@/components/ui/tooltip";
import { CardNumber, ErrorState, StatusDot } from "@/components/card-bits";
import { agoOf, spanOf, usd } from "@/lib/age";
import { openCard } from "@/lib/route";
import { useActivity } from "@/lib/useActivity";
import { cn } from "@/lib/utils";
import type { Activity, CardActivity } from "@/lib/engine";

const label = "font-mono text-xs uppercase tracking-widest text-muted-foreground";

/** A figure the engine could not give: an em dash that says why, reachable by keyboard. */
export function Missing({ why, name }: { why: string; name: string }) {
  return (
    <Tooltip>
      <TooltipTrigger asChild>
        <span tabIndex={0} role="img" aria-label={`${name}: no figure yet. ${why}`} className="cursor-help rounded-sm focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring">
          {"—"}
        </span>
      </TooltipTrigger>
      <TooltipContent className="max-w-64 whitespace-normal">{why}</TooltipContent>
    </Tooltip>
  );
}

function Stat({ name, value, why, note }: { name: string; value: string | null; why: string; note?: string }) {
  return (
    <div className="flex min-w-0 flex-col gap-1 p-4">
      <dt className={label}>{name}</dt>
      <dd className="text-2xl font-semibold tabular-nums">{value ?? <Missing name={name} why={why} />}</dd>
      {note && <p className="text-xs text-muted-foreground">{note}</p>}
    </div>
  );
}

function Figures({ data }: { data: Activity }) {
  const pass = data.check_pass_rate;
  return (
    <Tray aria-label="Spend and quality">
      <TrayHeader>
        <h2>Spend and quality</h2>
        <span>US dollars</span>
      </TrayHeader>
      <Card>
        <dl className="grid grid-cols-2 divide-x divide-y md:grid-cols-5 md:divide-y-0">
          <Stat name="Spend today" value={usd(data.spend.today)} why="" />
          <Stat name="This week" value={usd(data.spend.this_week)} why="" note="Last 7 days" />
          <Stat name="Total" value={usd(data.spend.total)} why="" />
          <Stat
            name="Check pass rate"
            value={pass === null ? null : `${Math.round(pass * 100)}%`}
            why="No Proving run has passed or failed a Check yet, so there is no rate to show."
            note={data.checks_run > 0 ? `${data.checks_passed} of ${data.checks_run} Checks passed` : undefined}
          />
          <Stat
            name="Inbox to Done"
            value={data.avg_inbox_to_shipped_secs === null ? null : spanOf(data.avg_inbox_to_shipped_secs)}
            why="No idea or ticket is Done yet, so there is no average to show."
            note="Average, capture to Done"
          />
        </dl>
      </Card>
      <TrayFooter>Spend counts finished build and planning runs</TrayFooter>
    </Tray>
  );
}

const dayLabel = (day: string) => new Date(`${day}T00:00:00Z`).toLocaleDateString(undefined, { month: "short", day: "numeric", timeZone: "UTC" });

function RunsChart({ data }: { data: Activity }) {
  const days = data.runs_per_day;
  const max = Math.max(1, ...days.map((d) => d.agent_runs + d.proving_runs));
  const total = days.reduce((n, d) => n + d.agent_runs + d.proving_runs, 0);
  return (
    <Tray aria-label="Runs per day">
      <TrayHeader>
        <h2>Runs per day</h2>
        <span className="flex items-center gap-4 normal-case tracking-normal">
          <span className="flex items-center gap-1.5">
            <span className="size-2.5 rounded-sm bg-primary" aria-hidden />
            Agent runs
          </span>
          <span className="flex items-center gap-1.5">
            <span className="size-2.5 rounded-sm bg-status-info" aria-hidden />
            Proving runs
          </span>
        </span>
      </TrayHeader>
      <Card className="p-4">
        {total === 0 ? (
          <p className="py-8 text-center text-sm text-muted-foreground">
            No runs in the last 14 days. Run the builder from Morning review, or turn on the Orchestrator; each run is counted here.
          </p>
        ) : (
          <>
            <div className="flex items-stretch gap-2">
              <div className="flex w-6 shrink-0 flex-col justify-between pb-6 text-right font-mono text-xs tabular-nums text-muted-foreground" aria-hidden>
                <span>{max}</span>
                <span>0</span>
              </div>
              <ol className="grid h-44 min-w-0 flex-1 grid-cols-[repeat(14,minmax(0,1fr))] gap-1 border-b" aria-label="Runs per day, last 14 days">
                {days.map((d) => {
                  const n = d.agent_runs + d.proving_runs;
                  const text = `${dayLabel(d.day)}: ${d.agent_runs} agent ${d.agent_runs === 1 ? "run" : "runs"}, ${d.proving_runs} Proving ${d.proving_runs === 1 ? "run" : "runs"}`;
                  return (
                    <li key={d.day} className="flex min-w-0 flex-col">
                      <Tooltip>
                        <TooltipTrigger asChild>
                          <div tabIndex={0} role="img" aria-label={text} className="flex min-h-0 flex-1 flex-col items-center justify-end gap-1 rounded-sm focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring">
                            <span className={cn("font-mono text-xs tabular-nums", n === 0 ? "text-muted-foreground" : "text-foreground")}>{n}</span>
                            <div className="flex w-full max-w-8 flex-col-reverse justify-start gap-px" style={{ height: `${(n / max) * 78}%` }}>
                              {d.agent_runs > 0 && <span className="min-h-1 rounded-t-sm bg-primary" style={{ flexGrow: d.agent_runs }} />}
                              {d.proving_runs > 0 && <span className="min-h-1 rounded-t-sm bg-status-info" style={{ flexGrow: d.proving_runs }} />}
                            </div>
                          </div>
                        </TooltipTrigger>
                        <TooltipContent>{text}</TooltipContent>
                      </Tooltip>
                      <span className="h-6 pt-1.5 text-center font-mono text-xs tabular-nums text-muted-foreground">{new Date(`${d.day}T00:00:00Z`).getUTCDate()}</span>
                    </li>
                  );
                })}
              </ol>
            </div>
          </>
        )}
      </Card>
      <TrayFooter>
        <span>{total} {total === 1 ? "run" : "runs"} in 14 days</span>
        <span>{days.length > 0 ? `${dayLabel(days[0].day)} to ${dayLabel(days[days.length - 1].day)}, your time` : ""}</span>
      </TrayFooter>
    </Tray>
  );
}

const inPhase = (c: CardActivity) => [...c.phase_secs].reverse().find((p) => p.phase === c.phase)?.secs ?? null;

function SpendTable({ cards }: { cards: CardActivity[] }) {
  const rows = [...cards].sort((a, b) => b.cost_usd - a.cost_usd);
  const total = rows.reduce((n, c) => n + c.cost_usd, 0);
  return (
    <Tray aria-label="Spend by card">
      <TrayHeader>
        <h2>Spend by card</h2>
        <span>{rows.length}</span>
      </TrayHeader>
      {rows.length === 0 ? (
        <Card className="p-4 text-sm text-muted-foreground">No card has finished a run yet. Spend per card shows here once a build or plan finishes.</Card>
      ) : (
        <>
          <Card className="hidden overflow-hidden md:block">
            <Table className="[&_td]:py-2 [&_th]:h-9">
              <TableHeader>
                <TableRow className="hover:bg-transparent">
                  <TableHead className="w-16">Card</TableHead>
                  <TableHead>Title</TableHead>
                  <TableHead>Phase</TableHead>
                  <TableHead className="text-right">Runs</TableHead>
                  <TableHead className="text-right">Proving</TableHead>
                  <TableHead className="text-right">Turns</TableHead>
                  <TableHead className="text-right">Spend</TableHead>
                  <TableHead className="whitespace-nowrap text-right">In phase</TableHead>
                </TableRow>
              </TableHeader>
              <TableBody>
                {rows.map((c) => {
                  const secs = inPhase(c);
                  return (
                    <TableRow key={c.card}>
                      <TableCell>
                        <CardNumber id={c.card} />
                      </TableCell>
                      <TableCell className="max-w-0 w-full min-w-48">
                        <Button variant="link" onClick={() => openCard(c.card)} className="h-auto min-h-6 max-w-full justify-start p-0 text-left text-sm font-medium text-foreground">
                          <span className="truncate">{c.title}</span>
                        </Button>
                      </TableCell>
                      <TableCell className="whitespace-nowrap text-muted-foreground">{c.phase}</TableCell>
                      <TableCell className="text-right tabular-nums">{c.agent_runs}</TableCell>
                      <TableCell className="text-right tabular-nums">{c.proving_runs}</TableCell>
                      <TableCell className="text-right tabular-nums">{c.turns}</TableCell>
                      <TableCell className="text-right font-medium tabular-nums">{usd(c.cost_usd)}</TableCell>
                      <TableCell className="whitespace-nowrap text-right tabular-nums text-muted-foreground">
                        {secs === null ? <Missing name="Time in phase" why="The board has no record of when this card entered its phase." /> : spanOf(secs)}
                      </TableCell>
                    </TableRow>
                  );
                })}
              </TableBody>
            </Table>
          </Card>
          <ul className="flex flex-col gap-2 md:hidden" aria-label="Spend by card">
            {rows.map((c) => {
              const secs = inPhase(c);
              return (
                <li key={c.card} className="flex flex-col gap-1 rounded-lg border bg-card p-3 shadow-card">
                  <span className="flex items-baseline gap-2">
                    <CardNumber id={c.card} />
                    <Button variant="link" onClick={() => openCard(c.card)} className="h-auto min-h-6 min-w-0 justify-start p-0 text-left text-sm font-medium text-foreground">
                      <span className="truncate">{c.title}</span>
                    </Button>
                  </span>
                  <span className="text-xs text-muted-foreground">
                    {c.phase}
                    {secs !== null ? ` for ${spanOf(secs)}` : ""}
                  </span>
                  <span className="font-mono text-xs tabular-nums text-muted-foreground">
                    {usd(c.cost_usd)} · {c.turns} turns · {c.agent_runs} runs · {c.proving_runs} Proving
                  </span>
                </li>
              );
            })}
          </ul>
        </>
      )}
      <TrayFooter>
        <span>Most expensive first</span>
        <span>{usd(total)} across these cards</span>
      </TrayFooter>
    </Tray>
  );
}

function RunningNow({ data }: { data: Activity }) {
  const costOf = new Map(data.cards.map((c) => [c.card, c]));
  return (
    <Tray aria-label="Running now">
      <TrayHeader>
        <h2>Running now</h2>
        <span>{data.running.length}</span>
      </TrayHeader>
      <Card>
        {data.running.length === 0 ? (
          <p className="p-4 text-sm text-muted-foreground">Nothing is running. Run the builder from Morning review, or turn on the Orchestrator to start Ready cards for you.</p>
        ) : (
          <ul className="divide-y">
            {data.running.map((r) => {
              const spent = costOf.get(r.card);
              return (
                <li key={r.card} className="flex flex-col gap-1.5 p-4">
                  <span className="flex flex-wrap items-baseline gap-x-3 gap-y-1">
                    <CardNumber id={r.card} />
                    <Button variant="link" onClick={() => openCard(r.card)} className="h-auto min-h-6 min-w-0 justify-start p-0 text-left text-sm font-medium text-foreground">
                      <span className="truncate">{r.title}</span>
                    </Button>
                    <StatusDot status="running" />
                    <span className="font-mono text-xs uppercase tracking-widest text-muted-foreground">{r.phase}</span>
                    <span className="ml-auto font-mono text-xs tabular-nums text-muted-foreground">
                      {r.started_at ? `Started ${agoOf(r.started_at)}` : <Missing name="Start time" why="The engine did not report when this run started." />}
                    </span>
                  </span>
                  {r.progress.length > 0 && (
                    <ol className="flex flex-col gap-0.5 border-l pl-3 text-xs text-muted-foreground" aria-label={`Latest progress on ${cardRef(r.card)}`}>
                      {r.progress.map((p, i) => (
                        <li key={i} className={i === r.progress.length - 1 ? "text-foreground" : undefined}>
                          {p}
                        </li>
                      ))}
                    </ol>
                  )}
                  <p className="font-mono text-xs tabular-nums text-muted-foreground">
                    {spent ? `${usd(spent.cost_usd)} and ${spent.turns} turns on finished runs` : "No finished runs on this card yet"}
                  </p>
                </li>
              );
            })}
          </ul>
        )}
      </Card>
    </Tray>
  );
}

function ActivitySkeleton() {
  return (
    <div className="flex flex-col gap-4" role="status" aria-label="Loading activity">
      <Skeleton className="h-28 w-full rounded-xl" />
      <Skeleton className="h-60 w-full rounded-xl" />
      <Skeleton className="h-52 w-full rounded-xl" />
      <span className="sr-only">Loading activity. It appears in a moment.</span>
    </div>
  );
}

/** Spend, runs and time per card, read from the engine's ledger. Nothing here is estimated. */
export function ActivityView() {
  const { data, error, reload } = useActivity();
  return (
    <div className="flex min-h-0 flex-1 flex-col">
      <header className="flex flex-wrap items-center gap-x-4 gap-y-2 border-b px-4 py-3 sm:px-6">
        <h1 className="text-xl font-semibold">Activity</h1>
        <div aria-live="polite" className="min-w-0 flex-1 text-sm text-muted-foreground">
          {data === null ? (error ? "" : <Skeleton className="h-4 w-40" />) : `${data.running.length} running now`}
        </div>
      </header>
      <div className="min-h-0 flex-1 overflow-y-auto p-4 sm:p-6">
        {error && !data ? (
          <ErrorState message={`Could not load activity: ${error}. Nothing was changed; try again.`} onRetry={() => void reload()} />
        ) : data === null ? (
          <ActivitySkeleton />
        ) : (
          <div className="mx-auto flex max-w-[1200px] flex-col gap-4">
            <Figures data={data} />
            <RunningNow data={data} />
            <RunsChart data={data} />
            <SpendTable cards={data.cards} />
          </div>
        )}
      </div>
    </div>
  );
}
