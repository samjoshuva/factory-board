import { cardRef } from "@/lib/engine";
import { PromoteForm } from "@/components/PromoteForm";
import { StartButton } from "@/components/StartButton";
import { useState } from "react";
import { ArrowDown, ArrowUp, FolderDown, GitMerge, GripVertical } from "lucide-react";
import { Button } from "@/components/ui/button";
import { IconButton } from "@/components/ui/icon-button";
import { Skeleton } from "@/components/ui/skeleton";
import { GATE_LABEL } from "@/components/ApprovalPanel";
import { useProof } from "@/components/ProofReview";
import { verdictLine } from "@/lib/proof";
import { RowEvidence } from "@/components/RowEvidence";
import { BuildRecovery, StopRunButton } from "@/components/RunRecovery";
import { ActionError } from "@/components/ActionError";
import { Age, CardNumber, KindChip } from "@/components/card-bits";
import { GateNotice, LocalMergeConfirm, MergeConfirm, NoteDecision, SaveToFolderConfirm, SendAnywayConfirm } from "@/components/Decisions";
import { useActions } from "@/lib/actions";
import { useBoard, type Stage } from "@/lib/board";
import { openCard } from "@/lib/route";
import { useDensity } from "@/lib/prefs";
import { useUi } from "@/lib/ui";
import { prefetchCardPage, useCardPage } from "@/lib/useCardPage";
import { cn } from "@/lib/utils";
import type { Card, CardPage } from "@/lib/engine";

export type BandKey = "needs_you" | "failed" | "inbox_ideas" | "ready" | "in_review" | "running";

/** Bands whose rows carry decisions need the card's page; the rest never fetch it. */
const DECIDES: BandKey[] = ["needs_you", "failed", "in_review"];

/** A fixed action column on wide screens, so status and age line up down each band. */
const ACTIONS_WIDTH: Record<BandKey, string> = {
  needs_you: "w-full lg:w-[22.5rem]",
  failed: "md:w-[10rem]",
  inbox_ideas: "md:w-[14rem]",
  ready: "md:w-[11rem]",
  in_review: "md:w-[17rem]",
  running: "md:w-[4.5rem]",
};

/** One line saying why the card is here, from its page. */
function reasonOf(card: Card, page: CardPage | null, stage: Stage): string | null {
  if (!page) return null;
  if (page.pending_approval) {
    const gate = page.pending_approval.gate ? `: ${GATE_LABEL[page.pending_approval.gate].toLowerCase()}` : "";
    return `The agent stopped for your approval${gate}.`;
  }
  if (page.plan?.state === "proposed" && stage === "planning") return "Plan waiting for your approval.";
  if (page.questions_for_founder.length > 0) return `A question for you: ${page.questions_for_founder[0].text}`;
  if (page.task) return page.task.instructions || `A task for you in ${page.task.phase}.`;
  if (page.retro) {
    const open = page.retro.proposals.filter((p) => p.state === "proposed").length;
    return open > 0 ? `${open} ${open === 1 ? "proposal" : "proposals"} waiting for your decision.` : "Report ready.";
  }
  if (stage === "proving" && card.status === "needs_you") {
    if (page.proving?.stopped) return page.proving.stopped;
    const unproved = page.criteria.filter((c) => c.state === "pending" || c.state === "unproved").length;
    return unproved > 0 ? `Checks passed. ${unproved} ${unproved === 1 ? "criterion is" : "criteria are"} not proved.` : "Checks passed. Ready to send to Review.";
  }
  if (card.status === "failed" && stage === "building" && page.run?.reason) return page.run.reason;
  if (card.status === "failed") return page.proving?.stopped ?? page.timeline[page.timeline.length - 1]?.text ?? null;
  if (page.pull_request) {
    const pr = page.pull_request;
    if (page.conflicted) return `Pull request #${pr.number} conflicts with ${pr.base}, so GitHub cannot merge it.`;
    return `Pull request #${pr.number}, ${pr.draft ? "draft" : "ready"}: ${pr.branch} into ${pr.base}.`;
  }
  return null;
}

/** The proof in one line, so a row says what a merge would rest on. */
function RowProof({ page }: { page: CardPage }) {
  const { verdict, loading } = useProof(page);
  return (
    <span className={cn("block truncate text-xs font-normal", !loading && verdict.gaps.length > 0 ? "text-status-warning-fg" : "text-muted-foreground")}>
      {loading ? "Reading the proof." : verdictLine(verdict)}
    </span>
  );
}

function Decisions({ card, page, onDeny }: { card: Card; page: CardPage; onDeny: () => void }) {
  const actions = useActions();
  const stage = useBoard().stage(card);
  const [busy, setBusy] = useState(false);
  const [mergeOpen, setMergeOpen] = useState(false);
  const [saveOpen, setSaveOpen] = useState(false);
  const [sendOpen, setSendOpen] = useState(false);
  const run = async (fn: () => Promise<boolean>) => {
    setBusy(true);
    await fn();
    setBusy(false);
  };

  if (page.pending_approval) {
    return (
      <>
        <Button size="sm" variant="outline" data-key="approve" aria-label={`Approve once for ${cardRef(card.id)}`} disabled={busy} onClick={() => void run(() => actions.decideGate(card.id, { type: "approve_once" }))}>
          Approve once
        </Button>
        <Button size="sm" variant="ghost" aria-label={`Approve ${cardRef(card.id)} for this card`} disabled={busy} onClick={() => void run(() => actions.decideGate(card.id, { type: "approve_for_card" }))}>
          For this card
        </Button>
        <Button size="sm" variant="ghost" data-key="deny" aria-label={`Deny with a note, ${cardRef(card.id)}`} onClick={onDeny}>
          Deny with a note
        </Button>
      </>
    );
  }
  if (page.plan?.state === "proposed" && stage === "planning") {
    return (
      <>
        <Button size="sm" variant="outline" data-key="approve" aria-label={page.plan.split?.length ? `Create these tickets for ${cardRef(card.id)}` : `Approve plan for ${cardRef(card.id)}`} disabled={busy} onClick={() => void run(() => actions.approvePlan(card.id))}>
          {page.plan.split?.length ? "Create these tickets" : "Approve plan"}
        </Button>
        <Button size="sm" variant="ghost" data-key="deny" aria-label={`Deny with a note, ${cardRef(card.id)}`} onClick={onDeny}>
          Deny with a note
        </Button>
      </>
    );
  }
  if (page.task) {
    return (
      <Button size="sm" variant="outline" aria-label={`Mark done, ${cardRef(card.id)}`} disabled={busy} onClick={() => void run(() => actions.completeTask(card.id))}>
        Mark done
      </Button>
    );
  }
  if (card.kind === "retro" && card.status === "needs_you") {
    return (
      <Button size="sm" variant="outline" aria-label={`Review proposals on ${cardRef(card.id)}`} onClick={() => openCard(card.id)}>
        Review proposals
      </Button>
    );
  }
  if (stage === "proving" && card.status === "needs_you") {
    const unproved = page.criteria.filter((c) => c.state === "pending" || c.state === "unproved");
    return (
      <>
        <Button size="sm" variant="outline" aria-label={`${unproved.length > 0 ? "Send to review anyway" : "Send to review"}, ${cardRef(card.id)}`} disabled={busy} onClick={() => (unproved.length > 0 ? setSendOpen(true) : void run(() => actions.sendToReview(card.id, false)))}>
          {unproved.length > 0 ? "Send to review anyway" : "Send to review"}
        </Button>
        <SendAnywayConfirm open={sendOpen} onOpenChange={setSendOpen} cardId={card.id} unproved={unproved} />
      </>
    );
  }
  if (stage === "proving" && card.status === "failed") {
    return (
      <Button size="sm" variant="outline" aria-label={`Run the Checks again on ${cardRef(card.id)}`} disabled={busy} onClick={() => void run(() => actions.runProving(card.id))}>
        Run the Checks again
      </Button>
    );
  }
  if (card.kind === "review" && stage === "review" && page.pull_request) {
    const gated = page.gated_paths.length > 0 && !page.merge_gate_approved;
    return gated ? (
      <Button size="sm" variant="outline" aria-label={`Approve gated paths on ${cardRef(card.id)}`} disabled={busy} onClick={() => void run(() => actions.approveMergeGate(card.id))}>
        Approve gated paths
      </Button>
    ) : (
      <>
        {page.conflicted && (
          <Button size="sm" aria-label={`Fix merge conflicts on ${cardRef(card.id)}`} disabled={busy} onClick={() => void run(() => actions.fixConflicts(card.id))}>
            Fix merge conflicts
          </Button>
        )}
        <Button size="sm" variant="outline" disabled={busy || page.merging} onClick={() => setMergeOpen(true)}>
          <GitMerge aria-hidden />
          {page.merging ? "Merging" : "Merge"} #{page.pull_request.number}
        </Button>
        <MergeConfirm open={mergeOpen} onOpenChange={setMergeOpen} page={page} />
      </>
    );
  }
  if (stage === "review" && !page.pull_request && page.gated_paths.length > 0 && !page.merge_gate_approved) {
    // A folder save or a delivery's commands wait for the same approval as a merge.
    return (
      <Button size="sm" variant="outline" aria-label={`Approve gated paths on ${cardRef(card.id)}`} disabled={busy} onClick={() => void run(() => actions.approveMergeGate(card.id))}>
        Approve gated paths
      </Button>
    );
  }
  if (stage === "review" && page.local_merge) {
    return (
      <>
        <Button size="sm" variant="outline" disabled={busy} onClick={() => setMergeOpen(true)}>
          <GitMerge aria-hidden />
          Merge
        </Button>
        <LocalMergeConfirm open={mergeOpen} onOpenChange={setMergeOpen} page={page} />
      </>
    );
  }
  if (stage === "review" && page.save_delivery) {
    return (
      <>
        <Button size="sm" variant="outline" disabled={busy} onClick={() => setSaveOpen(true)}>
          <FolderDown aria-hidden />
          Save to folder
        </Button>
        <SaveToFolderConfirm open={saveOpen} onOpenChange={setSaveOpen} page={page} />
      </>
    );
  }
  if (card.status === "failed" && stage === "building") {
    // No way on without deleting something: the card explains it and offers the restart.
    const direct = !page.run?.has_worktree || page.run.resumable || page.timeline.some((e) => e.kind.type === "recovered");
    if (direct) return <BuildRecovery page={page} primaryOnly />;
  }
  if (card.status === "failed" && stage === "planning") {
    return (
      <Button size="sm" variant="outline" aria-label={`Plan again, ${cardRef(card.id)}`} disabled={busy} onClick={() => void run(() => actions.planCard(card.id))}>
        Plan again
      </Button>
    );
  }
  if (card.kind === "ticket" && stage === "review" && !page.pull_request) {
    return (
      <Button size="sm" variant="outline" disabled={busy} onClick={() => void run(() => actions.openPullRequest(card.id))}>
        Open draft pull request
      </Button>
    );
  }
  if (card.status === "failed") {
    return (
      <Button size="sm" variant="outline" aria-label={`Open ${cardRef(card.id)} to see why it failed`} onClick={() => openCard(card.id)}>
        See why
      </Button>
    );
  }
  return null;
}

export interface ReviewRowProps {
  card: Card;
  /** When the card entered its current phase and status. */
  since?: number;
  band: BandKey;
  /** What the Project is missing that holds this Card, when it is held. */
  waits?: string[];
  /** Why nothing is running on a started card. */
  why?: string;
  /** Ready only: position and reorder callbacks. */
  ready?: {
    index: number;
    count: number;
    onMove: (direction: "up" | "down") => void;
    drag: React.HTMLAttributes<HTMLLIElement>;
    dropping: boolean;
  };
}

/** One dense row: number, kind, title, status with its label, age, and the decision inline. */
export function ReviewRow({ card, since, band, waits, why, ready }: ReviewRowProps) {
  const [density] = useDensity();
  const compact = density === "compact";
  const { focusedId } = useUi();
  const actions = useActions();
  const stage = useBoard().stage(card);
  const decides = DECIDES.includes(band);
  const { page } = useCardPage(decides || band === "ready" || band === "inbox_ideas" ? card.id : null);
  const [denying, setDenying] = useState(false);
  const [promoting, setPromoting] = useState(false);
  const focused = focusedId === card.id;
  const reason = waits ? `Waits for the Project: ${waits.join(", ")}.` : why ?? (!compact ? reasonOf(card, page, stage) : null);
  const inboxIdea = band === "inbox_ideas";

  return (
    <li
      data-card-row={card.id}
      onPointerEnter={() => prefetchCardPage(card.id)}
      onFocus={() => prefetchCardPage(card.id)}
      data-focused={focused || undefined}
      {...ready?.drag}
      className={cn(
        "relative",
        focused && "bg-accent/60 ring-2 ring-inset ring-ring",
        ready?.dropping && "bg-accent",
      )}
    >
      <ActionError cardId={card.id} className="mx-3 mt-2" />
      <div className={cn("flex flex-wrap items-center gap-x-3 gap-y-2 px-3", compact ? "py-1.5" : "py-2.5")}>
        {ready && (
          <GripVertical className="size-4 shrink-0 cursor-grab text-muted-foreground" aria-hidden />
        )}
        <Button
          variant="ghost"
          onClick={() => openCard(card.id)}
          aria-label={`Open ${cardRef(card.id)}: ${card.title}`}
          className={cn(
            "h-auto min-h-6 min-w-0 flex-1 justify-start gap-3 rounded-md p-0 text-left font-normal hover:bg-transparent hover:underline",
            // A decision row keeps its title readable: its buttons wrap below before it is cut short.
            band === "needs_you" ? "basis-[34rem]" : "basis-[22rem]",
          )}
        >
          <CardNumber id={card.id} className="min-w-9 shrink-0" />
          {!compact && <KindChip kind={card.kind} className="w-[4.5rem] shrink-0 justify-center" />}
          <span className="min-w-0 flex-1">
            <span className="block truncate text-sm font-medium">{card.title}</span>
            {reason && <span className="block truncate text-xs font-normal text-muted-foreground">{reason}</span>}
            {!compact && page && card.kind === "review" && page.carries.length > 0 && <RowProof page={page} />}
          </span>
          <Age since={since ?? card.created_at} className="w-8 text-right" />
        </Button>
        <div className={cn("ml-auto flex flex-wrap items-center justify-end gap-2", ACTIONS_WIDTH[band])}>
          {page && band === "in_review" && <GateNotice page={page} />}
          {decides && !page && <Skeleton className="h-8 w-36" />}
          {page && decides && <Decisions card={card} page={page} onDeny={() => setDenying(true)} />}
          {band === "running" && stage === "building" && <StopRunButton cardId={card.id} />}
          {/* A card that starts by itself is not offered a second Start; a stalled one is. */}
          {page && (inboxIdea || (band === "ready" && !why) || (band === "needs_you" && why)) && <StartButton page={page} variant="outline" />}
          {inboxIdea && (
            <Button size="sm" variant="ghost" data-key="promote" aria-label={`Promote to ticket, ${cardRef(card.id)}`} onClick={() => setPromoting((p) => !p)} aria-expanded={promoting}>
              Add criteria
            </Button>
          )}
          {ready && (
            <span className="flex">
              <IconButton dense label="Move up" accessibleName={`Move ${cardRef(card.id)} up`} disabled={ready.index === 0} onClick={() => ready.onMove("up")}>
                <ArrowUp />
              </IconButton>
              <IconButton dense label="Move down" accessibleName={`Move ${cardRef(card.id)} down`} disabled={ready.index === ready.count - 1} onClick={() => ready.onMove("down")}>
                <ArrowDown />
              </IconButton>
            </span>
          )}
        </div>
      </div>
      {page && decides && <RowEvidence card={card} page={page} stage={stage} />}
      {denying && page && (
        <div className="px-3 pb-3 pl-[3.75rem]">
          <NoteDecision
            id={`deny-note-${card.id}`}
            label={page.pending_approval ? "Why deny this action?" : "Why deny this plan?"}
            placeholder={page.pending_approval ? "For example: use the local mock instead" : "For example: split the migration into its own ticket"}
            confirm="Deny"
            onSubmit={async (note) => {
              const ok = page.pending_approval
                ? await actions.decideGate(card.id, { type: "deny", note })
                : await actions.denyPlan(card.id, note);
              if (ok) setDenying(false);
              return ok;
            }}
            onCancel={() => setDenying(false)}
          />
        </div>
      )}
      {promoting && (
        <PromoteForm
          cardId={card.id}
          idPrefix={`row-${card.id}`}
          labelClassName="text-sm font-medium"
          className="flex flex-col gap-2 px-3 pb-3 pl-[3.75rem]"
          onDone={() => setPromoting(false)}
          onCancel={() => setPromoting(false)}
        />
      )}
    </li>
  );
}
