import { ImageViewer } from "@/components/ImageViewer";
import { Markdown } from "@/components/Markdown";
import { useEffect, useId, useState, type ReactNode } from "react";
import { CheckCircle2, CircleSlash, HelpCircle, SearchCheck, XCircle } from "lucide-react";
import { Badge } from "@/components/ui/badge";
import { Button } from "@/components/ui/button";
import { SendAnywayConfirm } from "@/components/Decisions";
import { useActions } from "@/lib/actions";
import { useBoard } from "@/lib/board";
import { cn } from "@/lib/utils";
import { Composer } from "@/components/ui/composer";
import { engine, type CardPage, type CheckResult, type ChecklistResult, type CriterionJudgement, type ChecklistOverride, type FailureClass, type ResultStatus, type CriterionVerdict, type Review } from "@/lib/engine";

const TONE: Record<ResultStatus, string> = {
  passed: "bg-status-success-muted text-status-success-fg",
  failed: "bg-status-danger-muted text-status-danger-fg",
  skipped: "bg-muted text-muted-foreground",
};

const ICON = { passed: CheckCircle2, failed: XCircle, skipped: CircleSlash };

export function ResultBadge({ status }: { status: ResultStatus }) {
  const Icon = ICON[status];
  return (
    <Badge variant="outline" className={cn("gap-1 border-transparent capitalize", TONE[status])}>
      <Icon className="size-3" aria-hidden />
      {status}
    </Badge>
  );
}

/** Whether the work or the environment failed. Only shown for a failure that says. */
export function FailureBadge({ failure }: { failure?: FailureClass | null }) {
  if (!failure) return null;
  const environment = failure === "environment";
  return (
    <Badge
      variant="outline"
      className={cn("border-transparent", environment ? "bg-status-warning-muted text-status-warning-fg" : "bg-muted text-muted-foreground")}
      title={environment ? "The machine or the project file, not the work. No retry was spent." : "The work did not pass. This spent a retry."}
    >
      {environment ? "Environment" : "Wrong result"}
    </Badge>
  );
}

/** A stored PNG from the proof folder, fetched through the engine. */
function ProofImage({ card, run, link }: { card: number; run: number; link: string }) {
  const [url, setUrl] = useState<string | null>(null);
  const name = link.split(`run-${run}/`)[1] ?? "";
  useEffect(() => {
    let made: string | null = null;
    let live = true;
    engine
      .proofBytes(card, run, name)
      .then((bytes) => {
        if (!live || !bytes) return;
        made = URL.createObjectURL(new Blob([new Uint8Array(bytes)], { type: "image/png" }));
        setUrl(made);
      })
      .catch(() => undefined);
    return () => {
      live = false;
      if (made) URL.revokeObjectURL(made);
    };
  }, [card, run, name]);
  const label = name.replace(/^ui\//, "").replace(/\.png$/, "").replace(/-/g, " ");
  return (
    <figure className="flex w-28 flex-col gap-1">
      {url ? (
        <ImageViewer src={url} label={label} className="rounded-md">
          <img src={url} alt={label} className="w-full rounded-md border" />
        </ImageViewer>
      ) : (
        <div className="aspect-[9/19] w-full rounded-md border bg-muted" aria-hidden />
      )}
      <figcaption className="font-mono text-xs uppercase tracking-wider text-muted-foreground">{label}</figcaption>
    </figure>
  );
}

/** One Check: status, command and its log (the end of it, with the full file on request). */
function CheckRow({ card, run, c }: { card: number; run: number; c: CheckResult }) {
  const [full, setFull] = useState<string | null>(null);
  const loadFull = async () => {
    try {
      setFull((await engine.proofText(card, run, c.log.split(`run-${run}/`)[1] ?? "")) ?? "The log file is missing.");
    } catch (err) {
      setFull(`Could not open the log: ${String(err)}`);
    }
  };
  return (
    <li className="flex flex-col gap-1 py-2 text-sm">
      <div className="flex flex-wrap items-center gap-2">
        <ResultBadge status={c.status} />
        <span className="font-medium">{c.name}</span>
        <code className="truncate font-mono text-xs text-muted-foreground">{c.command}</code>
      </div>
      {c.log_tail && (
        <details>
          <summary className="cursor-pointer text-xs text-muted-foreground">Log</summary>
          <pre className="mt-1 max-h-64 overflow-auto rounded-md bg-muted p-2 font-mono text-xs">{full ?? c.log_tail}</pre>
          {c.log && full === null && (
            <Button variant="link" size="sm" className="px-0" onClick={() => void loadFull()}>
              Show the full log
            </Button>
          )}
        </details>
      )}
    </li>
  );
}

/** One judged thing on a run: what was found, and a person's override with a note. */
function Overridable({
  heading,
  children,
  overridden,
  canOverride,
  placeholder,
  noteLabel,
  onOverride,
}: {
  heading: ReactNode;
  children: ReactNode;
  overridden?: ChecklistOverride | null;
  canOverride: boolean;
  placeholder: string;
  noteLabel: string;
  onOverride: (note: string) => Promise<boolean>;
}) {
  const boxId = useId();
  const [open, setOpen] = useState(false);
  const [note, setNote] = useState("");
  const [busy, setBusy] = useState(false);
  const save = async () => {
    setBusy(true);
    const ok = await onOverride(note);
    setBusy(false);
    if (ok) setOpen(false);
  };
  return (
    <li className="flex flex-col gap-1 py-2 text-sm">
      <div className="flex flex-wrap items-center gap-2">
        {heading}
        {canOverride && !open && (
          <Button variant="outline" size="sm" onClick={() => setOpen(true)}>
            Override
          </Button>
        )}
      </div>
      {children}
      {overridden && (
        <p className="rounded-md bg-muted p-2 text-xs">
          <span className="font-mono uppercase tracking-wider text-muted-foreground">Overridden by you</span> {overridden.note}
        </p>
      )}
      {open && canOverride && (
        <Composer
          id={`${boxId}-override`}
          label={noteLabel}
          placeholder={placeholder}
          value={note}
          onChange={setNote}
          busy={busy}
          sendLabel="Override with note"
          sendIcon={null}
          onCancel={() => setOpen(false)}
          onSend={() => void save()}
        />
      )}
    </li>
  );
}

/** One `check` line of the step: the reviewer's answer and reason. */
function ChecklistRow({ card, run, c }: { card: number; run: number; c: ChecklistResult }) {
  const actions = useActions();
  return (
    <Overridable
      heading={
        <>
          <VerdictBadge verdict={c.status === "passed" ? "shows" : c.status === "failed" ? "does_not_show" : "cannot_tell"} />
          <span className="font-medium">{c.item}</span>
        </>
      }
      overridden={c.overridden}
      canOverride={c.status === "failed" && !c.overridden}
      placeholder="Why this line is fine as it is"
      noteLabel={`Note for overriding line ${c.number}`}
      onOverride={(note) => actions.overrideChecklist(card, run, c.number, note)}
    >
      <Markdown text={c.reason} className="text-muted-foreground" />
    </Overridable>
  );
}

const VERDICT: Record<CriterionVerdict, { label: string; tone: string; icon: typeof CheckCircle2 }> = {
  shows: { label: "Shown", tone: "bg-status-success-muted text-status-success-fg", icon: CheckCircle2 },
  does_not_show: { label: "Wrong", tone: "bg-status-danger-muted text-status-danger-fg", icon: XCircle },
  cannot_tell: { label: "Not shown", tone: "bg-status-warning-muted text-status-warning-fg", icon: HelpCircle },
};

export function VerdictBadge({ verdict }: { verdict: CriterionVerdict }) {
  const { label, tone, icon: Icon } = VERDICT[verdict];
  return (
    <Badge variant="outline" className={cn("gap-1 border-transparent", tone)}>
      <Icon className="size-3" aria-hidden />
      {label}
    </Badge>
  );
}

/** One criterion with the reviewer's answer and reason; a rejection can be overridden with a note. */
function JudgementRow({ card, run, j, text }: { card: number; run: number; j: CriterionJudgement; text: string }) {
  const actions = useActions();
  return (
    <Overridable
      heading={
        <>
          <VerdictBadge verdict={j.verdict} />
          <span className="font-medium">
            {j.number}. {text}
          </span>
        </>
      }
      overridden={j.overridden}
      canOverride={j.verdict === "does_not_show" && !j.overridden}
      placeholder="Why this criterion is met as it is"
      noteLabel={`Note for overriding criterion ${j.number}`}
      onOverride={(note) => actions.overrideCriterion(card, run, j.number, note)}
    >
      <Markdown text={j.reason} className="text-muted-foreground" />
    </Overridable>
  );
}

/** A pass is "nothing found", never "proved"; an overridden failure says so. */
function ReviewBadge({ review }: { review: Review }) {
  const { label, tone, icon: Icon } = review.overridden
    ? { label: "Overridden", tone: "bg-muted text-muted-foreground", icon: CircleSlash }
    : {
        off: { label: "Off", tone: "bg-muted text-muted-foreground", icon: CircleSlash },
        skipped: { label: "Skipped", tone: "bg-muted text-muted-foreground", icon: CircleSlash },
        passed: { label: "Nothing found", tone: "bg-muted text-foreground", icon: SearchCheck },
        failed: { label: "Problems found", tone: "bg-status-danger-muted text-status-danger-fg", icon: XCircle },
        no_verdict: { label: "No verdict", tone: "bg-status-warning-muted text-status-warning-fg", icon: HelpCircle },
      }[review.status];
  return (
    <Badge variant="outline" className={cn("gap-1 border-transparent", tone)}>
      <Icon className="size-3" aria-hidden />
      {label}
    </Badge>
  );
}

/** The reviewer's part of a run. The engine says whether a failed review can be overridden. */
function ReviewerRow({ card, run, review }: { card: number; run: number; review: Review }) {
  const actions = useActions();
  // The reason for a plain pass or failure only repeats the badge.
  const explains = review.status === "skipped" || review.status === "no_verdict" || review.no_answer;
  return (
    <Overridable
      heading={
        <>
          <ReviewBadge review={review} />
          <span className="font-medium">Reviewer</span>
        </>
      }
      overridden={review.overridden}
      canOverride={!!review.can_override}
      placeholder="Why the change is fine despite these findings"
      noteLabel={`Note for overriding the review of run ${run}`}
      onOverride={(note) => actions.overrideReview(card, run, note)}
    >
      {review.status === "passed" && (
        <p className="text-muted-foreground">
          {review.findings.length > 0 ? "The reviewer found nothing that has to be fixed, only the notes below." : "The reviewer found nothing wrong."} That is not proof the change works.
        </p>
      )}
      {explains && <Markdown text={review.reason} className="text-muted-foreground" />}
      {review.findings.length > 0 && (
        <ol aria-label="Findings" className="flex flex-col gap-2">
          {review.findings.map((f, n) => (
            <li key={n} className="flex flex-col gap-1 rounded-md border p-2">
              <div className="flex flex-wrap items-center gap-2">
                {f.note && (
                  <Badge variant="outline" className="border-transparent bg-muted text-muted-foreground">
                    Note
                  </Badge>
                )}
                <code className="break-words font-mono text-xs">{f.where}</code>
              </div>
              <dl className="grid grid-cols-[auto_minmax(0,1fr)] gap-x-3 gap-y-1">
                <dt className="font-mono text-xs uppercase leading-5 tracking-wider text-muted-foreground">Tried</dt>
                <dd className="break-words">{f.tried}</dd>
                <dt className="font-mono text-xs uppercase leading-5 tracking-wider text-muted-foreground">Happened</dt>
                <dd className="max-h-48 overflow-auto whitespace-pre-wrap break-words">{f.happened}</dd>
              </dl>
            </li>
          ))}
        </ol>
      )}
      {review.override_in && <p className="text-xs text-muted-foreground">To override, move the card to {review.override_in}.</p>}
    </Overridable>
  );
}

/** Run proving again, or send the card on to review. With `onOverride` the reviewer stopped the card: sending it on would be refused, so overriding takes that place. */
function ProvingControls({ cardId, running, criteria, onOverride }: { cardId: number; running: boolean; criteria: CardPage["criteria"]; onOverride?: () => void }) {
  const actions = useActions();
  const [busy, setBusy] = useState(false);
  const [confirm, setConfirm] = useState(false);
  const unproved = criteria.filter((c) => c.state === "pending" || c.state === "unproved");
  const run = async (fn: () => Promise<boolean>) => {
    setBusy(true);
    await fn();
    setBusy(false);
  };
  return (
    <div className="flex flex-wrap items-center gap-2">
      <Button size="sm" variant="outline" disabled={busy || running} onClick={() => void run(() => actions.runProving(cardId))}>
        Run proving
      </Button>
      {onOverride ? (
        <Button size="sm" disabled={busy || running} onClick={onOverride}>
          Override the reviewer
        </Button>
      ) : (
        <Button size="sm" disabled={busy || running} onClick={() => (unproved.length > 0 ? setConfirm(true) : void run(() => actions.sendToReview(cardId, false)))}>
          {unproved.length > 0 ? "Send to review anyway" : "Send to review"}
        </Button>
      )}
      <SendAnywayConfirm open={confirm} onOpenChange={setConfirm} cardId={cardId} unproved={unproved} />
    </div>
  );
}

/** A card stopped in Proving, waiting for your call. Pinned above the card. */
export function ProvingDecision({ page }: { page: CardPage }) {
  const { card, proving, criteria } = page;
  const inProving = useBoard().stage(card) === "proving";
  const actions = useActions();
  const [overriding, setOverriding] = useState(false);
  const [note, setNote] = useState("");
  const [busy, setBusy] = useState(false);
  if (!inProving || card.status !== "needs_you") return null;
  const latest = proving?.runs.at(-1);
  const canOverride = !!latest?.review?.can_override;
  const override = async (run: number) => {
    setBusy(true);
    const ok = await actions.overrideReview(card.id, run, note);
    setBusy(false);
    if (ok) {
      setOverriding(false);
      setNote("");
    }
  };
  return (
    <section aria-label="The Checks need you" className="flex flex-wrap items-center justify-between gap-3 rounded-lg border border-status-warning-border bg-status-warning-muted px-4 py-3">
      <p className="min-w-0 flex-1 basis-80 text-sm">{proving?.stopped ?? "The Checks stopped and need your call."}</p>
      <ProvingControls cardId={card.id} running={false} criteria={criteria} onOverride={canOverride ? () => setOverriding(true) : undefined} />
      {overriding && canOverride && latest && (
        <div className="w-full">
          <Composer
            id={`override-review-${card.id}`}
            showLabel
            label="Why is the change fine as it is?"
            placeholder="For example: the approved plan says to do this"
            value={note}
            onChange={setNote}
            busy={busy}
            sendLabel="Override with note"
            sendIcon={null}
            onCancel={() => setOverriding(false)}
            onSend={() => void override(latest.number)}
          />
        </div>
      )}
    </section>
  );
}

/** Check results and Proof per run, why a stopped card stopped, and the send to review control. */
export function ProvingPanel({ page }: { page: CardPage }) {
  const { card, proving, criteria } = page;
  const inProving = useBoard().stage(card) === "proving";
  if (!inProving && !proving) return null;
  // While the card waits on you, the controls and the reason are pinned above it instead.
  const deciding = inProving && card.status === "needs_you";

  return (
    <section aria-label="Checks and Proof" className="flex flex-col gap-3">
      <div className="flex flex-wrap items-center justify-between gap-2">
        <h3 className="font-mono text-xs uppercase tracking-widest text-muted-foreground">Checks and Proof</h3>
        {inProving && !deciding && <ProvingControls cardId={card.id} running={card.status === "running"} criteria={criteria} />}
      </div>
      {proving?.stopped && card.status !== "failed" && !deciding && (
        <p role="alert" className="rounded-md border border-status-warning-border bg-status-warning-muted p-3 text-sm text-status-warning-fg">
          {proving.stopped}
        </p>
      )}
      {!proving || proving.runs.length === 0 ? (
        <p className="text-sm text-muted-foreground">Nothing has been checked yet. Run proving to run the project's Checks.</p>
      ) : (
        [...proving.runs].reverse().map((r, i) => (
          <details key={r.number} open={i === 0} className="rounded-lg border bg-card p-3 shadow-card">
            <summary className="cursor-pointer">
              <span className="inline-flex items-center gap-2 align-middle">
              <span className="font-mono text-xs uppercase tracking-widest text-muted-foreground">Run {r.number}</span>
              <ResultBadge status={r.passed ? "passed" : "failed"} />
              {!r.passed && <FailureBadge failure={r.failure} />}
              </span>
            </summary>
            {r.explanation && (
              <p className={cn("mt-1 whitespace-pre-line text-sm", r.failure === "environment" ? "text-status-warning-fg" : "text-status-danger-fg")}>{r.explanation}</p>
            )}
            {r.weakened && r.weakened.length > 0 && (
              <ul aria-label="Weakened checks" className="mt-2 flex flex-col gap-1 rounded-md border border-status-warning-border bg-status-warning-muted p-3 text-sm text-status-warning-fg">
                {r.weakened.map((w) => (
                  <li key={w}>{w}</li>
                ))}
              </ul>
            )}
            <ul className="divide-y">
              {r.checks.map((c) => (
                <CheckRow key={c.name} card={card.id} run={r.number} c={c} />
              ))}
              {r.review?.e2e && <CheckRow key="review-e2e" card={card.id} run={r.number} c={r.review.e2e} />}
            </ul>
            {r.checklist.length > 0 && (
              <ul className="mt-2 divide-y border-t" aria-label="Lines to hold">
                {r.checklist.map((c) => (
                  <ChecklistRow key={c.number} card={card.id} run={r.number} c={c} />
                ))}
              </ul>
            )}
            {(r.verdicts ?? []).length > 0 && (
              <ul className="mt-2 divide-y border-t" aria-label="Criteria">
                {r.verdicts.map((j) => (
                  <JudgementRow key={j.number} card={card.id} run={r.number} j={j} text={criteria.find((c) => c.number === j.number)?.text ?? ""} />
                ))}
              </ul>
            )}
            {r.review && r.review.status !== "off" && (
              <ul className="mt-2 border-t" aria-label="Reviewer">
                <ReviewerRow card={card.id} run={r.number} review={r.review} />
              </ul>
            )}
            {r.proofs.length > 0 && (
              <ul className="mt-2 flex flex-col gap-1 border-t pt-2">
                {r.proofs.map((p) => (
                  <li key={p.name} className="flex flex-wrap items-center gap-2 text-sm">
                    <ResultBadge status={p.status} />
                    {p.status === "failed" && <FailureBadge failure={p.failure} />}
                    <span className="font-medium">{p.name}</span>
                    <span className="text-muted-foreground">{p.summary}</span>
                    {p.files.some((f) => f.endsWith(".png")) && (
                      <div className="flex w-full flex-wrap gap-2">
                        {p.files
                          .filter((f) => f.endsWith(".png"))
                          .map((f) => (
                            <ProofImage key={f} card={card.id} run={r.number} link={f} />
                          ))}
                      </div>
                    )}
                    {p.files
                      .filter((f) => !f.endsWith(".png"))
                      .map((f) => (
                        <code key={f} className="font-mono text-xs text-muted-foreground">
                          {f}
                        </code>
                      ))}
                  </li>
                ))}
              </ul>
            )}
          </details>
        ))
      )}
    </section>
  );
}
