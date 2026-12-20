import { cardRef } from "@/lib/engine";
import { useState } from "react";
import { ArrowRight, ExternalLink, FolderDown, GitMerge, GitPullRequest, Loader2, RefreshCw, ShieldAlert } from "lucide-react";
import { Badge } from "@/components/ui/badge";
import { Button } from "@/components/ui/button";
import { LocalMergeConfirm, MergeConfirm, NoteDecision, SaveToFolderConfirm } from "@/components/Decisions";
import { useActions } from "@/lib/actions";
import { useBoard } from "@/lib/board";
import type { CardPage } from "@/lib/engine";
import { cn } from "@/lib/utils";

/**
 * The pull request on a Review card (and on each Ticket it carries): link and state. A Ticket
 * that is in Review with no pull request yet gets one button, so the board opens the draft.
 */
export function PullRequestPanel({ page }: { page: CardPage }) {
  // A Ticket of a running Spec ships with it, not by itself.
  const inSpec = useBoard().specs?.some((s) => s.running && s.children.some((c) => c.id === page.card.id));
  const { card, pull_request: pr } = page;
  const actions = useActions();
  const stage = useBoard().stage(card);
  const [busy, setBusy] = useState(false);
  const [confirm, setConfirm] = useState(false);
  const [changing, setChanging] = useState(false);

  const run = async (fn: () => Promise<boolean>) => {
    setBusy(true);
    await fn();
    setBusy(false);
  };

  const canMerge = card.kind === "review" && stage === "review" && !!pr;
  const merged = pr?.on_github === "merged";
  const closed = pr?.on_github === "closed";
  const over = merged || closed;
  const gated = page.gated_paths.length > 0 && !over;

  // A folder delivery never opens a pull request; it is saved instead, as on the row.
  if (!pr && stage === "review" && page.save_delivery) return <SaveDeliveryPanel page={page} />;
  if (!pr && stage === "review" && page.local_merge) return <LocalMergePanel page={page} />;
  if (!pr && (inSpec || !(card.kind === "ticket" && stage === "review"))) return null;
  return (
    <section aria-label="Pull request" className="shrink-0 overflow-hidden rounded-lg border bg-card shadow-card">
      <div className="flex flex-col gap-2 px-4 py-3">
        <div className="flex flex-wrap items-center gap-x-2 gap-y-1">
          <GitPullRequest className="size-4 text-muted-foreground" aria-hidden />
          <h3 className="text-sm font-semibold">
            {pr ? (
              <a href={pr.url} target="_blank" rel="noreferrer" className="inline-flex items-center gap-1 rounded-sm underline-offset-4 hover:underline focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring">
                Pull request #{pr.number}
                <ExternalLink className="size-3.5 text-muted-foreground" aria-hidden />
              </a>
            ) : (
              "No pull request yet"
            )}
          </h3>
          {pr && <Badge variant="outline">{merged ? "Merged" : closed ? "Closed" : pr.draft ? "Draft" : "Ready"}</Badge>}
        </div>
        {pr ? (
          <p className="flex flex-wrap items-center gap-x-4 gap-y-1 text-xs text-muted-foreground">
            <span className="flex min-w-0 flex-wrap items-center gap-1.5">
              <span className="break-all rounded-sm bg-muted px-1.5 py-0.5 font-mono text-foreground">{pr.branch}</span>
              <ArrowRight className="size-3" aria-hidden />
              <span className="sr-only">into</span>
              <span className="break-all rounded-sm bg-muted px-1.5 py-0.5 font-mono text-foreground">{pr.base}</span>
            </span>
            <span className="break-all">{pr.url.replace(/^https:\/\/github.com\/|\/pull\/\d+$/g, "")}</span>
            <span className="tabular-nums">Carries {pr.tickets.map(cardRef).join(", ")}</span>
            {pr.updates > 0 && <span className="tabular-nums">Reworked {pr.updates}x</span>}
          </p>
        ) : (
          <p className="text-sm text-muted-foreground">The board pushes the branch and opens a draft for this Ticket and its group.</p>
        )}
        {gated && (
          <div className="flex flex-wrap items-baseline gap-x-3 gap-y-1 pt-1 text-sm">
            <p className="flex items-center gap-2 text-status-warning-fg">
              <ShieldAlert className="size-4 self-center" aria-hidden />
              {page.merge_gate_approved ? "You approved the gated paths." : "Touches gated paths: needs your approval before it can merge."}
            </p>
            <ul className="flex flex-wrap gap-x-3 font-mono text-xs text-muted-foreground">
              {page.gated_paths.map((g) => (
                <li key={g.path} className="break-all">{g.path}</li>
              ))}
            </ul>
          </div>
        )}
      </div>
      {/* A finished pull request has nothing left to press. */}
      {!over && <div className="flex flex-col gap-2 border-t px-4 py-3">
        {page.merging ? (
          <p role="status" className="flex min-h-8 items-center gap-2 text-sm">
            <Loader2 className="size-4 animate-spin text-muted-foreground motion-reduce:animate-none" aria-hidden />
            Merging into {pr?.base}. You can close this card and keep working.
          </p>
        ) : canMerge && changing ? (
          <NoteDecision
            id={`changes-${card.id}`}
            label="What should change? New review comments on GitHub are included."
            placeholder="For example: handle the empty list"
            confirm="Request changes"
            onSubmit={async (note) => {
              const ok = await actions.requestChanges(card.id, note);
              if (ok) setChanging(false);
              return ok;
            }}
            onCancel={() => setChanging(false)}
          />
        ) : (
          <div className="flex flex-wrap items-center gap-2">
            {!pr && (
              <Button size="sm" disabled={busy} onClick={() => void run(() => actions.openPullRequest(card.id))}>
                Open draft pull request
              </Button>
            )}
            {canMerge && (
              <>
                {gated && !page.merge_gate_approved ? (
                  <Button size="sm" disabled={busy} onClick={() => void run(() => actions.approveMergeGate(card.id))}>
                    Approve gated paths
                  </Button>
                ) : (
                  <Button size="sm" variant={page.conflicted ? "outline" : "default"} disabled={busy} onClick={() => setConfirm(true)}>
                    <GitMerge aria-hidden />
                    Merge pull request
                  </Button>
                )}
                {page.conflicted && (
                  <Button size="sm" disabled={busy} onClick={() => void run(() => actions.fixConflicts(card.id))}>
                    <GitMerge aria-hidden />
                    Fix merge conflicts
                  </Button>
                )}
                <Button size="sm" variant="outline" onClick={() => setChanging(true)}>
                  Request changes
                </Button>
              </>
            )}
            {pr && (
              <Button size="sm" variant="ghost" className="ml-auto" disabled={busy} onClick={() => void run(() => actions.updatePullRequest(card.id))}>
                <RefreshCw aria-hidden />
                Update after rework
              </Button>
            )}
          </div>
        )}
        {canMerge && !changing && !page.merging && page.conflicted && (
          <p className="text-xs text-status-warning-fg">
            GitHub found conflicts with {pr.base}. The agent merges it in, the work is proved again, then you update the pull request and merge.
          </p>
        )}
        {canMerge && !changing && !page.merging && !page.conflicted && page.auto_merge && (
          <p className={cn("text-xs", page.auto_merge.needs_person ? "text-status-warning-fg" : "text-muted-foreground")}>
            {page.auto_merge.needs_person ? `Waiting for you: ${page.auto_merge.reason}` : page.auto_merge.reason}
          </p>
        )}
        {canMerge && !changing && !page.merging && !page.conflicted && !page.auto_merge && (
          <p className="text-xs text-muted-foreground">
            Merging uses the method set for {pr.base} in the project file. GitHub branch protection still applies.
          </p>
        )}
      </div>}
      <MergeConfirm open={confirm} onOpenChange={setConfirm} page={page} />
    </section>
  );
}

function LocalMergePanel({ page }: { page: CardPage }) {
  const actions = useActions();
  const [busy, setBusy] = useState(false);
  const [open, setOpen] = useState(false);
  const gated = page.gated_paths.length > 0 && !page.merge_gate_approved;
  return (
    <section aria-label="Delivery" className="flex flex-col gap-3 rounded-lg border bg-card p-4 shadow-card">
      <h3 className="flex items-center gap-2 font-mono text-xs uppercase tracking-widest text-muted-foreground">
        <GitMerge className="size-4" aria-hidden />
        Delivery
      </h3>
      <p className="text-sm text-muted-foreground">
        No GitHub repo is connected, so approving merges this card's branch into the base branch in your project folder.
      </p>
      {page.auto_merge && (
        <p className={cn("text-sm", page.auto_merge.needs_person ? "text-status-warning-fg" : "text-muted-foreground")}>
          {page.auto_merge.needs_person ? `Waiting for you: ${page.auto_merge.reason}` : page.auto_merge.reason}
        </p>
      )}
      {gated && (
        <div className="flex flex-col gap-1 text-sm">
          <p className="flex items-center gap-2 text-status-warning-fg">
            <ShieldAlert className="size-4" aria-hidden />
            Touches gated paths: needs your approval before it can merge.
          </p>
          <ul className="break-all font-mono text-xs text-muted-foreground">
            {page.gated_paths.map((g) => (
              <li key={g.path}>{g.path}</li>
            ))}
          </ul>
        </div>
      )}
      <div className="flex flex-wrap items-start gap-2">
        {gated ? (
          <Button
            size="sm"
            disabled={busy}
            onClick={async () => {
              setBusy(true);
              await actions.approveMergeGate(page.card.id);
              setBusy(false);
            }}
          >
            Approve gated paths
          </Button>
        ) : (
          <Button size="sm" onClick={() => setOpen(true)}>
            <GitMerge aria-hidden />
            Merge
          </Button>
        )}
        <AskForChanges cardId={page.card.id} />
      </div>
      <LocalMergeConfirm open={open} onOpenChange={setOpen} page={page} />
    </section>
  );
}

/** Send the work back with a note; the agent starts on it at once. */
function AskForChanges({ cardId }: { cardId: number }) {
  const actions = useActions();
  const [open, setOpen] = useState(false);
  if (!open) {
    return (
      <Button size="sm" variant="outline" onClick={() => setOpen(true)}>
        Ask for changes
      </Button>
    );
  }
  return (
    <div className="w-full">
      <NoteDecision
        id={`changes-${cardId}`}
        label="What should change?"
        placeholder="For example: make it shorter and friendlier"
        confirm="Send back"
        onSubmit={async (note) => {
          const ok = await actions.requestChanges(cardId, note);
          if (ok) setOpen(false);
          return ok;
        }}
        onCancel={() => setOpen(false)}
      />
    </div>
  );
}

function SaveDeliveryPanel({ page }: { page: CardPage }) {
  const actions = useActions();
  const [busy, setBusy] = useState(false);
  const [open, setOpen] = useState(false);
  const gated = page.gated_paths.length > 0 && !page.merge_gate_approved;
  return (
    <section aria-label="Delivery" className="flex flex-col gap-3 rounded-lg border bg-card p-4 shadow-card">
      <h3 className="flex items-center gap-2 font-mono text-xs uppercase tracking-widest text-muted-foreground">
        <FolderDown className="size-4" aria-hidden />
        Delivery
      </h3>
      <p className="break-words text-sm text-muted-foreground">
        This card is delivered by saving its files to a folder.
        {page.save_delivery?.folder ? ` Last chosen: ${page.save_delivery.folder}` : ""}
      </p>
      {gated && (
        <div className="flex flex-col gap-1 text-sm">
          <p className="flex items-center gap-2 text-status-warning-fg">
            <ShieldAlert className="size-4" aria-hidden />
            Touches gated paths: needs your approval before it can be saved.
          </p>
          <ul className="break-all font-mono text-xs text-muted-foreground">
            {page.gated_paths.map((g) => (
              <li key={g.path}>{g.path}</li>
            ))}
          </ul>
        </div>
      )}
      <div className="flex flex-wrap items-start gap-2">
        {gated ? (
          <Button
            size="sm"
            disabled={busy}
            onClick={async () => {
              setBusy(true);
              await actions.approveMergeGate(page.card.id);
              setBusy(false);
            }}
          >
            Approve gated paths
          </Button>
        ) : (
          <Button size="sm" onClick={() => setOpen(true)}>
            <FolderDown aria-hidden />
            Save to folder
          </Button>
        )}
        <AskForChanges cardId={page.card.id} />
      </div>
      <SaveToFolderConfirm open={open} onOpenChange={setOpen} page={page} />
    </section>
  );
}
