import { useEffect, useState } from "react";
import { CheckCircle2, CircleSlash, XCircle } from "lucide-react";
import { Badge } from "@/components/ui/badge";
import { Button } from "@/components/ui/button";
import { Label } from "@/components/ui/label";
import { REPO_KEY } from "@/components/PlanPanel";
import { cn } from "@/lib/utils";
import { engine, type CardPage, type CheckResult, type ResultStatus } from "@/lib/engine";

const TONE: Record<ResultStatus, string> = {
  passed: "bg-status-success-muted text-status-success-fg",
  failed: "bg-status-danger-muted text-status-danger-fg",
  skipped: "bg-muted text-muted-foreground",
};

const ICON = { passed: CheckCircle2, failed: XCircle, skipped: CircleSlash };

function StatusBadge({ status }: { status: ResultStatus }) {
  const Icon = ICON[status];
  return (
    <Badge variant="outline" className={cn("border-transparent capitalize", TONE[status])}>
      <Icon className="mr-1 size-3" aria-hidden />
      {status}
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
        <img src={url} alt={label} className="w-full rounded-md border" />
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
      <div className="flex items-center gap-2">
        <StatusBadge status={c.status} />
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

/** Check results and Proof per run, why a stopped card stopped, and the send to review control. */
export function ProvingPanel({
  page,
  onChanged,
  onError,
}: {
  page: CardPage;
  onChanged: () => void;
  onError: (message: string) => void;
}) {
  const { card, proving, criteria } = page;
  const [repo, setRepo] = useState(() => localStorage.getItem(REPO_KEY) ?? "");
  const [approve, setApprove] = useState(false);
  const [busy, setBusy] = useState(false);
  if (card.phase !== "proving" && !proving) return null;
  const unproved = criteria.filter((c) => c.state === "pending" || c.state === "unproved");

  const prove = async () => {
    if (!repo.trim()) {
      onError("Enter the local folder of this repo first, so the Checks can run in the card's worktree.");
      return;
    }
    setBusy(true);
    try {
      localStorage.setItem(REPO_KEY, repo.trim());
      await engine.runProving(card.id, repo.trim());
      onChanged();
    } catch (err) {
      onError(`Could not start proving: ${String(err)}`);
    } finally {
      setBusy(false);
    }
  };
  const send = async () => {
    setBusy(true);
    try {
      await engine.sendToReview(card.id, approve);
      onChanged();
    } catch (err) {
      onError(`Could not send to review: ${String(err)}`);
    } finally {
      setBusy(false);
    }
  };

  return (
    <section aria-label="Checks and Proof" className="flex flex-col gap-3">
      <h3 className="font-mono text-xs uppercase tracking-wider text-muted-foreground">Checks and Proof</h3>
      {proving?.stopped && (
        <p role="alert" className="rounded-md bg-status-warning-muted p-3 text-sm text-status-warning-fg">
          {proving.stopped}
        </p>
      )}
      {!proving || proving.runs.length === 0 ? (
        <p className="text-sm text-muted-foreground">Nothing has been checked yet. Run proving to run the project's Checks.</p>
      ) : (
        [...proving.runs].reverse().map((run) => (
          <div key={run.number} className="rounded-md border p-3">
            <div className="flex items-center gap-2">
              <span className="font-mono text-xs uppercase tracking-wider text-muted-foreground">Run {run.number}</span>
              <StatusBadge status={run.passed ? "passed" : "failed"} />
            </div>
            {run.explanation && <p className="mt-1 text-sm text-status-danger-fg">{run.explanation}</p>}
            <ul className="divide-y">
              {run.checks.map((c) => (
                <CheckRow key={c.name} card={card.id} run={run.number} c={c} />
              ))}
            </ul>
            {run.proofs.length > 0 && (
              <ul className="mt-2 flex flex-col gap-1 border-t pt-2">
                {run.proofs.map((p) => (
                  <li key={p.name} className="flex flex-wrap items-center gap-2 text-sm">
                    <StatusBadge status={p.status} />
                    <span className="font-medium">{p.name}</span>
                    <span className="text-muted-foreground">{p.summary}</span>
                    {p.files.filter((f) => f.endsWith(".png")).length > 0 && (
                      <div className="flex w-full flex-wrap gap-2">
                        {p.files
                          .filter((f) => f.endsWith(".png"))
                          .map((f) => (
                            <ProofImage key={f} card={card.id} run={run.number} link={f} />
                          ))}
                      </div>
                    )}
                    {p.files.filter((f) => !f.endsWith(".png")).map((f) => (
                      <code key={f} className="font-mono text-xs text-muted-foreground">
                        {f}
                      </code>
                    ))}
                  </li>
                ))}
              </ul>
            )}
          </div>
        ))
      )}
      {card.phase === "proving" && (
        <div className="flex flex-col gap-2">
          <Label htmlFor={`proving-repo-${card.id}`}>Local folder of this repo</Label>
          <input
            id={`proving-repo-${card.id}`}
            value={repo}
            onChange={(e) => setRepo(e.target.value)}
            placeholder="/path/to/the/repo"
            className="h-8 rounded-md border border-input bg-background px-2 text-sm placeholder:text-muted-foreground"
          />
          <div className="flex flex-wrap items-center gap-2">
            <Button size="sm" variant="secondary" disabled={busy || card.status === "running"} onClick={() => void prove()}>
              Run proving
            </Button>
            <Button size="sm" disabled={busy || card.status === "running" || (unproved.length > 0 && !approve)} onClick={() => void send()}>
              Send to review
            </Button>
          </div>
          {unproved.length > 0 && (
            <label className="flex items-center gap-2 text-sm">
              <input type="checkbox" checked={approve} onChange={(e) => setApprove(e.target.checked)} />
              Criteria {unproved.map((c) => c.number).join(", ")} are not proved. I approve sending this to review anyway.
            </label>
          )}
        </div>
      )}
    </section>
  );
}
