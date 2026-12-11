import { PromoteForm } from "@/components/PromoteForm";
import { useEffect, useState } from "react";
import { ArrowLeft, BookOpenText, Check, ExternalLink, Link2, Play, RefreshCw, RotateCcw, Send, ShieldAlert, Trash2 } from "lucide-react";
import { toast } from "sonner";
import {
  AlertDialog,
  AlertDialogCancel,
  AlertDialogContent,
  AlertDialogDescription,
  AlertDialogFooter,
  AlertDialogHeader,
  AlertDialogTitle,
} from "@/components/ui/alert-dialog";
import { Badge } from "@/components/ui/badge";
import { Button } from "@/components/ui/button";
import { Dialog, DialogContent, DialogDescription, DialogTitle } from "@/components/ui/dialog";
import { IconButton } from "@/components/ui/icon-button";
import { Input } from "@/components/ui/input";
import { Select, SelectContent, SelectItem, SelectTrigger, SelectValue } from "@/components/ui/select";
import { Skeleton } from "@/components/ui/skeleton";
import { Textarea } from "@/components/ui/textarea";
import { Age, CardNumber, ErrorState, KindChip, StatusDot } from "@/components/card-bits";
import { ApprovalPanel } from "@/components/ApprovalPanel";
import { GateNotice } from "@/components/Decisions";
import { ActionError } from "@/components/ActionError";
import { IssueText } from "@/components/IssueText";
import { PhaseProofPanel } from "@/components/PhaseProofPanel";
import { PlanPanel } from "@/components/PlanPanel";
import { ProofReview } from "@/components/ProofReview";
import { ProvingPanel } from "@/components/ProvingPanel";
import { PullRequestPanel } from "@/components/PullRequestPanel";
import { VersionsPanel } from "@/components/VersionsPanel";
import { BuildRecovery, StopRunButton } from "@/components/RunRecovery";
import { RetroPanel, RunRetroButton } from "@/components/RetroPanel";
import { useActions } from "@/lib/actions";
import { phaseLabel, useBoard, type Stage } from "@/lib/board";
import { cardLink, closeCard, useRoute } from "@/lib/route";
import { useCardPage } from "@/lib/useCardPage";
import { cn } from "@/lib/utils";
import type { CardPage as Page, Criterion, CriterionState, MoveOption, Phase, TimelineEntry } from "@/lib/engine";

const STATES: { value: CriterionState; label: string; tone: string }[] = [
  { value: "pending", label: "Pending", tone: "bg-muted text-muted-foreground" },
  { value: "proved", label: "Proved", tone: "bg-status-success-muted text-status-success-fg" },
  { value: "unproved", label: "Unproved", tone: "bg-status-danger-muted text-status-danger-fg" },
  { value: "not_applicable", label: "Not applicable", tone: "bg-status-info-muted text-status-info-fg" },
];

const KIND_LABEL: Record<string, string> = {
  moved: "Moved",
  wait_ended: "Wait ended",
  move_refused: "Refused",
  captured: "Captured",
  imported: "Imported",
  promoted: "Promoted",
  comment: "Comment",
  criterion_updated: "Criterion",
  comments_delivered: "Delivered",
  run_started: "Run started",
  run_progress: "Progress",
  run_ended: "Run ended",
  run_cap_reached: "Cap reached",
  version_kept: "Version kept",
  version_restored: "Restored",
  gate_blocked: "Blocked",
  gate_decision: "Decision",
  plan_drafted: "Plan",
  plan_approved: "Plan approved",
  plan_denied: "Plan denied",
  proving_started: "Proving",
  check_finished: "Check",
  proof_recorded: "Proof",
  proving_passed: "Proving passed",
  proving_failed: "Proving failed",
  sent_back: "Changes requested",
  unproved_approved: "Approved unproved",
  pull_request_opened: "PR opened",
  pull_request_updated: "PR updated",
  pull_request_warning: "PR warning",
  merge_gate_approved: "Gate approved",
  pull_request_merged: "Merged",
  saved_to_folder: "Saved to folder",
  save_held: "Save held",
  merge_refused: "Merge refused",
  changes_requested: "Changes asked",
  caps_changed: "Cap changed",
  teardown_failed: "Teardown failed",
  autopilot: "Autopilot",
  recovered: "Recovered",
};

const heading = "font-mono text-xs uppercase tracking-widest text-muted-foreground";

const when = (at: number) => new Date(at * 1000).toLocaleString(undefined, { dateStyle: "medium", timeStyle: "short" });
const isLink = (text: string) => /^https?:\/\//.test(text);

/**
 * One criterion and its verdict. Read-only until you ask to change it, and only offered while
 * the work is being judged (Proving or Review). Proved needs evidence, as the engine requires.
 */
function CriterionRow({ cardId, c, judging }: { cardId: number; c: Criterion; judging: boolean }) {
  const actions = useActions();
  const [editing, setEditing] = useState(false);
  const [state, setState] = useState(c.state);
  const [evidence, setEvidence] = useState(c.evidence ?? "");
  const [busy, setBusy] = useState(false);
  const tone = STATES.find((s) => s.value === c.state)?.tone ?? "";
  const missing = state === "proved" && !evidence.trim();
  const edit = () => {
    setState(c.state);
    setEvidence(c.evidence ?? "");
    setEditing(true);
  };
  const save = async (e: React.FormEvent) => {
    e.preventDefault();
    if (missing || busy) return;
    setBusy(true);
    const ok = await actions.setCriterion(cardId, c.number, state, evidence.trim() || null);
    setBusy(false);
    if (ok) setEditing(false);
  };
  return (
    <li className="flex flex-col gap-2 py-3">
      <div className="flex items-start gap-2 text-sm">
        <span className="font-mono text-xs tabular-nums text-muted-foreground">{c.number}.</span>
        <span className="min-w-0 flex-1 break-words">{c.text}</span>
        <Badge variant="outline" className={cn("border-transparent", tone)}>
          {STATES.find((s) => s.value === c.state)?.label}
        </Badge>
      </div>
      {editing ? (
        <form onSubmit={save} className="flex flex-col gap-2 pl-5">
          <div className="flex flex-wrap items-center gap-2">
            <Select value={state} onValueChange={(v) => setState(v as CriterionState)}>
              <SelectTrigger aria-label={`Verdict for criterion ${c.number}`} className="h-8 w-40">
                <SelectValue />
              </SelectTrigger>
              <SelectContent>
                {STATES.map((s) => (
                  <SelectItem key={s.value} value={s.value}>
                    {s.label}
                  </SelectItem>
                ))}
              </SelectContent>
            </Select>
            <Input
              aria-label={`Evidence link for criterion ${c.number}`}
              placeholder="Evidence link"
              value={evidence}
              className="h-8 min-w-0 flex-1"
              onChange={(e) => setEvidence(e.target.value)}
            />
          </div>
          {missing && <p className="text-xs text-muted-foreground">Proved needs a link to the proof: a check log, a screenshot or a metric.</p>}
          <div className="flex gap-2">
            <Button type="submit" size="sm" disabled={missing || busy}>
              Save verdict
            </Button>
            <Button type="button" size="sm" variant="ghost" disabled={busy} onClick={() => setEditing(false)}>
              Cancel
            </Button>
          </div>
        </form>
      ) : (
        (judging || (c.evidence && isLink(c.evidence))) && (
          <div className="flex flex-wrap items-center gap-3 pl-5">
            {judging && (
              <Button size="sm" variant="outline" aria-label={`Change the verdict of criterion ${c.number}`} onClick={edit}>
                Change verdict
              </Button>
            )}
            {c.evidence && isLink(c.evidence) && (
              <a href={c.evidence} target="_blank" rel="noreferrer" className="inline-flex items-center gap-1 py-1 text-sm underline underline-offset-4">
                Open evidence <ExternalLink className="size-3" aria-hidden />
              </a>
            )}
          </div>
        )
      )}
    </li>
  );
}

/** A card cut off by a crash or a quit: the engine marked it Failed and recorded `recovered`. */
function isRecovered(page: Page): boolean {
  if (page.card.status !== "failed") return false;
  const last = [...page.timeline].reverse().find((e) => e.kind.type !== "comment" && e.kind.type !== "autopilot");
  return last?.kind.type === "recovered";
}

/** Calm banner for a recovered card: what happened, what is safe, and the commands that exist. */
function RecoveryBanner({ page }: { page: Page }) {
  const actions = useActions();
  const { card } = page;
  const stage = useBoard().stage(card);
  const [busy, setBusy] = useState(false);
  const run = async (fn: () => Promise<boolean>) => {
    setBusy(true);
    await fn();
    setBusy(false);
  };
  let body: React.ReactNode;
  let buttons: React.ReactNode = null;
  if (stage === "building") {
    body = "The app closed while the agent was building. Nothing was lost: the work is saved. Resume continues where it stopped; Restart starts the build again from the plan.";
    buttons = <BuildRecovery page={page} />;
  } else if (stage === "proving") {
    body = "The app closed while the Checks ran. Nothing was lost. Proving has no session to resume, so run it again; the earlier results stay on the card.";
    buttons = (
      <Button size="sm" disabled={busy} onClick={() => void run(() => actions.runProving(card.id))}>
        <RotateCcw /> Run Proving again
      </Button>
    );
  } else if (stage === "planning") {
    body = "The app closed while the planning agent worked. Nothing was lost; planning simply runs again.";
    buttons = (
      <Button size="sm" disabled={busy} onClick={() => void run(() => actions.planCard(card.id))}>
        <RotateCcw /> Plan again
      </Button>
    );
  } else {
    body = "The app closed while this ran. Nothing was lost. The board has no command to restart a run in this phase; move the card back to an earlier phase with the Phase field, then start it from there.";
  }
  return (
    <section aria-label="Recovered after the app closed" className="flex flex-col gap-3 rounded-lg border bg-muted px-4 py-3">
      <div className="flex items-start gap-3">
        <RotateCcw className="mt-0.5 size-4 shrink-0 text-muted-foreground" aria-hidden />
        <div className="flex min-w-0 flex-col gap-1">
          <h3 className="text-sm font-medium">Recovered after the app closed</h3>
          <p className="text-sm text-muted-foreground">{body}</p>
        </div>
      </div>
      {buttons && <div className="flex flex-wrap gap-2 pl-7">{buttons}</div>}
    </section>
  );
}

/** A run that failed or that you stopped: why, and the ways on. */
function RunBanner({ page }: { page: Page }) {
  const actions = useActions();
  const [busy, setBusy] = useState(false);
  const { card, run } = page;
  const stage = useBoard().stage(card);
  const stopped = stage === "building" && run?.state === "stopped" && card.status === "idle" && !card.waiting;
  const failed = card.status === "failed" && !isRecovered(page);
  if (!stopped && !failed) return null;
  const last = [...page.timeline].reverse().find((e) => e.kind.type !== "comment" && e.kind.type !== "autopilot");
  const reason = stopped
    ? "The work and the agent's session are kept."
    : ((stage === "building" ? run?.reason : page.proving?.stopped) ?? last?.text ?? "No reason was recorded. The timeline below has what happened.");
  return (
    <section
      aria-label={stopped ? "Run stopped" : "Run failed"}
      className={cn("flex flex-col gap-3 rounded-lg border px-4 py-3", stopped ? "bg-muted" : "border-status-danger-border bg-status-danger-muted")}
    >
      <div className="flex min-w-0 flex-col gap-1">
        <h3 className="text-sm font-medium">{stopped ? "You stopped this run" : "This run failed"}</h3>
        <p className="whitespace-pre-wrap break-words text-sm">{reason}</p>
      </div>
      <div className="flex flex-wrap gap-2 empty:hidden">
        {stage === "building" && <BuildRecovery page={page} />}
        {failed && stage === "planning" && (
          <Button
            size="sm"
            disabled={busy}
            onClick={async () => {
              setBusy(true);
              await actions.planCard(card.id);
              setBusy(false);
            }}
          >
            <RotateCcw aria-hidden /> Plan again
          </Button>
        )}
        {failed && stage === "proving" && (
          <Button
            size="sm"
            disabled={busy}
            onClick={async () => {
              setBusy(true);
              await actions.runProving(card.id);
              setBusy(false);
            }}
          >
            <RotateCcw aria-hidden /> Run Proving again
          </Button>
        )}
      </div>
    </section>
  );
}

/** The build stopped at its cap: raise this card's, then continue the same session. */
function CapBanner({ page }: { page: Page }) {
  const actions = useActions();
  const [dollars, setDollars] = useState("");
  const [turns, setTurns] = useState("");
  const [busy, setBusy] = useState(false);
  const cents = dollars ? Math.round(Number(dollars) * 100) : null;
  const maxTurns = turns ? Math.round(Number(turns)) : null;
  const valid = (cents ?? maxTurns) !== null && (cents === null || cents > 0) && (maxTurns === null || maxTurns > 0);
  const send = async (e: React.FormEvent) => {
    e.preventDefault();
    if (!valid || busy) return;
    setBusy(true);
    if (await actions.setCardCaps(page.card.id, cents, maxTurns)) await actions.startRun(page.card.id, true);
    setBusy(false);
  };
  return (
    <form onSubmit={send} aria-label="Raise the cap" className="flex flex-col gap-2 rounded-lg border bg-muted px-4 py-3">
      <p className="text-sm">
        The build stopped at its cap. Set a higher one for this card only; the figures include what it has already used.
      </p>
      <div className="flex flex-wrap items-center gap-2">
        <Input aria-label="Cost cap in dollars" inputMode="decimal" placeholder="Cost cap ($)" value={dollars} onChange={(e) => setDollars(e.target.value)} className="h-8 w-36" />
        <Input aria-label="Turn cap" inputMode="numeric" placeholder="Turn cap" value={turns} onChange={(e) => setTurns(e.target.value)} className="h-8 w-32" />
        <Button type="submit" size="sm" disabled={!valid || busy}>
          <Play /> Raise and resume
        </Button>
      </div>
    </form>
  );
}

function stoppedAtCap(page: Page, stage: Stage): boolean {
  if (stage !== "building" || page.card.status !== "needs_you") return false;
  const last = [...page.timeline].reverse().find((e) => e.kind.type === "run_cap_reached" || e.kind.type === "run_started");
  return last?.kind.type === "run_cap_reached";
}

/** Sent back from a pull request, and no run started since. */
function awaitingRework(page: Page, stage: Stage): boolean {
  if (stage !== "building" || page.card.status !== "idle") return false;
  const last = [...page.timeline].reverse().find((e) => e.kind.type === "changes_requested" || e.kind.type === "run_started");
  return last?.kind.type === "changes_requested";
}

function TestCardBanner({ page }: { page: Page }) {
  const actions = useActions();
  const [busy, setBusy] = useState(false);
  if (!page.test_workflow) return null;
  return (
    <section aria-label="Test card" className="flex flex-wrap items-center justify-between gap-2 rounded-lg border border-status-info-border bg-status-info-muted px-4 py-3">
      <p className="text-sm">
        <Badge variant="outline" className="mr-2">Test</Badge>
        This Card is trying the {page.test_workflow} workflow. Nothing it does is delivered: no pull request, no merge, nothing sent. It is left out of Activity.
      </p>
      <Button
        size="sm"
        variant="outline"
        disabled={busy}
        onClick={async () => {
          setBusy(true);
          const ok = await actions.removeTestCard(page.card.id);
          setBusy(false);
          if (ok) closeCard();
        }}
      >
        <Trash2 /> Remove test Card
      </Button>
    </section>
  );
}

function WorkflowUpdateBanner({ page }: { page: Page }) {
  const actions = useActions();
  const [busy, setBusy] = useState(false);
  const update = page.workflow_update;
  if (!update) return null;
  const same = update.lands_in === page.card.phase;
  const skills = update.changed_skills;
  const running = page.card.status === "running";
  return (
    <section aria-label="Newer workflow version" className="flex flex-wrap items-center justify-between gap-2 rounded-lg border bg-muted px-4 py-3">
      <p className="text-sm">
        {skills.length > 0 ? (
          <>
            {skills.length === 1 ? "The skill" : "The skills"} {skills.join(", ")} {skills.length === 1 ? "has" : "have"} changed since this card started
            {" "}in {update.workflow}. It keeps the text it started with until you move it
          </>
        ) : (
          <>The {update.workflow} workflow has changed since this card started. It keeps following the old version until you move it</>
        )}
        {same ? <> and stays in {update.lands_in}.</> : <> and lands in {update.lands_in}.</>}
        {running && <span className="text-muted-foreground"> Wait for the run to stop first.</span>}
      </p>
      <Button
        size="sm"
        variant="outline"
        disabled={busy || running}
        onClick={async () => {
          setBusy(true);
          await actions.useCurrentWorkflow(page.card.id);
          setBusy(false);
        }}
      >
        <RefreshCw /> Move to the new version
      </Button>
    </section>
  );
}

/** A card waiting on a person's task: what to do, and the button that marks it done. */
function TaskPanel({ page }: { page: Page }) {
  const actions = useActions();
  const [busy, setBusy] = useState(false);
  const task = page.task;
  if (!task) return null;
  return (
    <section aria-label="Your task" className="flex flex-col gap-3 rounded-lg border bg-muted px-4 py-3">
      <h3 className={heading}>Your task: {task.phase}</h3>
      <p className="whitespace-pre-wrap text-sm">{task.instructions || "No instructions were written for this task."}</p>
      <div>
        <Button
          size="sm"
          disabled={busy}
          onClick={async () => {
            setBusy(true);
            await actions.completeTask(page.card.id);
            setBusy(false);
          }}
        >
          <Check /> Mark done
        </Button>
      </div>
    </section>
  );
}

/** A card waiting on something from outside: what, and the button that ends the wait. */
function WaitPanel({ page }: { page: Page }) {
  const actions = useActions();
  const [busy, setBusy] = useState(false);
  const wait = page.waiting_for;
  if (!wait) return null;
  return (
    <section aria-label="Waiting" className="flex flex-col gap-3 rounded-lg border bg-muted px-4 py-3">
      <h3 className={heading}>Waiting: {wait.phase}</h3>
      <p className="whitespace-pre-wrap text-sm">{wait.description || "Nothing was said about what this waits for."}</p>
      {wait.file && (
        <p className="text-xs text-muted-foreground">
          It also ends when <span className="font-mono">{wait.file}</span> appears in this card's folder.
        </p>
      )}
      <div>
        <Button
          size="sm"
          disabled={busy}
          onClick={async () => {
            setBusy(true);
            await actions.completeWait(page.card.id);
            setBusy(false);
          }}
        >
          <Check /> Mark done
        </Button>
      </div>
    </section>
  );
}

function ReworkBanner({ page }: { page: Page }) {
  const actions = useActions();
  const [busy, setBusy] = useState(false);
  return (
    <section aria-label="Changes requested" className="flex flex-wrap items-center justify-between gap-2 rounded-lg border bg-muted px-4 py-3">
      <p className="text-sm">You asked for changes. Resume the build to make them; autopilot does this too when it is on.</p>
      <Button
        size="sm"
        disabled={busy}
        onClick={async () => {
          setBusy(true);
          await actions.startRun(page.card.id, true);
          setBusy(false);
        }}
      >
        <Play /> Resume with the changes
      </Button>
    </section>
  );
}

function Entry({ e }: { e: TimelineEntry }) {
  return (
    <li className="flex gap-3 py-2 text-sm">
      <span className="w-28 shrink-0 font-mono text-xs uppercase tracking-wider text-muted-foreground">
        {KIND_LABEL[e.kind.type] ?? e.kind.type}
      </span>
      <div className="min-w-0 flex-1">
        {e.kind.type === "recovered" && <p className="font-medium">Recovered after the app closed</p>}
        <p className={cn("whitespace-pre-wrap break-words", e.kind.type === "recovered" && "text-muted-foreground")}>{e.text}</p>
        <p className="font-mono text-xs text-muted-foreground">
          {when(e.at)}
          {e.kind.type === "comment" && (e.delivered ? " · passed to the agent" : " · waiting for the next run")}
        </p>
      </div>
    </li>
  );
}

function CommentBox({ page }: { page: Page }) {
  const actions = useActions();
  const [text, setText] = useState("");
  const [sending, setSending] = useState(false);
  const send = async (e?: React.FormEvent) => {
    e?.preventDefault();
    if (!text.trim() || sending) return;
    setSending(true);
    const ok = await actions.comment(page.card.id, text);
    setSending(false);
    if (ok) setText("");
  };
  return (
    <form onSubmit={send} className="flex flex-col gap-2" aria-label="Comment">
      <label htmlFor={`comment-${page.card.id}`} className="text-sm font-medium">
        Send an update or instruction
      </label>
      <Textarea
        id={`comment-${page.card.id}`}
        rows={2}
        placeholder="Tell the agent what changed or what to do next"
        value={text}
        onChange={(e) => setText(e.target.value)}
        onKeyDown={(e) => {
          if (e.key === "Enter" && (e.metaKey || e.ctrlKey)) void send();
        }}
      />
      <div className="flex flex-wrap items-center gap-3">
        <Button type="submit" size="sm" disabled={!text.trim() || sending}>
          <Send /> Send comment
        </Button>
        <p className="text-xs text-muted-foreground">
          {page.pending_comments.length > 0
            ? `${page.pending_comments.length} comment(s) will be passed to the agent on its next run.`
            : "Recorded on the timeline and passed to the agent on its next run."}
        </p>
      </div>
    </form>
  );
}

function PromoteIdea({ page }: { page: Page }) {
  return (
    <PromoteForm
      cardId={page.card.id}
      page={page}
      idPrefix={`dialog-${page.card.id}`}
      labelClassName={heading}
      className="flex flex-col gap-2 rounded-lg border bg-card p-4 shadow-card"
    />
  );
}

function Fields({ page }: { page: Page }) {
  const { card } = page;
  const board = useBoard();
  // Only the moves the engine would make; one that passes over phases or ends the card asks first.
  const [asking, setAsking] = useState<MoveOption | null>(null);
  const pick = (phase: string) => {
    const option = page.moves.find((m) => m.phase === phase);
    if (!option) return;
    if (option.skips.length > 0 || phase === "Done") setAsking(option);
    else void board.move(card.id, phase);
  };
  const proved = page.criteria.filter((c) => c.state === "proved" || c.state === "not_applicable").length;
  const rows: [string, React.ReactNode][] = [
    ["Kind", <KindChip key="k" kind={card.kind} />],
    [
      "Phase",
      <div key="p" className="flex flex-col gap-1">
        <Select value={card.phase} onValueChange={pick} disabled={page.moves.length === 0}>
          <SelectTrigger aria-label="Phase" className="h-8 w-full">
            <SelectValue />
          </SelectTrigger>
          <SelectContent>
            {/* The phase it is in, so the field can show it. */}
            {[card.phase, ...page.moves.map((m) => m.phase)].map((p) => (
              <SelectItem key={p} value={p}>
                {p}
              </SelectItem>
            ))}
          </SelectContent>
        </Select>
        {page.moves.length === 0 && (
          <p className="text-xs text-muted-foreground">
            {card.status === "running" ? "Stop the run to move this card." : "It cannot be moved from here."}
          </p>
        )}
      </div>,
    ],
    ["Waiting", <Age key="a" since={page.since} />],
    ["Created", <span key="c" className="text-sm">{when(card.created_at)}</span>],
  ];
  if (page.criteria.length > 0 && card.kind !== "spec") rows.push(["Criteria", <span key="cr" className="text-sm tabular-nums">{proved} of {page.criteria.length} proved</span>]);
  if (page.pull_request) rows.push(["Pull request", <span key="pr" className="font-mono text-sm">#{page.pull_request.number}</span>]);
  return (
    <aside aria-label="Fields" className="lg:sticky lg:top-0 lg:self-start">
      <h3 className={cn(heading, "mb-2")}>Fields</h3>
      <dl className="grid grid-cols-2 gap-x-4 gap-y-3 rounded-lg border bg-card p-4 shadow-card lg:grid-cols-1">
        {rows.map(([k, v]) => (
          <div key={k} className="flex flex-col gap-1">
            <dt className={heading}>{k}</dt>
            <dd>{v}</dd>
          </div>
        ))}
      </dl>
      <AlertDialog open={asking !== null} onOpenChange={(open) => !open && setAsking(null)}>
        <AlertDialogContent>
          <AlertDialogHeader>
            <AlertDialogTitle>
              Move #{card.id} to {asking?.phase}?
            </AlertDialogTitle>
            <AlertDialogDescription>
              {asking && asking.skips.length > 0
                ? `The card skips ${asking.skips.join(", ")}. Nothing in ${asking.skips.length === 1 ? "that phase" : "those phases"} runs for it.`
                : "The card is finished and leaves the Workflow."}
            </AlertDialogDescription>
          </AlertDialogHeader>
          <AlertDialogFooter>
            <AlertDialogCancel autoFocus>Cancel</AlertDialogCancel>
            <Button
              onClick={() => {
                if (asking) void board.move(card.id, asking.phase);
                setAsking(null);
              }}
            >
              Move to {asking?.phase}
            </Button>
          </AlertDialogFooter>
        </AlertDialogContent>
      </AlertDialog>
    </aside>
  );
}

function BodySkeleton() {
  return (
    <div role="status" aria-label="Loading card" className="grid gap-6 p-5 lg:grid-cols-[minmax(0,1fr)_16rem]">
      <div className="flex flex-col gap-4">
        <Skeleton className="h-36 w-full" />
        <Skeleton className="h-4 w-40" />
        <Skeleton className="h-16 w-full" />
        <Skeleton className="h-4 w-32" />
        <Skeleton className="h-24 w-full" />
      </div>
      <Skeleton className="hidden h-64 w-full lg:block" />
      <span className="sr-only">Loading the card. It appears in a moment.</span>
    </div>
  );
}

/** The Spec's Tickets, with where each one is. */
function SpecTickets({ spec, onOpenCard }: { spec: number; onOpenCard: (id: number) => void }) {
  const progress = useBoard().specs?.find((s) => s.id === spec);
  if (!progress) return null;
  return (
    <section aria-label="Tickets">
      <h3 className={cn(heading, "mb-1")}>
        Tickets ({progress.shipped} of {progress.total} done)
      </h3>
      {progress.children.length === 0 ? (
        <p className="text-sm text-muted-foreground">No Tickets yet. Add sub-issues on GitHub and sync.</p>
      ) : (
        <ul className="divide-y">
          {progress.children.map((c) => (
            <li key={c.id} className="flex items-center gap-3 py-2 text-sm">
              <CardNumber id={c.id} className="w-9" />
              <Button variant="link" onClick={() => onOpenCard(c.id)} className="h-auto min-h-6 min-w-0 flex-1 justify-start p-0 text-left font-normal text-foreground">
                <span className="truncate">{c.title}</span>
              </Button>
              <span className="text-xs text-muted-foreground">{phaseLabel(c)}</span>
              <StatusDot status={c.status} className="w-24" />
            </li>
          ))}
        </ul>
      )}
    </section>
  );
}

/** The Project skills this card's run was given, so what the agent was told can be explained. */
function RunSkills({ page }: { page: Page }) {
  const skills = page.run?.skills ?? [];
  if (skills.length === 0) return null;
  return (
    <section aria-label="Skills given to the run" className="flex flex-wrap items-center gap-2 text-sm">
      <BookOpenText className="size-4 text-muted-foreground" aria-hidden />
      <h3 className="font-mono text-xs uppercase tracking-wide text-muted-foreground">Run was given</h3>
      {skills.map((s) => (
        <span key={s} className="rounded-md border bg-muted px-2 py-0.5 font-mono text-xs">
          {s}
        </span>
      ))}
    </section>
  );
}

function CardBody({ cardId, onOpenCard }: { cardId: number; onOpenCard: (id: number) => void }) {
  const { page, error, reload } = useCardPage(cardId, { pollMs: 4000 });
  const board = useBoard();
  if (!page) {
    return error ? (
      <div className="p-5">
        <ErrorState message={`Could not open this card: ${error}. Nothing was changed; sync the board and try again.`} onRetry={() => void reload()} />
      </div>
    ) : (
      <BodySkeleton />
    );
  }
  const { card } = page;
  const stage = board.stage(card);
  const waiting = page.timeline.length;
  // A card waiting on a proving decision shows that panel first, with the other founder decisions.
  const decidingProof = stage === "proving" && card.status === "needs_you";
  return (
    <div className="grid gap-6 p-5 lg:grid-cols-[minmax(0,1fr)_16rem]">
      <div className="flex min-w-0 flex-col gap-6">
        {isRecovered(page) && <RecoveryBanner page={page} />}
        <RunBanner page={page} />
        <RunSkills page={page} />
        {stoppedAtCap(page, stage) && <CapBanner page={page} />}
        {awaitingRework(page, stage) && <ReworkBanner page={page} />}
        <TestCardBanner page={page} />
        <WorkflowUpdateBanner page={page} />
        <TaskPanel page={page} />
        <PhaseProofPanel page={page} />
        <WaitPanel page={page} />
        {page.pending_approval && <ApprovalPanel cardId={card.id} pending={page.pending_approval} />}
        <ActionError cardId={card.id} />
        <IssueText key={card.id} body={page.body} />
        {card.kind === "idea" && <PromoteIdea page={page} />}
        <PlanPanel page={page} />
        {card.kind === "review" && <ProofReview page={page} onOpenCard={onOpenCard} />}
        <PullRequestPanel page={page} />
        <VersionsPanel page={page} />
        {decidingProof && <ProvingPanel page={page} />}
        {card.kind === "retro" && page.retro && (
          <section aria-label="Retro report" className="flex flex-col gap-3">
            <div className="flex flex-wrap items-center justify-between gap-2">
              <h3 className={heading}>Retro report</h3>
              <RunRetroButton />
            </div>
            <RetroPanel page={page} onOpenCard={onOpenCard} />
          </section>
        )}

        {card.kind === "spec" && <SpecTickets spec={card.id} onOpenCard={onOpenCard} />}

        {card.kind !== "retro" && card.kind !== "review" && card.kind !== "spec" && (
          <section aria-label="Acceptance criteria">
            <h3 className={cn(heading, "mb-1")}>Acceptance criteria</h3>
            {page.criteria.length === 0 ? (
              <p className="text-sm text-muted-foreground">
                {card.kind === "idea"
                  ? "An idea has no criteria yet. Write them above and promote it to a ticket."
                  : "No numbered criteria were found. Add an Acceptance criteria list to the issue body and sync."}
              </p>
            ) : (
              <ul className="divide-y">
                {page.criteria.map((c) => (
                  <CriterionRow key={`${card.id}-${c.number}`} cardId={card.id} c={c} judging={stage === "proving" || stage === "review"} />
                ))}
              </ul>
            )}
          </section>
        )}

        {!decidingProof && <ProvingPanel page={page} />}

        <section aria-label="Timeline" className="flex flex-col gap-3">
          <h3 className={heading}>Timeline ({waiting})</h3>
          <CommentBox page={page} />
          {page.timeline.length === 0 ? (
            <p className="text-sm text-muted-foreground">Nothing has happened on this card yet. Comments, criterion changes and agent runs show up here.</p>
          ) : (
            <ol className="divide-y">
              {[...page.timeline].reverse().map((e, i) => (
                <Entry key={i} e={e} />
              ))}
            </ol>
          )}
        </section>
      </div>
      <Fields page={page} />
    </div>
  );
}

/** The card in a large Dialog over the page: Esc goes back, and `?card=<n>` deep-links to it. */
export function CardDialog() {
  const route = useRoute();
  const [trail, setTrail] = useState<number[]>([]);
  useEffect(() => setTrail([]), [route.card]);
  const id = route.card;
  const shown = trail.length > 0 ? trail[trail.length - 1] : id;
  const { page } = useCardPage(shown);
  const board = useBoard();
  const stage = page ? board.stage(page.card) : null;

  return (
    <Dialog open={id !== null} onOpenChange={(open) => !open && closeCard()}>
      <DialogContent
        className="flex max-h-[94vh] min-h-[min(36rem,94vh)] w-[96vw] max-w-[1600px] flex-col gap-0 overflow-hidden p-0 max-[768px]:max-h-[94dvh]"
        aria-describedby={undefined}
        // Not the first button: its tooltip would open and swallow the first Esc.
        onOpenAutoFocus={(e) => {
          e.preventDefault();
          (e.currentTarget as HTMLElement | null)?.focus();
        }}
      >
        {shown !== null && (
          <>
            <header className="flex flex-wrap items-center gap-x-3 gap-y-2 border-b px-5 py-3 pr-14">
              {trail.length > 0 && (
                <IconButton label="Back" dense onClick={() => setTrail(trail.slice(0, -1))}>
                  <ArrowLeft />
                </IconButton>
              )}
              <CardNumber id={shown} className="text-sm" />
              <DialogTitle className="min-w-0 flex-1 basis-64 truncate text-lg leading-snug" title={page?.card.title}>
                {page ? page.card.title : `Card #${shown}`}
              </DialogTitle>
              <DialogDescription className="sr-only">Card detail. Press Escape to go back to the page.</DialogDescription>
              <div className="flex flex-wrap items-center gap-x-3 gap-y-2">
                {page && (
                  <>
                    <StatusDot status={page.card.status} />
                    {page.card.status === "running" && stage === "building" && <StopRunButton cardId={shown} />}
                    <GateNotice page={page} />
                    {page.pending_approval && (
                      <span className="inline-flex items-center gap-1 rounded-full border border-status-warning-border bg-status-warning-muted px-2 py-0.5 text-xs text-status-warning-fg">
                        <ShieldAlert className="size-3" aria-hidden />
                        Approval pending
                      </span>
                    )}
                  </>
                )}
                {page?.issue_url && (
                  <a href={page.issue_url} target="_blank" rel="noreferrer" className="inline-flex items-center gap-1 rounded-md py-1 text-xs underline underline-offset-4">
                    GitHub issue <ExternalLink className="size-3" aria-hidden />
                  </a>
                )}
                <IconButton
                  label="Copy link"
                  dense
                  onClick={() => {
                    void navigator.clipboard?.writeText(cardLink(shown)).then(
                      () => toast.success("Link copied", { description: `Opens #${shown} directly.` }),
                      () => toast.error("Could not copy the link", { description: "Copy the address from the browser bar instead." }),
                    );
                  }}
                >
                  <Link2 />
                </IconButton>
              </div>
            </header>
            <div className="min-h-0 flex-1 overflow-y-auto">
              <CardBody cardId={shown} onOpenCard={(next) => setTrail([...trail, next])} />
            </div>
          </>
        )}
      </DialogContent>
    </Dialog>
  );
}
