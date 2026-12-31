import { Loader2, RotateCcw, TriangleAlert } from "lucide-react";
import { Markdown } from "@/components/Markdown";
import { Button } from "@/components/ui/button";
import { useActions } from "@/lib/actions";
import type { CardPage as Page, TriedFault } from "@/lib/engine";

function Fault({ found }: { found: TriedFault }) {
  return (
    <li className="flex flex-col gap-1">
      <p className="text-sm">
        <span className="font-medium first-letter:uppercase inline-block">{found.fault.source}:</span> <Markdown inline text={found.fault.reason} />
      </p>
      {found.output && (
        <details>
          <summary className="cursor-pointer text-xs text-muted-foreground">What it printed</summary>
          <pre className="mt-1 max-h-64 overflow-auto rounded-md bg-muted p-2 font-mono text-xs">{found.output}</pre>
        </details>
      )}
    </li>
  );
}

/** Whether a waiting plan's proof can run, found by trying it on the base branch. Nothing when it can. */
export function PlanTry({ page }: { page: Page }) {
  const actions = useActions();
  const tried = page.plan_try;
  if (!tried) return null;
  if (tried.trying)
    return (
      <p role="status" className="flex items-center gap-2 text-sm">
        <Loader2 className="size-4 animate-spin motion-reduce:animate-none" aria-hidden />
        Trying this proof on {tried.base} first. You can approve the plan when it is done.
      </p>
    );
  if (tried.stops.length === 0 && tried.shown.length === 0) return null;
  return (
    <div className="flex flex-col gap-3 border-t border-status-warning-border pt-3">
      {tried.stops.length > 0 && (
        <div className="flex flex-col gap-2">
          <h4 className="flex items-center gap-2 text-sm font-medium">
            <TriangleAlert className="size-4 text-status-warning-fg" aria-hidden />
            This proof cannot run yet
          </h4>
          <ul className="flex flex-col gap-2">
            {tried.stops.map((f) => (
              <Fault key={f.fault.key} found={f} />
            ))}
          </ul>
          <div className="flex flex-wrap items-center gap-2">
            <Button size="sm" variant="outline" onClick={() => void actions.tryProofAgain(page.card.id)}>
              <RotateCcw /> Try again
            </Button>
            {tried.stops.some((f) => f.needs) && <p className="text-sm text-muted-foreground">Or take over the criterion it is for, under the plan.</p>}
          </div>
        </div>
      )}
      {tried.shown.length > 0 && (
        <div className="flex flex-col gap-2">
          <h4 className="text-sm font-medium">Already fails on {tried.base}</h4>
          <p className="text-sm text-muted-foreground">This does not stop the plan, but the card will not pass until it is repaired, by this card or another.</p>
          <ul className="flex flex-col gap-2">
            {tried.shown.map((f) => (
              <Fault key={f.fault.key} found={f} />
            ))}
          </ul>
        </div>
      )}
    </div>
  );
}
