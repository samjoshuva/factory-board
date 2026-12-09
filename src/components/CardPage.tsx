import { useCallback, useEffect, useState } from "react";
import { ExternalLink, Send } from "lucide-react";
import { Badge } from "@/components/ui/badge";
import { Button } from "@/components/ui/button";
import { Label } from "@/components/ui/label";
import { Skeleton } from "@/components/ui/skeleton";
import { Textarea } from "@/components/ui/textarea";
import { cn } from "@/lib/utils";
import {
  engine,
  type CardPage as Page,
  type Criterion,
  type CriterionState,
  type TimelineEntry,
} from "@/lib/engine";

const STATES: { value: CriterionState; label: string; tone: string }[] = [
  { value: "pending", label: "Pending", tone: "bg-muted text-muted-foreground" },
  { value: "proved", label: "Proved", tone: "bg-status-success-muted text-status-success-fg" },
  { value: "unproved", label: "Unproved", tone: "bg-status-danger-muted text-status-danger-fg" },
  { value: "not_applicable", label: "Not applicable", tone: "bg-status-info-muted text-status-info-fg" },
];

const KIND_LABEL: Record<string, string> = {
  moved: "Moved",
  move_refused: "Refused",
  captured: "Captured",
  imported: "Imported",
  promoted: "Promoted",
  comment: "Comment",
  criterion_updated: "Criterion",
  comments_delivered: "Delivered",
};

function when(at: number) {
  return new Date(at * 1000).toLocaleString(undefined, { dateStyle: "medium", timeStyle: "short" });
}

function isLink(text: string) {
  return /^https?:\/\//.test(text);
}

function CriterionRow({
  c,
  onChange,
}: {
  c: Criterion;
  onChange: (number: number, state: CriterionState, evidence: string | null) => void;
}) {
  const [evidence, setEvidence] = useState(c.evidence ?? "");
  const tone = STATES.find((s) => s.value === c.state)?.tone ?? "";
  return (
    <li className="flex flex-col gap-2 py-3">
      <div className="flex items-start gap-2 text-sm">
        <span className="font-mono text-xs text-muted-foreground">{c.number}.</span>
        <span className="flex-1">{c.text}</span>
        <Badge variant="outline" className={cn("border-transparent", tone)}>
          {STATES.find((s) => s.value === c.state)?.label}
        </Badge>
      </div>
      <div className="flex flex-wrap items-center gap-2 pl-5">
        <select
          aria-label={`State of criterion ${c.number}`}
          value={c.state}
          onChange={(e) => onChange(c.number, e.target.value as CriterionState, evidence || null)}
          className="h-8 rounded-md border border-input bg-background px-2 text-sm"
        >
          {STATES.map((s) => (
            <option key={s.value} value={s.value}>
              {s.label}
            </option>
          ))}
        </select>
        <input
          aria-label={`Evidence link for criterion ${c.number}`}
          placeholder="Evidence link"
          value={evidence}
          onChange={(e) => setEvidence(e.target.value)}
          onBlur={() => evidence !== (c.evidence ?? "") && onChange(c.number, c.state, evidence || null)}
          className="h-8 min-w-0 flex-1 rounded-md border border-input bg-background px-2 text-sm placeholder:text-muted-foreground"
        />
        {c.evidence && isLink(c.evidence) && (
          <a
            href={c.evidence}
            target="_blank"
            rel="noreferrer"
            className="inline-flex items-center gap-1 text-sm text-primary underline-offset-4 hover:underline"
          >
            Open evidence <ExternalLink className="size-3" />
          </a>
        )}
      </div>
    </li>
  );
}

function Entry({ e }: { e: TimelineEntry }) {
  return (
    <li className="flex gap-3 py-2 text-sm">
      <span className="w-24 shrink-0 font-mono text-xs uppercase tracking-wider text-muted-foreground">
        {KIND_LABEL[e.kind.type] ?? e.kind.type}
      </span>
      <div className="flex-1">
        <p className="whitespace-pre-wrap">{e.text}</p>
        <p className="font-mono text-xs text-muted-foreground">
          {when(e.at)}
          {e.kind.type === "comment" && (e.delivered ? " · passed to the agent" : " · waiting for the next run")}
        </p>
      </div>
    </li>
  );
}

const heading = "mb-2 font-mono text-xs uppercase tracking-wider text-muted-foreground";

export function CardPage({ cardId }: { cardId: number }) {
  const [page, setPage] = useState<Page | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [text, setText] = useState("");
  const [sending, setSending] = useState(false);

  const load = useCallback(async () => {
    try {
      setPage(await engine.cardPage(cardId));
      setError(null);
    } catch (e) {
      setError(`Could not open this card: ${String(e)}. Sync the board and select it again.`);
    }
  }, [cardId]);

  useEffect(() => {
    setPage(null);
    void load();
  }, [load]);

  const send = async (e: React.FormEvent) => {
    e.preventDefault();
    if (!text.trim() || sending) return;
    setSending(true);
    try {
      await engine.addComment(cardId, text);
      setText("");
      await load();
    } catch (err) {
      setError(`Could not send the comment: ${String(err)}. Your text is still in the box; try again.`);
    } finally {
      setSending(false);
    }
  };

  const setCriterion = async (n: number, state: CriterionState, evidence: string | null) => {
    try {
      await engine.setCriterion(cardId, n, state, evidence);
      await load();
    } catch (err) {
      setError(`Could not update criterion ${n}: ${String(err)}. Try again.`);
    }
  };

  if (error && !page) {
    return (
      <div role="alert" className="mt-4 rounded-md bg-status-danger-muted p-3 text-sm text-status-danger-fg">
        <p>{error}</p>
        <Button variant="outline" size="sm" className="mt-2" onClick={() => void load()}>
          Try again
        </Button>
      </div>
    );
  }

  if (!page) {
    return (
      <div className="mt-4 flex flex-col gap-3" role="status" aria-label="Loading card">
        <Skeleton className="h-4 w-1/3" />
        <Skeleton className="h-16 w-full" />
        <Skeleton className="h-24 w-full" />
        <span className="sr-only">Loading the card. It appears in a moment.</span>
      </div>
    );
  }

  const { card } = page;
  return (
    <div className="mt-4 flex flex-col gap-6" aria-label="Card page">
      {error && (
        <p role="alert" className="rounded-md bg-status-danger-muted p-3 text-sm text-status-danger-fg">
          {error}
        </p>
      )}
      <dl className="grid grid-cols-3 gap-2 text-sm">
        {[
          ["Kind", card.kind],
          ["Phase", card.phase],
          ["Status", card.status.replace("_", " ")],
        ].map(([k, v]) => (
          <div key={k}>
            <dt className="font-mono text-xs uppercase tracking-wider text-muted-foreground">{k}</dt>
            <dd className="capitalize">{v}</dd>
          </div>
        ))}
      </dl>

      {card.kind === "review" && (
        <section aria-label="Tickets carried">
          <h3 className={heading}>Tickets carried ({page.carries.length})</h3>
          {page.carries.length === 0 ? (
            <p className="text-sm text-muted-foreground">
              This review card carries no tickets yet. They appear here once the pull request lists them.
            </p>
          ) : (
            <ul className="divide-y">
              {page.carries.map((t) => (
                <li key={t.id} className="flex items-baseline gap-2 py-2 text-sm">
                  <span className="font-mono text-xs text-muted-foreground">#{t.id}</span>
                  <span className="flex-1 truncate">{t.title}</span>
                  <span className="font-mono text-xs text-muted-foreground">{t.phase}</span>
                </li>
              ))}
            </ul>
          )}
        </section>
      )}

      <section aria-label="Acceptance criteria">
        <h3 className={heading}>Acceptance criteria</h3>
        {page.criteria.length === 0 ? (
          <p className="text-sm text-muted-foreground">
            {card.kind === "idea"
              ? "An idea has no criteria yet. Write them above and promote it to a ticket."
              : "No numbered criteria were found in the issue. Add an Acceptance criteria list to the issue body and sync."}
          </p>
        ) : (
          <ul className="divide-y">
            {page.criteria.map((c) => (
              <CriterionRow key={`${c.number}-${c.state}-${c.evidence ?? ""}`} c={c} onChange={setCriterion} />
            ))}
          </ul>
        )}
      </section>

      <section aria-label="Timeline">
        <h3 className={heading}>Timeline</h3>
        {page.timeline.length === 0 ? (
          <p className="text-sm text-muted-foreground">
            Nothing has happened on this card yet. Comments, criterion changes and agent runs show up here.
          </p>
        ) : (
          <ol className="divide-y">
            {page.timeline.map((e, i) => (
              <Entry key={i} e={e} />
            ))}
          </ol>
        )}
      </section>

      <form onSubmit={send} className="flex flex-col gap-2" aria-label="Comment">
        <Label htmlFor={`comment-${card.id}`}>Send an update or instruction</Label>
        <Textarea
          id={`comment-${card.id}`}
          placeholder="Tell the agent what changed or what to do next"
          value={text}
          onChange={(e) => setText(e.target.value)}
        />
        <p className="text-xs text-muted-foreground">
          {page.pending_comments.length > 0
            ? `${page.pending_comments.length} comment(s) will be passed to the agent on its next run.`
            : "Recorded on the timeline and passed to the agent on its next run."}
        </p>
        <Button type="submit" className="self-start" disabled={!text.trim() || sending}>
          <Send /> Send comment
        </Button>
      </form>
    </div>
  );
}
