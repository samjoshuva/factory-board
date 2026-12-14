import { cardRef } from "@/lib/engine";
import { Markdown } from "@/components/Markdown";
import { GATE_LABEL } from "@/components/ApprovalPanel";
import { PROOF_LABEL } from "@/components/PlanPanel";
import type { Stage } from "@/lib/board";
import type { Card, CardPage, Plan } from "@/lib/engine";

/** Long content scrolls inside this box, so one row cannot take over the page. */
const box = "max-h-48 overflow-auto rounded-md bg-muted px-3 py-2 font-mono text-xs text-foreground";

function PlanSummary({ cardId, plan }: { cardId: number; plan: Plan }) {
  const split = plan.split ?? [];
  const others = plan.pr_group.filter((id) => id !== cardId);
  const recipes = (plan.criteria ?? []).filter((c) => c.recipe || c.page);
  return (
    <>
      <Markdown text={plan.summary || "No summary was written."} />
      {split.length > 0 ? (
        <div className="text-sm">
          <p className="font-medium">Approving creates these tickets:</p>
          <ol className="list-decimal pl-5">
            {split.map((t) => (
              <li key={t.title}>
                <Markdown inline text={t.title} />
                <span className="text-muted-foreground">
                  : <Markdown inline text={t.criteria.join("; ")} />
                </span>
              </li>
            ))}
          </ol>
        </div>
      ) : (
        <p className="text-xs text-muted-foreground">
          Proof: {plan.proof_kinds.map((k) => PROOF_LABEL[k]).join(", ") || "none"}.{" "}
          {others.length === 0 ? "Gets its own pull request." : `Shares one pull request with ${others.map(cardRef).join(", ")}.`}
        </p>
      )}
      {recipes.length > 0 && (
        <ul className={box}>
          {recipes.map((c) => (
            <li key={c.number} className="break-all">
              {c.number}. {[c.recipe, c.page].filter(Boolean).join(" ")}
            </li>
          ))}
        </ul>
      )}
    </>
  );
}

/**
 * What a row's approve button approves, shown on the row: the blocked action, the plan, or the
 * gated paths. Nothing here depends on density; an approval never hides its subject.
 */
export function RowEvidence({ card, page, stage }: { card: Card; page: CardPage; stage: Stage }) {
  const pending = page.pending_approval;
  const plan = !pending && stage === "planning" && page.plan?.state === "proposed" ? page.plan : null;
  const paths = !pending && stage === "review" && !page.merge_gate_approved ? page.gated_paths : [];
  if (!pending && !plan && paths.length === 0) return null;
  return (
    <div role="group" aria-label={`What you would approve on ${cardRef(card.id)}`} className="flex flex-col gap-2 px-3 pb-3 pl-[3.75rem]">
      {pending && (
        <>
          <p className="max-w-[75ch] text-sm">
            {pending.gate && <span className="font-medium">{GATE_LABEL[pending.gate]}. </span>}
            {pending.explanation}
          </p>
          <pre tabIndex={0} aria-label="Blocked action" className={`${box} whitespace-pre-wrap break-all`}>
            {pending.action}
          </pre>
          <p className="text-xs text-muted-foreground">
            Once lets this one action through. For this card lets every action under this gate through until the card is done.
          </p>
        </>
      )}
      {plan && <PlanSummary cardId={card.id} plan={plan} />}
      {paths.length > 0 && (
        <>
          <p className="text-sm">These files are on gated paths:</p>
          <ul tabIndex={0} aria-label="Gated paths" className={box}>
            {paths.map((g) => (
              <li key={g.path} className="break-all">
                {g.path}
              </li>
            ))}
          </ul>
        </>
      )}
    </div>
  );
}
