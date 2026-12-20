import { Tooltip, TooltipContent, TooltipTrigger } from "@/components/ui/tooltip";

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

export function Stat({ name, value, why, note }: { name: string; value: string | null; why: string; note?: string }) {
  return (
    <div className="flex min-w-0 flex-col gap-1 p-4">
      <dt className={label}>{name}</dt>
      <dd className="text-2xl font-semibold tabular-nums">{value ?? <Missing name={name} why={why} />}</dd>
      {note && <p className="text-xs text-muted-foreground">{note}</p>}
    </div>
  );
}
