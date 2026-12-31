import { cardRef, engine, plansItsParts, waitsFor } from "@/lib/engine";
import { Select, SelectContent, SelectItem, SelectTrigger, SelectValue } from "@/components/ui/select";
import { Markdown } from "@/components/Markdown";
import { useEffect, useState } from "react";
import { Check, ClipboardList, Hand, RotateCcw } from "lucide-react";
import { Badge } from "@/components/ui/badge";
import { Button } from "@/components/ui/button";
import { NoteDecision } from "@/components/Decisions";
import { PlanTry } from "@/components/PlanTry";
import { useActions } from "@/lib/actions";
import { useBoard } from "@/lib/board";
import { cn } from "@/lib/utils";
import type { CardPage as Page, ChildDraft, Codebase, CriterionPlan, ProofKind } from "@/lib/engine";

export const PROOF_LABEL: Record<ProofKind, string> = {
  ui: "Screenshot",
  behaviour_or_data: "Test",
  command: "Command",
  none: "You",
};

const heading = "font-mono text-xs uppercase tracking-widest";

/** What the plan names as one criterion's proof, in words. */
function ProofOf({ link }: { link: CriterionPlan }) {
  if (link.proof === "none") return <>You look at it at review{link.expect ? `: ${link.expect}` : ""}</>;
  if (link.proof === "command")
    return (
      <>
        Command: <code className="break-all font-mono text-xs">{link.command}</code>
        {link.expect ? `. It must show: ${link.expect}` : ""}
      </>
    );
  if (link.proof === "behaviour_or_data")
    return link.test_file ? (
      <>
        Test: {link.test_name ? `"${link.test_name}" in ` : ""}
        <code className="break-all font-mono text-xs">{link.test_file}</code>
      </>
    ) : (
      <>The tests this card adds</>
    );
  const page = [link.recipe, link.page].filter(Boolean).join(" ");
  return <>Screenshot{page ? `: ${page}` : ""}</>;
}

const list = new Intl.ListFormat("en", { type: "conjunction" });

/** One Ticket of a split: what it builds, what it waits for, its criteria and what proves each. */
function PartOfSplit({ part, place }: { part: ChildDraft; place: number }) {
  const after = waitsFor(part, place);
  const decisions = part.decisions ?? [];
  return (
    <li>
      <span className="font-medium">
        <Markdown inline text={part.title} />
      </span>
      {part.codebase && <span className="ml-2 font-mono text-xs uppercase text-muted-foreground">in {part.codebase}</span>}
      {after.length > 0 && <span className="ml-2 text-xs text-muted-foreground">after {list.format(after.map(String))}</span>}
      {part.text && <Markdown text={part.text} />}
      <ul className="mt-1 list-disc pl-5">
        {part.criteria.map((c, i) => {
          const proof = part.proof?.find((p) => p.number === i + 1);
          return (
            <li key={i}>
              <Markdown inline text={c} />
              {proof && (
                <p className="text-muted-foreground">
                  <ProofOf link={proof} />
                </p>
              )}
            </li>
          );
        })}
        {decisions.map((d, i) => (
          <li key={`decision-${i}`}>
            Decision: <Markdown inline text={d} />
          </li>
        ))}
      </ul>
    </li>
  );
}

/** Where the plan says the card is built, and why. Changeable here until approval; undecided asks for a pick. */
function PlanCodebaseRow({ page, changeable }: { page: Page; changeable: boolean }) {
  const actions = useActions();
  const [all, setAll] = useState<Codebase[]>([]);
  useEffect(() => {
    void engine.codebases().then(setAll);
  }, []);
  const where = page.plan_codebase;
  if (!where) return null;
  const undecided = where.codebase === null;
  return (
    <div>
      <h4 className={cn(heading, "mb-1 text-muted-foreground")}>Built in</h4>
      {changeable ? (
        <Select value={where.codebase?.folder ?? ""} onValueChange={(folder) => void actions.setCardCodebase(page.card.id, folder)}>
          <SelectTrigger aria-label="Codebase the card is built in" className="h-8 w-40">
            <SelectValue placeholder="Pick a Codebase" />
          </SelectTrigger>
          <SelectContent>
            {all.map((c) => (
              <SelectItem key={c.folder} value={c.folder}>
                {c.name}
              </SelectItem>
            ))}
          </SelectContent>
        </Select>
      ) : (
        <p className="text-sm font-medium">{where.codebase?.name}</p>
      )}
      <p className={cn("mt-1 text-sm", undecided ? "text-status-warning-fg" : "text-muted-foreground")}>
        {undecided ? "The plan could not tell which Codebase owns this. " : ""}
        {where.reason}
        {undecided && changeable ? " Pick one to approve the plan." : ""}
      </p>
    </div>
  );
}

/** The plan as a document: summary, what proves each criterion and PR grouping. Approving it is `PlanDecision`. */
export function PlanPanel({ page }: { page: Page }) {
  const { card, plan } = page;
  const actions = useActions();
  const stage = useBoard().stage(card);
  const [busy, setBusy] = useState(false);
  const [asWritten, setAsWritten] = useState<ProofKind[]>([]);

  // A Ticket (or an idea that came with criteria) can be built from what it says, unplanned.
  const canSkip =
    (stage === "inbox" || stage === "planning") &&
    (card.kind === "ticket" || card.kind === "idea") &&
    card.status !== "running" &&
    page.criteria.length > 0;

  if (!plan && stage !== "planning" && !canSkip) return null;

  const planning = stage === "planning";
  const waiting = plan?.state === "proposed" && planning;
  const split = plan?.split ?? [];
  const decisions = plan?.decisions ?? [];
  const links = plan?.criteria ?? [];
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
            {plan.state === "proposed" ? "Waiting for you" : plan.state === "approved" ? "Approved" : "Denied"}
          </Badge>
        )}
      </div>

      {plan ? (
        <>
          <Markdown text={plan.summary || "Approved as written: the ticket itself is the plan."} />
          {decisions.length > 0 && (
            <div>
              <h4 className={cn(heading, "mb-1 text-muted-foreground")}>{waiting ? "Decisions you approve with it" : "Decisions"}</h4>
              <ul className="list-disc pl-5 text-sm">
                {decisions.map((d, i) => (
                  <li key={i}>
                    <Markdown inline text={d} />
                  </li>
                ))}
              </ul>
            </div>
          )}
          {split.length > 0 && (
            <div>
              <h4 className={cn(heading, "mb-1 text-muted-foreground")}>{split.some((t) => t.codebase) ? "Needs several Codebases: these tickets, in this order" : "Too big for one run: split into"}</h4>
              <ol className="flex list-decimal flex-col gap-3 pl-5 text-sm">
                {split.map((t, i) => (
                  <PartOfSplit key={i} part={t} place={i + 1} />
                ))}
              </ol>
            </div>
          )}
          {split.length === 0 && <PlanCodebaseRow page={page} changeable={waiting} />}
          {links.length > 0 && (
            <div>
              <h4 className={cn(heading, "mb-1 text-muted-foreground")}>What proves each criterion</h4>
              <ul className="flex flex-col gap-2 text-sm">
                {links.map((l) => (
                  <li key={l.number} className="flex items-start justify-between gap-3">
                    <div className="min-w-0">
                      <p>
                        {l.number}. <Markdown inline text={page.criteria.find((c) => c.number === l.number)?.text ?? ""} />
                      </p>
                      <p className="text-muted-foreground">
                        <ProofOf link={l} />
                      </p>
                    </div>
                    {waiting && l.proof !== "none" && (
                      <Button size="sm" variant="ghost" className="h-7 shrink-0 px-2" aria-label={`I will judge criterion ${l.number}`} onClick={() => void actions.judgeMyself(card.id, l.number)}>
                        I will judge it
                      </Button>
                    )}
                  </li>
                ))}
              </ul>
            </div>
          )}
          <div className={cn("grid gap-3 sm:grid-cols-2", split.length > 0 && "hidden")}>
            <div className={cn(links.length > 0 && "hidden")}>
              <h4 className={cn(heading, "mb-1 text-muted-foreground")}>Proof</h4>
              <ul className="flex flex-wrap gap-1" aria-label="Proof">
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
                  ? "Gets its own pull request."
                  : `Shares one pull request with ${others.map(cardRef).join(", ")}.`}
              </p>
            </div>
          </div>
          {plan.notes.length > 0 && (
            <div>
              <h4 className={cn(heading, "mb-1 text-muted-foreground")}>Your notes so far</h4>
              <ul className="list-disc pl-5 text-sm">
                {plan.notes.map((n, i) => (
                  <li key={i}>
                    <Markdown inline text={n} />
                  </li>
                ))}
              </ul>
            </div>
          )}
        </>
      ) : planning && (
        <p className="text-sm text-muted-foreground">
          No plan yet. The planning agent reads the repo and proposes the steps, what proves each criterion and which tickets share
          a pull request.
        </p>
      )}

      {planning && card.kind !== "spec" && card.status !== "running" && !waiting && (
        <Button size="sm" variant="outline" className="self-start" disabled={busy} onClick={() => void run(() => actions.planCard(card.id))}>
          {plan ? <RotateCcw /> : <ClipboardList />}
          {plan ? "Plan again" : "Draft a plan"}
        </Button>
      )}
      {canSkip && plan?.state !== "approved" && (
        <div className="flex flex-col gap-2 border-t pt-3">
          <p className="text-sm text-muted-foreground">
            Already complete? Build it as written, with no planning run. Pick any Proof to capture; you judge each
            criterion at review.
          </p>
          <div className="flex flex-wrap items-center gap-2">
            {(["ui", "behaviour_or_data"] as const).map((k) => (
              <Button
                key={k}
                size="sm"
                variant={asWritten.includes(k) ? "secondary" : "ghost"}
                aria-pressed={asWritten.includes(k)}
                onClick={() => setAsWritten((v) => (v.includes(k) ? v.filter((x) => x !== k) : [...v, k]))}
              >
                {asWritten.includes(k) && <Check />} {PROOF_LABEL[k]}
              </Button>
            ))}
            <Button size="sm" variant={waiting ? "outline" : "default"} disabled={busy} onClick={() => void run(() => actions.approveAsWritten(card.id, asWritten))}>
              {asWritten.length === 0 ? "Build as written, no Proof" : "Build as written"}
            </Button>
          </div>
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

/** A proposed plan waiting for you: Approve, or Deny with a note. Pinned above the card. */
export function PlanDecision({ page }: { page: Page }) {
  const { card, plan } = page;
  const actions = useActions();
  const stage = useBoard().stage(card);
  const [busy, setBusy] = useState(false);
  const [denying, setDenying] = useState(false);
  if (stage !== "planning" || plan?.state !== "proposed") return null;
  const split = plan.split ?? [];
  const all = plansItsParts(split);
  return (
    <section aria-label="Plan approval" className="flex flex-col gap-3 rounded-lg border border-status-warning-border bg-status-warning-muted px-4 py-3">
      <div className="flex flex-wrap items-center justify-between gap-3">
        <div className="flex min-w-0 flex-1 basis-80 flex-col gap-0.5">
          <h3 className="flex items-center gap-2 text-sm font-medium">
            <Hand className="size-4 text-status-warning-fg" aria-hidden />
            The plan is waiting for you
          </h3>
          <p className="text-sm">
            {all
              ? `Approving creates these ${split.length} tickets and builds each when the ones it waits for are done, with no more plans to approve.`
              : split.length > 0
              ? "Approving creates these as sub-issues waiting for a plan, and this card is done when they are."
              : "Approving sends the card on to be built, and proved as the plan says."}{" "}
            Denying keeps it where it is; the next plan is written with your note.
          </p>
        </div>
        <div className="flex flex-wrap items-center gap-2">
          <Button
            size="sm"
            disabled={busy || (split.length === 0 && page.plan_codebase?.codebase === null) || page.plan_try?.trying || (page.plan_try?.stops.length ?? 0) > 0}
            onClick={async () => {
              setBusy(true);
              await actions.approvePlan(card.id);
              setBusy(false);
            }}
          >
            <Check /> {all ? `Approve all ${split.length} tickets` : split.length > 0 ? "Create these tickets" : "Approve plan"}
          </Button>
          {!denying && (
            <Button size="sm" variant="outline" onClick={() => setDenying(true)}>
              Deny with a note
            </Button>
          )}
        </div>
      </div>
      <PlanTry page={page} />
      {denying && (
        <NoteDecision
          id={`plan-deny-${card.id}`}
          label="Why deny this plan?"
          placeholder="For example: split the migration into its own ticket"
          confirm="Deny"
          onSubmit={async (note) => {
            const ok = await actions.denyPlan(card.id, note);
            if (ok) setDenying(false);
            return ok;
          }}
          onCancel={() => setDenying(false)}
        />
      )}
    </section>
  );
}
