import { useState } from "react";
import { Play } from "lucide-react";
import { Button } from "@/components/ui/button";
import { useActions } from "@/lib/actions";
import { useBoard } from "@/lib/board";
import { cardRef, type CardPage } from "@/lib/engine";

/**
 * The one way forward for a card nothing has started on yet: a new idea is taken on, a card
 * waiting in an agent phase is run, one waiting for a plan is planned. Renders nothing for any
 * other card.
 */
export function StartButton({ page, variant = "default" }: { page: CardPage; variant?: "default" | "outline" }) {
  const actions = useActions();
  const stage = useBoard().stage(page.card);
  const [busy, setBusy] = useState(false);
  const { card, run, plan } = page;
  const idle = card.status === "idle";
  const go =
    idle && stage === "inbox" && card.kind === "idea"
      ? () => actions.start(card.id)
      : idle && !run && (stage === "waiting" || stage === "building")
        ? () => actions.startRun(card.id, false)
        : idle && run?.state === "completed" && run.resumable && stage === "building"
          ? () => actions.startRun(card.id, true)
          : idle && !plan && stage === "planning"
          ? () => actions.planCard(card.id)
          : null;
  // A Spec is started as a whole, from its list of Tickets.
  if (!go || card.kind === "spec") return null;
  return (
    <Button
      size="sm"
      variant={variant}
      disabled={busy}
      aria-label={`${run?.state === "completed" ? "Run again" : "Start"} ${cardRef(card.id)}`}
      onClick={async () => {
        setBusy(true);
        await go();
        setBusy(false);
      }}
    >
      <Play aria-hidden /> {run?.state === "completed" ? "Run again" : "Start"}
    </Button>
  );
}
