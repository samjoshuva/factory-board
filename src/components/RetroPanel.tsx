import { useEffect, useState } from "react";
import { Check, History, Play, X } from "lucide-react";
import { Badge } from "@/components/ui/badge";
import { Button } from "@/components/ui/button";
import { REPO_KEY } from "@/components/PlanPanel";
import { cn } from "@/lib/utils";
import { engine, type CardPage, type Proposal, type ProposalTarget, type Verdict } from "@/lib/engine";

const heading = "font-mono text-xs uppercase tracking-wider text-muted-foreground";

const TARGET_LABEL: Record<ProposalTarget["type"], string> = {
  rules_entry: "Rules-file entry",
  project_setting: "Project setting",
  check: "Check",
  skill: "Skill",
  follow_up_idea: "Follow-up Idea",
};

function targetText(t: ProposalTarget): string {
  switch (t.type) {
    case "rules_entry":
      return `${t.entry} in ${t.file}`;
    case "project_setting":
      return t.setting;
    case "check":
    case "skill":
      return t.name;
    case "follow_up_idea":
      return t.title;
  }
}

const VERDICT_LABEL: Record<Verdict, string> = {
  kept: "Kept",
  revert_proposed: "Revert proposed",
  inconclusive: "No revert could be proposed",
};

/** The "Run retro now" button. Starts the Retro in the background; it shows up under Needs you. */
export function RunRetroButton({ variant = "ghost" }: { variant?: "ghost" | "secondary" }) {
  const [busy, setBusy] = useState(false);
  const [note, setNote] = useState<string | null>(null);
  const run = async () => {
    const repo = (localStorage.getItem(REPO_KEY) ?? "").trim();
    if (!repo) {
      setNote("Enter the local folder of your repo on a Plan panel first, so the Retro knows the project.");
      return;
    }
    setBusy(true);
    try {
      await engine.runRetro(repo, false);
      setNote("The Retro is running. Its card appears under Needs you when the report is ready.");
    } catch (err) {
      setNote(`Could not start the Retro: ${String(err)}`);
    } finally {
      setBusy(false);
    }
  };
  return (
    <div className="flex items-center gap-2">
      <Button variant={variant} size="sm" disabled={busy} onClick={() => void run()}>
        <Play aria-hidden />
        Run retro now
      </Button>
      {note && (
        <span role="status" className="text-xs text-muted-foreground">
          {note}
        </span>
      )}
    </div>
  );
}

function EvidenceLinks({ proposal, onOpenCard }: { proposal: Proposal; onOpenCard: (card: number) => void }) {
  return (
    <p className="flex flex-wrap items-center gap-1 text-xs text-muted-foreground">
      <span>{proposal.severe_incident ? "Severe incident:" : "Evidence:"}</span>
      {proposal.evidence.map((id) => (
        <button
          key={id}
          type="button"
          onClick={() => onOpenCard(id)}
          className="rounded-md border px-1.5 py-0.5 font-mono text-xs text-primary underline-offset-4 hover:underline"
        >
          #{id}
        </button>
      ))}
    </p>
  );
}

function ProposalRow({
  retro,
  repo,
  rank,
  proposal: p,
  busy,
  onDecide,
  onOpenCard,
}: {
  retro: number;
  repo: string;
  rank: number;
  proposal: Proposal;
  busy: boolean;
  onDecide: (action: () => Promise<unknown>, failure: string) => void;
  onOpenCard: (card: number) => void;
}) {
  const tone =
    p.state === "approved"
      ? "bg-status-success-muted text-status-success-fg"
      : p.state === "rejected"
        ? "bg-muted text-muted-foreground"
        : "bg-status-warning-muted text-status-warning-fg";
  return (
    <li className="flex flex-col gap-2 py-3" aria-label={`Proposal ${rank}`}>
      <div className="flex flex-wrap items-start gap-2">
        <span className="font-mono text-xs text-muted-foreground">{rank}.</span>
        <p className="min-w-0 flex-1 text-sm">{p.summary}</p>
        <Badge variant="outline" className={cn("border-transparent capitalize", tone)}>
          {p.state}
        </Badge>
      </div>
      <div className="flex flex-wrap items-center gap-2 pl-5 text-xs text-muted-foreground">
        <Badge variant="outline">{TARGET_LABEL[p.target.type]}</Badge>
        <span>{targetText(p.target)}</span>
        <span className="font-mono">Severity {p.severity} of 5</span>
        {p.revert_of && <span>Reverts proposal {p.revert_of.number} of Retro #{p.revert_of.retro}</span>}
      </div>
      <div className="pl-5">
        <EvidenceLinks proposal={p} onOpenCard={onOpenCard} />
      </div>
      {p.metric && (
        <p className="pl-5 text-xs text-muted-foreground">
          Measured as {p.metric.kind.replace(/_/g, " ")}
          {p.metric.contains ? ` mentioning "${p.metric.contains}"` : ""} per 14 days
          {p.baseline !== null ? `; ${p.baseline} per 14 days when accepted` : ""}.
        </p>
      )}
      {p.measured && p.verdict && (
        <p className="pl-5 text-xs">
          <span className="font-medium">{VERDICT_LABEL[p.verdict]}:</span>{" "}
          <span className="text-muted-foreground">
            {p.measured.before} before, {p.measured.after.toFixed(1)} after, per 14 days.
          </span>
        </p>
      )}
      {p.change !== null && (
        <p className="pl-5 text-xs text-muted-foreground">
          The change is on card{" "}
          <button type="button" onClick={() => onOpenCard(p.change!)} className="font-mono text-primary hover:underline">
            #{p.change}
          </button>
          .
        </p>
      )}
      {p.idea !== null && (
        <p className="pl-5 text-xs text-muted-foreground">
          Captured as Idea{" "}
          <button type="button" onClick={() => onOpenCard(p.idea!)} className="font-mono text-primary hover:underline">
            #{p.idea}
          </button>
          .
        </p>
      )}
      {p.state === "proposed" && (
        <div className="flex gap-2 pl-5">
          <Button
            size="sm"
            disabled={busy}
            onClick={() => onDecide(() => engine.approveProposal(retro, p.number), "Could not approve")}
          >
            <Check aria-hidden />
            Approve
          </Button>
          <Button
            size="sm"
            variant="secondary"
            disabled={busy}
            onClick={() => onDecide(() => engine.rejectProposal(retro, p.number), "Could not reject")}
          >
            <X aria-hidden />
            Reject
          </Button>
        </div>
      )}
      {p.state === "approved" && p.change === null && p.idea === null && repo === p.project && (
        <p className="pl-5 text-xs text-muted-foreground">Approved. Ship it with the button below.</p>
      )}
    </li>
  );
}

/**
 * The Retro card page: the report with its figures, the proposals (approve or reject each,
 * with evidence links), earlier changes measured again, and Run retro now.
 */
export function RetroPanel({
  page,
  onChanged,
  onError,
  onOpenCard,
}: {
  page: CardPage;
  onChanged: () => void;
  onError: (message: string) => void;
  onOpenCard: (card: number) => void;
}) {
  const { card, retro } = page;
  const [busy, setBusy] = useState(false);

  // The Retro runs in the background; look again until it has a report.
  useEffect(() => {
    if (card.status !== "running") return;
    const timer = setInterval(onChanged, 3000);
    return () => clearInterval(timer);
  }, [card.status, onChanged]);

  if (!retro) return null;

  const decide = async (action: () => Promise<unknown>, failure: string) => {
    setBusy(true);
    try {
      await action();
      onChanged();
    } catch (err) {
      onError(`${failure}: ${String(err)}`);
    } finally {
      setBusy(false);
    }
  };

  const projects = Array.from(
    new Set(
      retro.proposals
        .filter((p) => p.state === "approved" && p.change === null && p.idea === null)
        .map((p) => p.project),
    ),
  );

  return (
    <section aria-label="Retro" className="flex flex-col gap-4">
      <div className="flex flex-wrap items-center justify-between gap-2">
        <h3 className={heading}>Retro report</h3>
        <RunRetroButton variant="secondary" />
      </div>
      {card.status === "running" && (
        <p role="status" className="text-sm text-muted-foreground">
          The Retro agent is reading the board's records.
        </p>
      )}
      {card.status === "failed" && (
        <p role="alert" className="rounded-md bg-status-danger-muted p-3 text-sm text-status-danger-fg">
          This Retro did not finish. See the timeline, then run it again.
        </p>
      )}
      {retro.report && <p className="whitespace-pre-wrap text-sm">{retro.report}</p>}
      <dl className="grid grid-cols-2 gap-x-4 gap-y-2 text-sm sm:grid-cols-3" aria-label="Figures">
        {retro.numbers.map((n) => (
          <div key={n.label}>
            <dt className="font-mono text-xs uppercase tracking-wider text-muted-foreground">{n.label}</dt>
            <dd>{n.value}</dd>
          </div>
        ))}
      </dl>

      {retro.remeasured.length > 0 && (
        <div aria-label="Earlier changes measured again" className="flex flex-col gap-1">
          <h3 className={heading}>Earlier changes, measured again</h3>
          <ul className="flex flex-col gap-1 text-sm">
            {retro.remeasured.map((r) => (
              <li key={`${r.proposal.retro}-${r.proposal.number}`} className="flex flex-wrap items-center gap-2">
                <History className="size-4 text-muted-foreground" aria-hidden />
                <span className="flex-1">{r.summary}</span>
                <span className="text-xs text-muted-foreground">
                  {r.before} before, {r.after.toFixed(1)} after, per 14 days
                </span>
                <Badge
                  variant="outline"
                  className={cn(
                    "border-transparent",
                    r.verdict === "kept"
                      ? "bg-status-success-muted text-status-success-fg"
                      : "bg-status-warning-muted text-status-warning-fg",
                  )}
                >
                  {VERDICT_LABEL[r.verdict]}
                </Badge>
              </li>
            ))}
          </ul>
        </div>
      )}

      <div aria-label="Proposals">
        <h3 className={heading}>Proposals, most severe first ({retro.proposals.length} of 5 at most)</h3>
        {retro.proposals.length === 0 ? (
          <p className="mt-1 text-sm text-muted-foreground">
            No proposals this time. The records did not show a problem with the evidence a proposal needs.
          </p>
        ) : (
          <ol className="divide-y">
            {retro.proposals.map((p, i) => (
              <ProposalRow
                key={p.number}
                retro={card.id}
                repo={retro.repo}
                rank={i + 1}
                proposal={p}
                busy={busy}
                onDecide={(a, f) => void decide(a, f)}
                onOpenCard={onOpenCard}
              />
            ))}
          </ol>
        )}
      </div>

      {projects.map((project) => (
        <div key={project} className="flex flex-wrap items-center gap-2 border-t pt-3">
          <Button size="sm" disabled={busy} onClick={() => void decide(() => engine.shipRetroChanges(card.id, project), "Could not ship")}>
            Ship approved changes
          </Button>
          <span className="text-sm text-muted-foreground">
            One pull request for {project}. An agent makes the changes in a worktree, then the card goes through
            Proving and review like any other.
          </span>
        </div>
      ))}

      {retro.refused.length > 0 && (
        <div aria-label="Refused proposals">
          <h3 className={heading}>Refused by the board ({retro.refused.length})</h3>
          <ul className="mt-1 flex flex-col gap-1 text-sm text-muted-foreground">
            {retro.refused.map((r, i) => (
              <li key={i}>
                {r.summary}: {r.reason}
              </li>
            ))}
          </ul>
        </div>
      )}
    </section>
  );
}
