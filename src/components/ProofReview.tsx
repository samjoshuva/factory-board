import { useEffect, useState } from "react";
import { ExternalLink, ShieldAlert } from "lucide-react";
import { ResultBadge } from "@/components/ProvingPanel";
import { Button } from "@/components/ui/button";
import { Dialog, DialogContent, DialogDescription, DialogTitle } from "@/components/ui/dialog";
import { Skeleton } from "@/components/ui/skeleton";
import { CardNumber, cardRef } from "@/components/card-bits";
import { engine, type CardPage, type CheckResult, type CriterionState } from "@/lib/engine";
import { latestRun, shotPairs, verdictLine, verdictOf, type Note } from "@/lib/proof";
import { useCardPages } from "@/lib/useCardPage";
import { cn } from "@/lib/utils";

const heading = "font-mono text-xs uppercase tracking-widest text-muted-foreground";

const CRITERION: Record<CriterionState, { label: string; tone: string }> = {
  proved: { label: "Proved", tone: "text-status-success-fg" },
  unproved: { label: "Unproved", tone: "text-status-danger-fg" },
  pending: { label: "Pending", tone: "text-status-warning-fg" },
  not_applicable: { label: "Not applicable", tone: "text-muted-foreground" },
};

/** The proof of every ticket a Review card carries, with its verdict. */
export function useProof(page: CardPage, enabled = true) {
  const { pages, unread, loading } = useCardPages(enabled && page.card.kind === "review" ? page.carries.map((c) => c.id) : []);
  return { tickets: pages, loading, verdict: verdictOf(pages, unread) };
}

export function NoteList({ notes, className }: { notes: Note[]; className?: string }) {
  return (
    <ul className={cn("flex flex-col gap-1 text-sm", className)}>
      {notes.map((n, i) => (
        <li key={i} className="flex gap-2">
          <CardNumber id={n.ticket} className="shrink-0 pt-0.5" />
          <span className="min-w-0 break-words">{n.text}</span>
        </li>
      ))}
    </ul>
  );
}

function Shot({ card, run, file, label, missing }: { card: number; run: number; file: string | null; label: string; missing: string }) {
  const [url, setUrl] = useState<string | null>(null);
  const [failed, setFailed] = useState(false);
  const [open, setOpen] = useState(false);
  useEffect(() => {
    if (!file) return;
    let made: string | null = null;
    let live = true;
    setFailed(false);
    engine.proofBytes(card, run, file).then(
      (bytes) => {
        if (!live) return;
        if (!bytes) return setFailed(true);
        made = URL.createObjectURL(new Blob([new Uint8Array(bytes)], { type: "image/png" }));
        setUrl(made);
      },
      () => live && setFailed(true),
    );
    return () => {
      live = false;
      if (made) URL.revokeObjectURL(made);
      setUrl(null);
    };
  }, [card, run, file]);

  const note = !file ? missing : failed ? "This image could not be read from the proof folder." : null;
  return (
    <figure className="flex min-w-0 flex-col gap-1">
      <figcaption className="text-xs font-medium">{label.split(", ").pop()}</figcaption>
      {note ? (
        <p className="rounded-md border border-dashed p-3 text-sm text-muted-foreground">{note}</p>
      ) : url ? (
        <button type="button" onClick={() => setOpen(true)} aria-label={`Open full size: ${label}`} className="self-start rounded-md border bg-muted ring-offset-background focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring focus-visible:ring-offset-2">
          <img src={url} alt={label} className="max-h-[28rem] w-auto max-w-full rounded-md" />
        </button>
      ) : (
        <Skeleton className="aspect-video w-full" />
      )}
      <Dialog open={open} onOpenChange={setOpen}>
        <DialogContent className="max-h-[94vh] w-[96vw] max-w-[1600px] overflow-auto max-[768px]:max-w-none">
          <DialogTitle>{label}</DialogTitle>
          <DialogDescription className="sr-only">Screenshot at full size. Press Escape to go back.</DialogDescription>
          {url && <img src={url} alt={label} className="mx-auto h-auto max-w-full" />}
        </DialogContent>
      </Dialog>
    </figure>
  );
}

/** Passed results fold into one line; anything else stays open with its words. */
function Results({ what, items }: { what: string; items: { name: string; status: CheckResult["status"]; detail: string; log?: string }[] }) {
  const passed = items.filter((i) => i.status === "passed");
  const rest = items.filter((i) => i.status !== "passed");
  const row = (i: (typeof items)[number]) => (
    <li key={i.name} className="flex flex-col gap-1 py-1">
      <div className="flex flex-wrap items-center gap-2 text-sm">
        <ResultBadge status={i.status} />
        <span className="font-medium">{i.name}</span>
        <span className="min-w-0 break-all text-muted-foreground">{i.detail}</span>
      </div>
      {i.log && i.status !== "passed" && <pre className="max-h-48 overflow-auto rounded-md bg-muted p-2 font-mono text-xs">{i.log}</pre>}
    </li>
  );
  if (items.length === 0) return null;
  return (
    <div>
      {rest.length > 0 && <ul>{rest.map(row)}</ul>}
      {passed.length > 0 && (
        <details>
          <summary className="cursor-pointer py-1 text-sm text-muted-foreground">
            {passed.length} {what}
            {passed.length === 1 ? "" : "s"} passed
          </summary>
          <ul>{passed.map(row)}</ul>
        </details>
      )}
    </div>
  );
}

function TicketProof({ page, onOpenCard }: { page: CardPage; onOpenCard: (id: number) => void }) {
  const { card, criteria } = page;
  const run = latestRun(page);
  const pairs = run ? shotPairs(run.number, run.proofs) : [];
  const others = run?.proofs.filter((p) => !p.files.some((f) => f.endsWith(".png"))) ?? [];
  const earlier = (page.proving?.runs.length ?? 0) - 1;
  return (
    <article aria-label={`Proof for ${cardRef(card.id)}`} className="flex flex-col gap-3 border-t pt-4">
      <div className="flex flex-wrap items-center gap-2">
        <CardNumber id={card.id} />
        <h4 className="min-w-0 flex-1 text-sm font-medium">{card.title}</h4>
        <Button variant="ghost" size="sm" aria-label={`Open ${cardRef(card.id)}`} onClick={() => onOpenCard(card.id)}>
          {earlier > 0 ? `Open, with ${earlier} earlier ${earlier === 1 ? "run" : "runs"}` : "Open"}
        </Button>
      </div>
      {criteria.length > 0 && (
        <ul className="flex flex-col gap-1 text-sm">
          {criteria.map((c) => (
            <li key={c.number} className="flex flex-wrap items-baseline gap-x-2">
              <span className={cn("w-24 shrink-0 text-xs font-medium", CRITERION[c.state].tone)}>{CRITERION[c.state].label}</span>
              <span className="min-w-0 flex-1 basis-64 break-words">{c.text}</span>
              {c.evidence && /^https?:\/\//.test(c.evidence) && (
                <a href={c.evidence} target="_blank" rel="noreferrer" aria-label={`Evidence for criterion ${c.number}`} className="inline-flex items-center gap-1 py-1 text-xs underline underline-offset-4">
                  Evidence <ExternalLink className="size-3" aria-hidden />
                </a>
              )}
            </li>
          ))}
        </ul>
      )}
      {run && pairs.length > 0 && (
        <ul className="flex flex-col gap-4">
          {pairs.map((p) => (
            <li key={`${p.name} ${p.theme}`} className="flex flex-col gap-1">
              <p className="text-sm text-muted-foreground">
                {p.name}, {p.theme}
              </p>
              <div className="grid gap-3 sm:grid-cols-2">
                <Shot card={card.id} run={run.number} file={p.before} label={`${p.name}, ${p.theme}, Before`} missing={p.summary} />
                <Shot card={card.id} run={run.number} file={p.after} label={`${p.name}, ${p.theme}, After`} missing={p.summary} />
              </div>
            </li>
          ))}
        </ul>
      )}
      {run ? (
        <div className="flex flex-col gap-1">
          <Results what="proof" items={others.map((p) => ({ name: p.name, status: p.status, detail: p.summary }))} />
          <Results what="check" items={run.checks.map((c) => ({ name: c.name, status: c.status, detail: c.command, log: c.log_tail }))} />
          <Results what="checklist item" items={run.checklist.map((c) => ({ name: c.item, status: c.status, detail: c.overridden ? `Overridden by you: ${c.overridden.note}` : c.reason }))} />
        </div>
      ) : (
        <p className="text-sm text-muted-foreground">Nothing was checked on this ticket.</p>
      )}
    </article>
  );
}

/** What you read before merging: the verdict, the gaps by name, then each ticket's evidence. */
export function ProofReview({ page, onOpenCard }: { page: CardPage; onOpenCard: (id: number) => void }) {
  const { tickets, verdict, loading } = useProof(page);
  const pr = page.pull_request;
  return (
    <section aria-label="Proof" className="flex flex-col gap-4 rounded-lg border bg-card p-4 shadow-card">
      <div className="flex flex-wrap items-center justify-between gap-2">
        <h3 className={heading}>Proof</h3>
        {pr && (
          <a href={pr.url} target="_blank" rel="noreferrer" className="inline-flex items-center gap-1 py-1 text-sm underline underline-offset-4">
            Pull request #{pr.number} <ExternalLink className="size-3" aria-hidden />
          </a>
        )}
      </div>
      {page.carries.length === 0 ? (
        <p className="text-sm text-muted-foreground">This review card carries no tickets yet, so there is no proof to show.</p>
      ) : loading ? (
        <div role="status" className="flex flex-col gap-2">
          <span className="sr-only">Reading the proof.</span>
          <Skeleton className="h-5 w-64" />
          <Skeleton className="h-24 w-full" />
        </div>
      ) : (
        <>
          <p className="text-lg font-semibold">{verdictLine(verdict)}</p>
          {verdict.gaps.length > 0 && (
            <div className="flex flex-col gap-2 rounded-md border border-status-warning-border bg-status-warning-muted p-3">
              <p className="flex items-center gap-2 text-sm font-medium text-status-warning-fg">
                <ShieldAlert className="size-4" aria-hidden />
                Not proved
              </p>
              <NoteList notes={verdict.gaps} />
            </div>
          )}
          {verdict.overrides.length > 0 && (
            <div className="flex flex-col gap-1">
              <p className="text-sm font-medium">Your overrides</p>
              <NoteList notes={verdict.overrides} />
            </div>
          )}
          {tickets.map((t) => (
            <TicketProof key={t.card.id} page={t} onOpenCard={onOpenCard} />
          ))}
        </>
      )}
    </section>
  );
}
