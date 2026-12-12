import { useEffect, useState } from "react";
import { ListChecks } from "lucide-react";
import { Button } from "@/components/ui/button";
import { Dialog, DialogContent, DialogDescription, DialogHeader, DialogTitle } from "@/components/ui/dialog";
import { Switch } from "@/components/ui/switch";
import { useActions } from "@/lib/actions";
import { useBoard } from "@/lib/board";
import { cardRef, engine, type AsWrittenCandidate } from "@/lib/engine";

/** Approve several complete Tickets at once. Renders nothing when no card qualifies. */
export function BuildAsWritten() {
  const { version } = useBoard();
  const actions = useActions();
  const [cards, setCards] = useState<AsWrittenCandidate[]>([]);
  const [open, setOpen] = useState(false);
  // Only choices that differ from the default: on, unless a drafted plan would be dropped.
  const [choice, setChoice] = useState<Record<number, boolean>>({});
  const [busy, setBusy] = useState(false);

  useEffect(() => {
    let live = true;
    engine.asWrittenCandidates().then(
      (list) => live && setCards(list),
      () => live && setCards([]),
    );
    return () => {
      live = false;
    };
  }, [version]);

  const chosen = cards.filter((c) => choice[c.id] ?? !c.has_plan).map((c) => c.id);
  if (cards.length === 0 && !open) return null;

  const approve = async () => {
    setBusy(true);
    if (await actions.approveManyAsWritten(chosen)) setOpen(false);
    setBusy(false);
  };

  return (
    <>
      <Button
        size="sm"
        variant="outline"
        className="h-7 font-sans normal-case tracking-normal"
        onClick={() => {
          setChoice({});
          setOpen(true);
        }}
      >
        <ListChecks /> Build as written, no Proof ({cards.length})
      </Button>
      <Dialog open={open} onOpenChange={setOpen}>
        <DialogContent>
          <DialogHeader>
            <DialogTitle>Build as written</DialogTitle>
            <DialogDescription>
              The chosen tickets go to Ready in this order, with no planning run and no Proof captured. Open a card
              instead to pick Proof for it.
            </DialogDescription>
          </DialogHeader>
          <ul className="max-h-80 divide-y overflow-y-auto rounded-md border">
            {cards.map((c) => (
              <li key={c.id} className="flex items-center gap-3 px-3 py-2 text-sm">
                <Switch
                  id={`as-written-${c.id}`}
                  checked={choice[c.id] ?? !c.has_plan}
                  onCheckedChange={(on) => setChoice((v) => ({ ...v, [c.id]: on }))}
                />
                <label htmlFor={`as-written-${c.id}`} className="min-w-0 flex-1 cursor-pointer">
                  <span className="font-mono text-xs text-muted-foreground">{cardRef(c.id)}</span> {c.title}
                  <span className="block text-xs text-muted-foreground">
                    {c.criteria} {c.criteria === 1 ? "criterion" : "criteria"}
                    {c.has_plan ? ". Has a drafted plan, which this would drop." : ""}
                  </span>
                </label>
              </li>
            ))}
          </ul>
          <Button className="self-end" disabled={busy || chosen.length === 0} onClick={() => void approve()}>
            Build {chosen.length} as written
          </Button>
        </DialogContent>
      </Dialog>
    </>
  );
}
