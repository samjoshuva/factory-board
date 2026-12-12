import { cardRef } from "@/lib/engine";
import { Markdown } from "@/components/Markdown";
import { useState } from "react";
import { Check, History, Play, X } from "lucide-react";
import { Badge } from "@/components/ui/badge";
import { Button } from "@/components/ui/button";
import { useActions } from "@/lib/actions";
import { cn } from "@/lib/utils";
import type { CardPage, Proposal, ProposalTarget, Verdict } from "@/lib/engine";

const heading = "font-mono text-xs uppercase tracking-widest text-muted-foreground";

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
export function RunRetroButton({ variant = "outline" }: { variant?: "outline" | "default" | "ghost" }) {
  const actions = useActions();
  const [busy, setBusy] = useState(false);
  return (
    <Button
      variant={variant}
      size="sm"
      disabled={busy}
      onClick={async () => {
        setBusy(true);
        await actions.runRetro();
        setBusy(false);
      }}
    >
      <Play aria-hidden />
      Run retro now
    </Button>
  );
}

function CardLink({ id, onOpenCard }: { id: number; onOpenCard: (card: number) => void }) {
  return (
    <Button
      variant="outline"
      size="sm"
      className="h-6 rounded-md px-1.5 font-mono text-xs underline underline-offset-2"
      onClick={() => onOpenCard(id)}
    >
      {cardRef(id)}
    </Button>
  );
}

function ProposalRow({
  retro,
  rank,
  proposal: p,
  busy,
  onDecide,
  onOpenCard,
}: {
  retro: number;
  rank: number;
  proposal: Proposal;
  busy: boolean;
  onDecide: (action: () => Promise<boolean>) => void;
  onOpenCard: (card: number) => void;
}) {
  const actions = useActions();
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
        <p className="min-w-0 flex-1 text-sm">
          <Markdown inline text={p.summary} />
        </p>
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
      <div className="flex flex-wrap items-center gap-1 pl-5 text-xs text-muted-foreground">
        <span>{p.severe_incident ? "Severe incident:" : "Evidence:"}</span>
        {p.evidence.map((id) => (
          <CardLink key={id} id={id} onOpenCard={onOpenCard} />
        ))}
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
        <p className="flex items-center gap-1 pl-5 text-xs text-muted-foreground">
          The change is on card <CardLink id={p.change} onOpenCard={onOpenCard} />
        </p>
      )}
      {p.idea !== null && (
        <p className="flex items-center gap-1 pl-5 text-xs text-muted-foreground">
          Captured as Idea <CardLink id={p.idea} onOpenCard={onOpenCard} />
        </p>
      )}
      {p.state !== "proposed" && p.change === null && p.idea === null && (
        <p className="flex flex-wrap items-center gap-2 pl-5 text-xs text-muted-foreground">
          {p.state === "rejected" ? "It will not be proposed again." : "Not made yet."}
          <Button size="sm" variant="ghost" disabled={busy} aria-label={`Undo the decision on proposal ${rank}`} onClick={() => onDecide(() => actions.reopenProposal(retro, p.number))}>
            Undo
          </Button>
        </p>
      )}
      {p.state === "proposed" && (
        <div className="flex gap-2 pl-5">
          <Button size="sm" disabled={busy} onClick={() => onDecide(() => actions.approveProposal(retro, p.number))}>
            <Check aria-hidden />
            Approve
          </Button>
          <Button size="sm" variant="outline" disabled={busy} onClick={() => onDecide(() => actions.rejectProposal(retro, p.number))}>
            <X aria-hidden />
            Reject
          </Button>
        </div>
      )}
    </li>
  );
}

/**
 * The Retro report: the figures, the proposals (approve or reject each, with evidence links),
 * earlier changes measured again.
 */
export function RetroPanel({ page, onOpenCard }: { page: CardPage; onOpenCard: (card: number) => void }) {
  const { card, retro } = page;
  const actions = useActions();
  const [busy, setBusy] = useState(false);

  if (!retro) return null;

  const decide = async (action: () => Promise<boolean>) => {
    setBusy(true);
    await action();
    setBusy(false);
  };

  const projects = Array.from(
    new Set(
      retro.proposals.filter((p) => p.state === "approved" && p.change === null && p.idea === null).map((p) => p.project),
    ),
  );

  return (
    <section aria-label="Retro" className="flex flex-col gap-4">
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
      {retro.report && <Markdown text={retro.report} />}
      <dl className="grid grid-cols-2 gap-x-4 gap-y-3 sm:grid-cols-3 lg:grid-cols-6" aria-label="Figures">
        {retro.numbers.map((n) => (
          <div key={n.label} className="rounded-lg border bg-card p-3 shadow-card">
            <dt className={heading}>{n.label}</dt>
            <dd className="mt-1 text-lg font-semibold tabular-nums">{n.value}</dd>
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
                <Markdown inline text={r.summary} className="flex-1" />
                <span className="text-xs text-muted-foreground">
                  {r.before} before, {r.after.toFixed(1)} after, per 14 days
                </span>
                <Badge
                  variant="outline"
                  className={cn(
                    "border-transparent",
                    r.verdict === "kept" ? "bg-status-success-muted text-status-success-fg" : "bg-status-warning-muted text-status-warning-fg",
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
              <ProposalRow key={p.number} retro={card.id} rank={i + 1} proposal={p} busy={busy} onDecide={(a) => void decide(a)} onOpenCard={onOpenCard} />
            ))}
          </ol>
        )}
      </div>

      {projects.map((project) => (
        <div key={project} className="flex flex-wrap items-center gap-2 border-t pt-3">
          <Button size="sm" disabled={busy} onClick={() => void decide(() => actions.shipRetro(card.id, project))}>
            Make approved changes
          </Button>
          <span className="text-sm text-muted-foreground">
            One pull request for {project}. An agent makes the changes in a worktree, then the card goes through Proving
            and review like any other.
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
