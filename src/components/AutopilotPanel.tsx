import { Bot, X } from "lucide-react";
import { Button } from "@/components/ui/button";
import { IconButton } from "@/components/ui/icon-button";
import { Card, Tray, TrayFooter, TrayHeader } from "@/components/ui/card";
import { Skeleton } from "@/components/ui/skeleton";
import { Switch } from "@/components/ui/switch";
import { Tooltip, TooltipContent, TooltipTrigger } from "@/components/ui/tooltip";
import { CardNumber, ErrorState } from "@/components/card-bits";
import { agoOf } from "@/lib/age";
import { useAutopilot } from "@/lib/autopilot";
import { usePref } from "@/lib/prefs";
import { openCard } from "@/lib/route";
import type { AutopilotHeld } from "@/lib/engine";

const SHOWN = 3;

/** One row of chrome: the Autopilot switch, with what it does in a tooltip. */
export function AutopilotSwitch() {
  const { status, busy, toggle } = useAutopilot();
  const on = status?.enabled ?? false;
  return (
    <Tooltip>
      <TooltipTrigger asChild>
        <label className="flex shrink-0 cursor-pointer items-center gap-2 text-sm font-medium">
          <Switch checked={on} disabled={status === null || busy} onCheckedChange={() => void toggle()} aria-label="Autopilot" />
          <span>Autopilot</span>
          <span className="w-6 font-mono text-xs uppercase tracking-widest text-muted-foreground">{on ? "On" : "Off"}</span>
        </label>
      </TooltipTrigger>
      <TooltipContent className="max-w-64 whitespace-normal">
        When on, the board builds Ready cards, proves finished builds and drafts plans by itself. It never approves a plan, sends to review, merges or passes a gate: those stay yours.
      </TooltipContent>
    </Tooltip>
  );
}

function Column({ label, count, empty, children }: { label: string; count: number; empty: string; children: React.ReactNode }) {
  return (
    <section aria-label={label} className="min-w-0 p-4">
      <h3 className="mb-2 flex items-center justify-between font-mono text-xs uppercase tracking-widest text-muted-foreground">
        <span>{label}</span>
        <span className="tabular-nums">{count}</span>
      </h3>
      {count === 0 ? <p className="text-sm text-muted-foreground">{empty}</p> : children}
    </section>
  );
}

function CardLine({ item, tail }: { item: AutopilotHeld; tail?: string }) {
  return (
    <li className="flex flex-col gap-0.5 text-sm">
      <span className="flex min-w-0 items-baseline gap-2">
        <CardNumber id={item.card} />
        <Button
          variant="link"
          onClick={() => openCard(item.card)}
          className="h-auto min-w-0 justify-start p-0 text-left text-sm font-medium text-foreground"
        >
          <span className="truncate">{item.title}</span>
        </Button>
        {tail && <span className="ml-auto shrink-0 font-mono text-xs tabular-nums text-muted-foreground">{tail}</span>}
      </span>
      <span className="text-xs text-muted-foreground">{item.reason}</span>
    </li>
  );
}

/** What autopilot did lately, what waits on the founder, and what it left alone and why. */
export function AutopilotTray() {
  const { status, error, reload } = useAutopilot();
  const [note, setNote] = usePref<"shown" | "hidden">("factory-board.autopilot-note", "shown", ["shown", "hidden"]);
  if (error && !status) return <ErrorState message={`${error}. Nothing was changed; try again.`} onRetry={() => void reload()} />;
  if (!status) {
    return (
      <div className="rounded-xl border bg-muted p-1" aria-hidden>
        <Skeleton className="m-2 h-3 w-24" />
        <Skeleton className="h-24 w-full rounded-lg" />
      </div>
    );
  }
  const recent = [...status.did].sort((a, b) => b.at - a.at);
  const quiet = !status.enabled && recent.length === 0;
  if (quiet && note === "hidden") return null;
  if (quiet) {
    return (
      <div className="flex items-start gap-3 rounded-xl border border-dashed px-4 py-3 text-sm text-muted-foreground">
        <Bot className="mt-0.5 size-4 shrink-0" aria-hidden />
        <p>
          Autopilot is off. Turn it on to let the board build Ready cards, prove finished builds and draft plans while you are away. It stops at every decision that is yours.
        </p>
        <IconButton dense label="Dismiss" accessibleName="Dismiss the Autopilot note" className="ml-auto" onClick={() => setNote("hidden")}>
          <X />
        </IconButton>
      </div>
    );
  }
  const waiting = status.waiting_on_you;
  return (
    <Tray aria-label="Autopilot">
      <TrayHeader>
        <h2>Autopilot {status.enabled ? "is on" : "is off"}</h2>
        <span>{status.last_tick_at ? `Last pass ${agoOf(status.last_tick_at)}` : status.enabled ? "First pass soon" : ""}</span>
      </TrayHeader>
      <Card className="grid divide-y overflow-hidden md:grid-cols-3 md:divide-x md:divide-y-0">
        <Column label="Did recently" count={recent.length} empty={status.enabled ? "Nothing yet. It checks the board every few seconds." : "Nothing recently."}>
          <ul className="flex flex-col gap-2.5">
            {recent.slice(0, 4).map((a, i) => (
              <li key={`${a.at}-${a.card}-${i}`} className="flex flex-col gap-0.5 text-sm">
                <span className="flex items-baseline gap-2">
                  <CardNumber id={a.card} />
                  <span className="min-w-0 flex-1">{a.text}</span>
                  <span className="shrink-0 font-mono text-xs tabular-nums text-muted-foreground">{agoOf(a.at)}</span>
                </span>
              </li>
            ))}
          </ul>
        </Column>
        <Column label="Waiting on you" count={waiting.length} empty="Nothing is waiting on you.">
          <ul className="flex flex-col gap-2.5">
            {waiting.slice(0, SHOWN).map((w) => (
              <CardLine key={w.card} item={w} />
            ))}
            {waiting.length > SHOWN && <li className="text-xs text-muted-foreground">and {waiting.length - SHOWN} more in Morning review below.</li>}
          </ul>
        </Column>
        <Column label="Held" count={status.held.length} empty={status.enabled ? "Nothing is held back." : "Turn autopilot on to see what it would leave alone."}>
          <ul className="flex flex-col gap-2.5">
            {status.held.slice(0, SHOWN).map((h) => (
              <CardLine key={h.card} item={h} />
            ))}
            {status.held.length > SHOWN && <li className="text-xs text-muted-foreground">and {status.held.length - SHOWN} more.</li>}
          </ul>
        </Column>
      </Card>
      <TrayFooter>Never approves a plan, sends to review, merges or passes a gate</TrayFooter>
    </Tray>
  );
}
