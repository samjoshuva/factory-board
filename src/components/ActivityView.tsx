import { Card, Tray, TrayFooter, TrayHeader } from "@/components/ui/card";
import { Button } from "@/components/ui/button";
import { Skeleton } from "@/components/ui/skeleton";
import { Table, TableBody, TableCell, TableHead, TableHeader, TableRow } from "@/components/ui/table";
import { CardNumber, ErrorState } from "@/components/card-bits";
import { usd } from "@/lib/age";
import { openCard } from "@/lib/route";
import { useActivity } from "@/lib/useActivity";
import type { Activity, CardActivity } from "@/lib/engine";

function Figures({ data }: { data: Activity }) {
  return (
    <Tray aria-label="Spend">
      <TrayHeader>
        <h2>Spend</h2>
        <span>US dollars</span>
      </TrayHeader>
      <Card>
        <dl className="grid grid-cols-3 divide-x">
          <Stat name="Today" value={usd(data.spend.today)} />
          <Stat name="Last 7 days" value={usd(data.spend.this_week)} />
          <Stat name="Total" value={usd(data.spend.total)} />
        </dl>
      </Card>
      <TrayFooter>The agents' own estimates, not an invoice</TrayFooter>
    </Tray>
  );
}

function Stat({ name, value }: { name: string; value: string }) {
  return (
    <div className="flex min-w-0 flex-col gap-1 p-4">
      <dt className="font-mono text-xs uppercase tracking-widest text-muted-foreground">{name}</dt>
      <dd className="text-2xl font-semibold tabular-nums">{value}</dd>
    </div>
  );
}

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
                  <TableHead>Step</TableHead>
                  <TableHead className="text-right">Runs</TableHead>
                  <TableHead className="text-right">Checks</TableHead>
                  <TableHead className="text-right">Turns</TableHead>
                  <TableHead className="text-right">Spend</TableHead>
                </TableRow>
              </TableHeader>
              <TableBody>
                {rows.map((c) => (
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
                    </TableRow>
                ))}
              </TableBody>
            </Table>
          </Card>
          <ul className="flex flex-col gap-2 md:hidden" aria-label="Spend by card">
            {rows.map((c) => (
                <li key={c.card} className="flex flex-col gap-1 rounded-lg border bg-card p-3 shadow-card">
                  <span className="flex items-baseline gap-2">
                    <CardNumber id={c.card} />
                    <Button variant="link" onClick={() => openCard(c.card)} className="h-auto min-h-6 min-w-0 justify-start p-0 text-left text-sm font-medium text-foreground">
                      <span className="truncate">{c.title}</span>
                    </Button>
                  </span>
                  <span className="text-xs text-muted-foreground">
                    {c.phase}
                  </span>
                  <span className="font-mono text-xs tabular-nums text-muted-foreground">
                    {usd(c.cost_usd)} · {c.turns} turns · {c.agent_runs} runs · {c.proving_runs} Checks
                  </span>
                </li>
            ))}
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

function ActivitySkeleton() {
  return (
    <div className="flex flex-col gap-4" role="status" aria-label="Loading activity">
      <Skeleton className="h-28 w-full rounded-xl" />
      <Skeleton className="h-52 w-full rounded-xl" />
      <span className="sr-only">Loading activity. It appears in a moment.</span>
    </div>
  );
}

/** What was spent, in all and by card, read from the engine's ledger. */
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
            <SpendTable cards={data.cards} />
          </div>
        )}
      </div>
    </div>
  );
}
