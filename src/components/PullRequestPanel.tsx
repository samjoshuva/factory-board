import { useState } from "react";
import { GitMerge, GitPullRequestDraft, ShieldAlert } from "lucide-react";
import { Badge } from "@/components/ui/badge";
import { Button } from "@/components/ui/button";
import { REPO_KEY } from "@/components/PlanPanel";
import { engine, type CardPage } from "@/lib/engine";

/**
 * The pull request on a Review card (and on each Ticket it carries): link and state. A Ticket
 * that is in Review with no pull request yet gets one button, so the board opens the draft.
 */
export function PullRequestPanel({
  page,
  onChanged,
  onError,
}: {
  page: CardPage;
  onChanged: () => void;
  onError: (message: string) => void;
}) {
  const { card, pull_request: pr } = page;
  const [busy, setBusy] = useState(false);
  const act = async (update: boolean) => {
    const repo = localStorage.getItem(REPO_KEY) ?? "";
    if (!repo.trim()) {
      onError("Enter the local folder of this repo on the Plan or Proving panel first.");
      return;
    }
    setBusy(true);
    try {
      await (update ? engine.updatePullRequest(card.id, repo) : engine.openPullRequest(card.id, repo));
      onChanged();
    } catch (err) {
      onError(`Could not ${update ? "update" : "open"} the pull request: ${String(err)}`);
    } finally {
      setBusy(false);
    }
  };

  const repoFolder = () => {
    const repo = localStorage.getItem(REPO_KEY) ?? "";
    if (!repo.trim()) onError("Enter the local folder of this repo on the Plan or Proving panel first.");
    return repo;
  };
  const approveGate = async () => {
    setBusy(true);
    try {
      await engine.approveMergeGate(card.id);
      onChanged();
    } catch (err) {
      onError(`Could not approve the gate: ${String(err)}`);
    } finally {
      setBusy(false);
    }
  };
  // The founder's click is the only way a merge starts. GitHub may still refuse it (branch
  // protection); its reason is shown as it came and the card stays where it is.
  const merge = async () => {
    const repo = repoFolder();
    if (!repo.trim()) return;
    setBusy(true);
    try {
      const events = await engine.mergePullRequest(card.id, repo);
      const refused = events.find((e) => e.type === "merge_refused");
      if (refused) onError(`GitHub refused the merge: ${refused.reason ?? "no reason given"} Nothing changed.`);
      onChanged();
    } catch (err) {
      onError(`Could not merge: ${String(err)}`);
    } finally {
      setBusy(false);
    }
  };
  const canMerge = card.kind === "review" && card.phase === "review" && !!pr;
  const gated = page.gated_paths.length > 0;

  if (!pr && !(card.kind === "ticket" && card.phase === "review")) return null;
  return (
    <section aria-label="Pull request" className="flex flex-col gap-2">
      <h3 className="font-mono text-xs uppercase tracking-wider text-muted-foreground">Pull request</h3>
      {pr ? (
        <div className="flex flex-wrap items-center gap-2 text-sm">
          <GitPullRequestDraft className="size-4 text-muted-foreground" aria-hidden />
          <a href={pr.url} target="_blank" rel="noreferrer" className="font-medium underline underline-offset-2">
            #{pr.number} {pr.url}
          </a>
          <Badge variant="outline">{pr.draft ? "Draft" : "Ready"}</Badge>
          <span className="text-muted-foreground">
            {pr.branch} into {pr.base}, carries {pr.tickets.map((t) => `#${t}`).join(", ")}
            {pr.updates > 0 ? `, reworked ${pr.updates}x` : ""}
          </span>
          <Button size="sm" variant="secondary" disabled={busy} onClick={() => void act(true)}>
            Update after rework
          </Button>
        </div>
      ) : (
        <div className="flex items-center gap-2">
          <p className="text-sm text-muted-foreground">
            No pull request yet. The board pushes the branch and opens a draft for this Ticket and its group.
          </p>
          <Button size="sm" disabled={busy} onClick={() => void act(false)}>
            Open draft pull request
          </Button>
        </div>
      )}
      {canMerge && (
        <div className="flex flex-col gap-2 border-t pt-2">
          {gated && !page.merge_gate_approved && (
            <div className="flex flex-wrap items-center gap-2 text-sm">
              <ShieldAlert className="size-4 text-status-warning-fg" aria-hidden />
              <span className="text-muted-foreground">
                This pull request changes gated paths. Approve them before you can merge.
              </span>
              <Button size="sm" variant="secondary" disabled={busy} onClick={() => void approveGate()}>
                Approve gated paths
              </Button>
            </div>
          )}
          {gated && page.merge_gate_approved && (
            <p className="text-sm text-muted-foreground">You approved the gated paths for merging.</p>
          )}
          <div className="flex items-center gap-2">
            <Button size="sm" disabled={busy || (gated && !page.merge_gate_approved)} onClick={() => void merge()}>
              <GitMerge aria-hidden />
              Merge pull request
            </Button>
            <span className="text-sm text-muted-foreground">
              Uses the merge method set for {pr.base} in the project file. GitHub branch protection still applies.
            </span>
          </div>
        </div>
      )}
    </section>
  );
}
