import { useState } from "react";
import { ShieldAlert } from "lucide-react";
import { Button } from "@/components/ui/button";
import { NoteDecision } from "@/components/Decisions";
import { useActions } from "@/lib/actions";
import type { Gate, PendingApproval } from "@/lib/engine";

export const GATE_LABEL: Record<Gate, string> = {
  plan_approval: "Plan approval",
  migration_or_auth: "Migration or auth change",
  rule_change: "Change to the board's rules",
  pull_request_ready: "PR ready for review",
  release: "Release",
  outward_action: "Outward action",
};

/** The approval screen: what stopped, in plain words, and the three choices. */
export function ApprovalPanel({ cardId, pending }: { cardId: number; pending: PendingApproval }) {
  const actions = useActions();
  const [busy, setBusy] = useState(false);
  const [denying, setDenying] = useState(false);

  const decide = async (type: "approve_once" | "approve_for_card") => {
    setBusy(true);
    await actions.decideGate(cardId, { type });
    setBusy(false);
  };

  return (
    <section
      aria-label="Approval needed"
      className="flex flex-col gap-3 rounded-lg border-2 border-status-warning-border bg-status-warning-muted p-4"
    >
      <div className="flex items-center gap-2 text-status-warning-fg">
        <ShieldAlert className="size-4" aria-hidden />
        <h3 className="font-mono text-xs uppercase tracking-widest">
          Needs you{pending.gate ? `: ${GATE_LABEL[pending.gate]}` : ""}
        </h3>
      </div>
      <p className="text-sm text-foreground">{pending.explanation}</p>
      <pre className="overflow-x-auto rounded-md border bg-background p-2 font-mono text-xs text-foreground">
        {pending.action}
      </pre>
      <div className="flex flex-wrap items-center gap-2">
        <Button size="sm" disabled={busy} onClick={() => void decide("approve_once")}>
          Approve once
        </Button>
        <Button size="sm" variant="outline" disabled={busy} onClick={() => void decide("approve_for_card")}>
          Approve for this card
        </Button>
        {!denying && (
          <Button size="sm" variant="outline" onClick={() => setDenying(true)}>
            Deny with a note
          </Button>
        )}
      </div>
      <p className="text-xs text-muted-foreground">
        Once lets this one action through on the next run. For this card lets every action under this gate through until
        the card is done. There is no always-approve.
      </p>
      {denying && (
        <NoteDecision
          id={`deny-${cardId}`}
          label="Say no, and tell the agent why"
          placeholder="For example: use the local mock instead"
          confirm="Deny"
          onSubmit={async (note) => {
            const ok = await actions.decideGate(cardId, { type: "deny", note });
            if (ok) setDenying(false);
            return ok;
          }}
          onCancel={() => setDenying(false)}
        />
      )}
    </section>
  );
}
