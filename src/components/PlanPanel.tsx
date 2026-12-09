import { useState } from "react";
import { Check, ClipboardList, RotateCcw } from "lucide-react";
import { Badge } from "@/components/ui/badge";
import { Button } from "@/components/ui/button";
import { Label } from "@/components/ui/label";
import { Textarea } from "@/components/ui/textarea";
import { cn } from "@/lib/utils";
import { engine, type CardPage as Page, type ProofKind } from "@/lib/engine";

export const REPO_KEY = "factory-board.repo-folder";

const PROOF_LABEL: Record<ProofKind, string> = {
  ui: "UI",
  performance: "Performance",
  behaviour_or_data: "Behaviour or data",
  none: "None",
};

const heading = "font-mono text-xs uppercase tracking-wider";

/** The plan in the decision pane: Proof kinds, PR grouping, and Approve / Deny with a note. */
export function PlanPanel({
  page,
  onChanged,
  onError,
}: {
  page: Page;
  onChanged: () => void;
  onError: (message: string) => void;
}) {
  const { card, plan } = page;
  const [note, setNote] = useState("");
  const [repo, setRepo] = useState(() => localStorage.getItem(REPO_KEY) ?? "");
  const [busy, setBusy] = useState(false);

  if (!plan && card.phase !== "planning") return null;

  const run = async (action: () => Promise<unknown>, failure: string) => {
    setBusy(true);
    try {
      await action();
      setNote("");
      onChanged();
    } catch (err) {
      onError(`${failure}: ${String(err)}. Try again.`);
    } finally {
      setBusy(false);
    }
  };

  const planIt = () => {
    if (!repo.trim()) {
      onError("Enter the local folder of this repo first, so the planning agent can read it.");
      return;
    }
    localStorage.setItem(REPO_KEY, repo.trim());
    void run(() => engine.planCard(card.id, repo.trim()), "Could not start planning");
  };

  const planning = card.phase === "planning";
  const others = plan?.pr_group.filter((id) => id !== card.id) ?? [];

  return (
    <section aria-label="Plan" className="flex flex-col gap-3 rounded-md border bg-card p-4 text-card-foreground">
      <div className="flex items-center justify-between gap-2">
        <h3 className={cn(heading, "flex items-center gap-2 text-muted-foreground")}>
          <ClipboardList className="size-4" aria-hidden />
          Plan
        </h3>
        {plan && (
          <Badge
            variant="outline"
            className={cn(
              "border-transparent",
              plan.state === "approved" && "bg-status-success-muted text-status-success-fg",
              plan.state === "proposed" && "bg-status-warning-muted text-status-warning-fg",
              plan.state === "denied" && "bg-status-danger-muted text-status-danger-fg",
            )}
          >
            {plan.state === "proposed" ? "Waiting for you" : plan.state === "approved" ? "Approved" : "Sent back"}
          </Badge>
        )}
      </div>

      {plan ? (
        <>
          <p className="whitespace-pre-wrap text-sm">{plan.summary}</p>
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
            <p className="text-sm" aria-label="Pull request grouping">
              {others.length === 0
                ? "Ships in its own pull request."
                : `Ships in one pull request with ${others.map((id) => `#${id}`).join(", ")}.`}
            </p>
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
          No plan yet. The planning agent reads the repo and proposes the steps, the Proof kinds and which tickets
          share a pull request.
        </p>
      )}

      {plan?.state === "proposed" && planning && (
        <div className="flex flex-col gap-2">
          <Button size="sm" className="self-start" disabled={busy} onClick={() => void run(() => engine.approvePlan(card.id), "Could not approve the plan")}>
            <Check /> Approve plan
          </Button>
          <Label htmlFor={`plan-deny-${card.id}`}>Or send it back with a note</Label>
          <Textarea
            id={`plan-deny-${card.id}`}
            placeholder="For example: split the migration into its own ticket"
            value={note}
            onChange={(e) => setNote(e.target.value)}
          />
          <Button
            size="sm"
            variant="destructive"
            className="self-start"
            disabled={busy}
            onClick={() => void run(() => engine.denyPlan(card.id, note), "Could not send the plan back")}
          >
            Deny with a note
          </Button>
          <p className="text-xs text-muted-foreground">
            Approving moves the card to Ready with these Proof kinds. Denying keeps it in Planning; the next plan is
            written with your note.
          </p>
        </div>
      )}

      {planning && plan?.state !== "approved" && card.status !== "running" && (
        <div className="flex flex-col gap-1">
          <Label htmlFor={`plan-repo-${card.id}`}>Local folder of this repo</Label>
          <input
            id={`plan-repo-${card.id}`}
            value={repo}
            onChange={(e) => setRepo(e.target.value)}
            placeholder="/path/to/the/repo"
            className="h-8 rounded-md border border-input bg-background px-2 text-sm placeholder:text-muted-foreground"
          />
          <Button size="sm" variant="secondary" className="mt-1 self-start" disabled={busy} onClick={planIt}>
            {plan ? <RotateCcw /> : <ClipboardList />}
            {plan ? "Plan again" : "Draft a plan"}
          </Button>
        </div>
      )}
      {card.status === "running" && planning && (
        <p role="status" className="text-sm text-muted-foreground">
          The planning agent is working. The plan appears here when it finishes.
        </p>
      )}
    </section>
  );
}
