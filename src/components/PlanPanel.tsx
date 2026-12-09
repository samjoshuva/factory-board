import { useState } from "react";
import { Check, ClipboardList, Hand, RotateCcw } from "lucide-react";
import { Badge } from "@/components/ui/badge";
import { Button } from "@/components/ui/button";
import { NoteDecision } from "@/components/Decisions";
import { useActions } from "@/lib/actions";
import { cn } from "@/lib/utils";
import type { CardPage as Page, ProofKind } from "@/lib/engine";

const PROOF_LABEL: Record<ProofKind, string> = {
  ui: "UI",
  performance: "Performance",
  behaviour_or_data: "Behaviour or data",
  none: "None",
};

const heading = "font-mono text-xs uppercase tracking-widest";

/** The plan: Proof kinds, PR grouping, and Approve / Deny with a note. */
export function PlanPanel({ page }: { page: Page }) {
  const { card, plan } = page;
  const actions = useActions();
  const [busy, setBusy] = useState(false);
  const [denying, setDenying] = useState(false);

  if (!plan && card.phase !== "planning") return null;

  const planning = card.phase === "planning";
  const waiting = plan?.state === "proposed" && planning;
  const others = plan?.pr_group.filter((id) => id !== card.id) ?? [];

  const run = async (fn: () => Promise<boolean>) => {
    setBusy(true);
    await fn();
    setBusy(false);
  };

  return (
    <section
      aria-label="Plan"
      className={cn(
        "flex flex-col gap-3 rounded-lg border bg-card p-4 text-card-foreground shadow-card",
        waiting && "border-status-warning-border",
      )}
    >
      <div className="flex items-center justify-between gap-2">
        <h3 className={cn(heading, "flex items-center gap-2 text-muted-foreground")}>
          <ClipboardList className="size-4" aria-hidden />
          Plan
        </h3>
        {plan && (
          <Badge
            variant="outline"
            className={cn(
              "gap-1 border-transparent",
              plan.state === "approved" && "bg-status-success-muted text-status-success-fg",
              plan.state === "proposed" && "bg-status-warning-muted text-status-warning-fg",
              plan.state === "denied" && "bg-status-danger-muted text-status-danger-fg",
            )}
          >
            {plan.state === "proposed" && <Hand className="size-3" aria-hidden />}
            {plan.state === "proposed" ? "Waiting for you" : plan.state === "approved" ? "Approved" : "Sent back"}
          </Badge>
        )}
      </div>

      {plan ? (
        <>
          <p className="whitespace-pre-wrap text-sm">{plan.summary}</p>
          <div className="grid gap-3 sm:grid-cols-2">
            <div>
              <h4 className={cn(heading, "mb-1 text-muted-foreground")}>Proof kinds</h4>
              <ul className="flex flex-wrap gap-1" aria-label="Proof kinds">
                {plan.proof_kinds.map((k) => (
                  <li key={k}>
                    <Badge variant="secondary">{PROOF_LABEL[k]}</Badge>
                  </li>
                ))}
              </ul>
            </div>
            <div>
              <h4 className={cn(heading, "mb-1 text-muted-foreground")}>Pull request grouping</h4>
              <p className="text-sm">
                {others.length === 0
                  ? "Ships in its own pull request."
                  : `Ships in one pull request with ${others.map((id) => `#${id}`).join(", ")}.`}
              </p>
            </div>
          </div>
          {plan.notes.length > 0 && (
            <div>
              <h4 className={cn(heading, "mb-1 text-muted-foreground")}>Your notes so far</h4>
              <ul className="list-disc pl-5 text-sm">
                {plan.notes.map((n, i) => (
                  <li key={i}>{n}</li>
                ))}
              </ul>
            </div>
          )}
        </>
      ) : (
        <p className="text-sm text-muted-foreground">
          No plan yet. The planning agent reads the repo and proposes the steps, the Proof kinds and which tickets share
          a pull request.
        </p>
      )}

      {waiting && (
        <div className="flex flex-col gap-3">
          <div className="flex flex-wrap items-center gap-2">
            <Button size="sm" disabled={busy} onClick={() => void run(() => actions.approvePlan(card.id))}>
              <Check /> Approve plan
            </Button>
            {!denying && (
              <Button size="sm" variant="outline" onClick={() => setDenying(true)}>
                Deny with a note
              </Button>
            )}
          </div>
          {denying && (
            <NoteDecision
              id={`plan-deny-${card.id}`}
              label="Send it back with a note"
              placeholder="For example: split the migration into its own ticket"
              confirm="Deny plan"
              onSubmit={async (note) => {
                const ok = await actions.denyPlan(card.id, note);
                if (ok) setDenying(false);
                return ok;
              }}
              onCancel={() => setDenying(false)}
            />
          )}
          <p className="text-xs text-muted-foreground">
            Approving moves the card to Ready with these Proof kinds. Denying keeps it in Planning; the next plan is
            written with your note.
          </p>
        </div>
      )}

      {planning && plan?.state !== "approved" && card.status !== "running" && !waiting && (
        <Button size="sm" variant="outline" className="self-start" disabled={busy} onClick={() => void run(() => actions.planCard(card.id))}>
          {plan ? <RotateCcw /> : <ClipboardList />}
          {plan ? "Plan again" : "Draft a plan"}
        </Button>
      )}
      {card.status === "running" && planning && (
        <p role="status" className="text-sm text-muted-foreground">
          The planning agent is working. The plan appears here when it finishes.
        </p>
      )}
    </section>
  );
}
