import { Button } from "@/components/ui/button";
import { CardNumber, StatusDot } from "@/components/card-bits";
import { phaseLabel, useBoard } from "@/lib/board";

/** The parts of a bigger piece of work: each is a card of its own, and the parent finishes with the last. */
export function CardParts({ parent, heading, onOpenCard }: { parent: number; heading: string; onOpenCard: (id: number) => void }) {
  const progress = useBoard().specs?.find((s) => s.id === parent);
  if (!progress) return null;
  return (
    <section aria-label="Parts" className="flex flex-col gap-2">
      <h3 className={heading}>{`Parts (${progress.shipped} of ${progress.total} done)`}</h3>
      <p className="text-sm text-muted-foreground">Each part is built and reviewed on its own. This card is done when all of them are.</p>
      <ul className="divide-y">
        {progress.children.map((c) => (
          <li key={c.id} className="flex items-center gap-3 py-2 text-sm">
            <CardNumber id={c.id} className="min-w-9" />
            <Button variant="link" onClick={() => onOpenCard(c.id)} className="h-auto min-h-6 min-w-0 flex-1 justify-start p-0 text-left font-normal text-foreground">
              <span className="truncate">{c.title}</span>
            </Button>
            <span className="w-20 truncate text-xs text-muted-foreground">{phaseLabel(c)}</span>
            <StatusDot status={c.status} className="w-24" />
          </li>
        ))}
      </ul>
    </section>
  );
}
