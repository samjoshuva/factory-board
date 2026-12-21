import { HeldForProject } from "@/components/ReadinessPanel";
import { cardRef, engine } from "@/lib/engine";
import { Markdown } from "@/components/Markdown";
import { PromoteForm } from "@/components/PromoteForm";
import { StartButton } from "@/components/StartButton";
import { SpecTickets } from "@/components/SpecTickets";
import { LapseNotice, ResultSent } from "@/components/SourceNotices";
import { useEffect, useState } from "react";
import { ArrowLeft, BookOpenText, Check, ExternalLink, Play, RefreshCw, RotateCcw, ShieldAlert } from "lucide-react";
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
import { Tabs, TabsContent, TabsList, TabsTrigger } from "@/components/ui/tabs";
import { Age, CardNumber, ErrorState, KindChip, StatusDot } from "@/components/card-bits";
import { ActivityFeed } from "@/components/ActivityFeed";
import { ApprovalPanel } from "@/components/ApprovalPanel";
import { QuestionsPanel } from "@/components/QuestionsPanel";
import { GateNotice } from "@/components/Decisions";
import { ActionError } from "@/components/ActionError";
import { CardText } from "@/components/CardText";
import { IssueText } from "@/components/IssueText";
import { PhaseProofPanel } from "@/components/PhaseProofPanel";
import { PlanDecision, PlanPanel } from "@/components/PlanPanel";
import { CardKnowledgeNote, SuggestRule } from "@/components/SourceKnowledge";
import { ProofReview } from "@/components/ProofReview";
import { ProvingDecision, ProvingPanel } from "@/components/ProvingPanel";
import { PullRequestPanel } from "@/components/PullRequestPanel";
import { VersionsPanel } from "@/components/VersionsPanel";
import { StopsPanel } from "@/components/StopsPanel";
import { BlueprintDiagram } from "@/components/BlueprintDiagram";
import { BuildRecovery, StopRunButton } from "@/components/RunRecovery";
import { RetroPanel, RunRetroButton } from "@/components/RetroPanel";
import { useActions } from "@/lib/actions";
import { clockOf } from "@/lib/age";
import { useBoard, type Stage } from "@/lib/board";
import { closeCard, useRoute } from "@/lib/route";
import { useActivity } from "@/lib/useActivity";
import { useCardPage } from "@/lib/useCardPage";
import { useWide } from "@/lib/useWide";
import { cn } from "@/lib/utils";
import type { CardPage as Page, Codebase, Criterion, CriterionState, MoveOption } from "@/lib/engine";

const STATES: { value: CriterionState; label: string; tone: string }[] = [
  { value: "pending", label: "Pending", tone: "bg-muted text-muted-foreground" },
  { value: "proved", label: "Proved", tone: "bg-status-success-muted text-status-success-fg" },
  { value: "unproved", label: "Unproved", tone: "bg-status-danger-muted text-status-danger-fg" },
  { value: "not_applicable", label: "Not applicable", tone: "bg-status-info-muted text-status-info-fg" },
];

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
        <Markdown inline text={c.text} className="min-w-0 flex-1" />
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

/** Entries that comment on a card without saying how its work went. */
const isNote = (type: string) => ["comment", "autopilot", "decision", "tool_refused", "question_asked", "question_answered"].includes(type);

/** A card cut off by a crash or a quit: the engine marked it Failed and recorded `recovered`. */
function isRecovered(page: Page): boolean {
  if (page.card.status !== "failed") return false;
  const last = [...page.timeline].reverse().find((e) => !isNote(e.kind.type));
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
  const { stage: stageOf, kanban } = useBoard();
  const stage = stageOf(card);
  if (kanban?.usage.held.includes(card.id)) {
    const until = kanban.usage.pause?.until;
    return (
      <section aria-label="Paused at the usage limit" className="flex flex-col gap-1 rounded-lg border border-status-info-border bg-status-info-muted px-4 py-3">
        <h3 className="text-sm font-medium">Paused at Claude's usage limit</h3>
        <p className="text-sm">
          {until ? `It carries on by itself at ${clockOf(until)}.` : "The limit has reset. It carries on as soon as there is room for it."} The work so far is kept, and no retry was spent.
        </p>
      </section>
    );
  }
  const stopped = stage === "building" && run?.state === "stopped" && card.status === "idle" && !card.waiting;
  const failed = card.status === "failed" && !isRecovered(page);
  if (!stopped && !failed) return null;
  const last = [...page.timeline].reverse().find((e) => !isNote(e.kind.type));
  const reason = stopped
    ? run?.resumable
      ? "The work and the agent's session are kept."
      : "The work is kept. There is no agent session to resume."
    : ((stage === "building" ? run?.reason : page.proving?.stopped) ?? last?.text ?? "No reason was recorded. The activity has what happened.");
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

/**
 * What the run was told: the Project skills it was given, and above them the newer version of the
 * Card's Blueprint when there is one to move to.
 */
function RunContext({ page }: { page: Page }) {
  const actions = useActions();
  const [busy, setBusy] = useState(false);
  const update = page.blueprint_update;
  const given = page.run?.skills ?? [];
  const chips = given.length > 0 && (
    <div className="flex flex-wrap items-center gap-2 text-xs text-muted-foreground">
      <BookOpenText className="size-4" aria-hidden />
      <span>This run was given</span>
      {given.map((s) => (
        <span key={s} className="rounded-sm border bg-muted px-1.5 py-0.5 font-mono text-foreground">
          {s}
        </span>
      ))}
    </div>
  );
  if (!update) return chips ? <section aria-label="Skills given to the run">{chips}</section> : null;

  const skills = update.changed_skills;
  const title =
    skills.length > 0
      ? `${skills.join(", ")} ${skills.length === 1 ? "has a newer version" : "have newer versions"}${update.instructions_changed ? ", and so do the Orchestrator's instructions" : ""}`
      : update.instructions_changed
        ? `Newer Orchestrator instructions for ${update.blueprint}`
        : `A newer version of the ${update.blueprint} blueprint`;
  const running = page.card.status === "running";
  return (
    <section aria-label="Newer blueprint version" className="shrink-0 overflow-hidden rounded-lg border bg-card shadow-card">
      <div className="flex flex-wrap items-center gap-x-4 gap-y-3 px-4 py-3">
        <div className="flex min-w-64 flex-1 flex-col gap-1">
          <h3 className="break-words text-sm font-semibold">{title}</h3>
          <p className="max-w-[70ch] text-sm text-muted-foreground">
            This card keeps the version it started with until you move it.{" "}
            {update.lands_in === page.card.phase ? `Moving keeps it in ${update.lands_in}.` : `Moving puts it in ${update.lands_in}.`}
          </p>
        </div>
        <div className="flex flex-col items-end gap-1">
          <Button
            size="sm"
            variant="outline"
            disabled={busy || running}
            aria-describedby={running ? "version-wait" : undefined}
            onClick={async () => {
              setBusy(true);
              await actions.useCurrentBlueprint(page.card.id);
              setBusy(false);
            }}
          >
            <RefreshCw aria-hidden /> Move to the new version
          </Button>
          {running && (
            <p id="version-wait" className="text-xs text-muted-foreground">
              Wait for the run to stop first.
            </p>
          )}
        </div>
      </div>
      {chips && <div className="border-t px-4 py-2">{chips}</div>}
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
      <Markdown text={task.instructions || "No instructions were written for this task."} />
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
      <Markdown text={wait.description || "Nothing was said about what this waits for."} />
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
      <p className="text-sm">You asked for changes. Resume the build to make them; the Orchestrator does this too when it is on.</p>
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

/** Criteria are optional, so the form stays out of the way until asked for. */
function PromoteIdea({ page }: { page: Page }) {
  const [open, setOpen] = useState(false);
  if (!open) {
    return (
      <Button size="sm" variant="ghost" className="self-start" onClick={() => setOpen(true)}>
        Add criteria first
      </Button>
    );
  }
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

/** The phase, in the header: only the moves the engine would make. */
/** Where the card is built, when the Factory has several Codebases. Changeable until its first run starts. */
function CodebaseField({ page }: { page: Page }) {
  const actions = useActions();
  const [all, setAll] = useState<Codebase[]>([]);
  useEffect(() => {
    void engine.codebases().then(setAll);
  }, []);
  const current = page.codebase;
  if (!current) return null;
  const started = page.run !== null && page.run !== undefined;
  return (
    <span title={started ? "Its first run has started, so its Codebase is fixed." : current.owns}>
      <Select value={current.folder} onValueChange={(folder) => void actions.setCardCodebase(page.card.id, folder)} disabled={started}>
        <SelectTrigger aria-label={started ? `Codebase ${current.name}, fixed` : "Codebase"} className="h-8 w-32">
          <SelectValue />
        </SelectTrigger>
        <SelectContent>
          {(all.length > 0 ? all : [current]).map((c) => (
            <SelectItem key={c.folder} value={c.folder}>
              {c.name}
            </SelectItem>
          ))}
        </SelectContent>
      </Select>
    </span>
  );
}

function PhaseField({ page }: { page: Page }) {
  const { card } = page;
  const board = useBoard();
  // One that passes over phases or ends the card asks first.
  const [asking, setAsking] = useState<MoveOption | null>(null);
  const pick = (phase: string) => {
    const option = page.moves.find((m) => m.phase === phase);
    if (!option) return;
    if (option.skips.length > 0 || phase === "Done") setAsking(option);
    else void board.move(card.id, phase);
  };
  const stuck = page.moves.length > 0 ? undefined : card.status === "running" ? "Stop the run to move this card." : "It cannot be moved from here.";
  return (
    <span title={stuck}>
      <Select value={card.phase} onValueChange={pick} disabled={page.moves.length === 0}>
        <SelectTrigger aria-label={stuck ? `Phase. ${stuck}` : "Phase"} className="h-8 w-36">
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
      <AlertDialog open={asking !== null} onOpenChange={(open) => !open && setAsking(null)}>
        <AlertDialogContent>
          <AlertDialogHeader>
            <AlertDialogTitle>
              Move {cardRef(card.id)} to {asking?.phase}?
            </AlertDialogTitle>
            <AlertDialogDescription>
              {asking && asking.skips.length > 0
                ? `The card skips ${asking.skips.join(", ")}. Nothing in ${asking.skips.length === 1 ? "that phase" : "those phases"} runs for it.`
                : "The card is finished and leaves the Blueprint."}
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
    </span>
  );
}

function BodySkeleton() {
  return (
    <div role="status" aria-label="Loading card" className="grid gap-6 p-5 min-[1100px]:grid-cols-[minmax(0,1fr)_minmax(24rem,34rem)]">
      <div className="flex flex-col gap-4">
        <Skeleton className="h-36 w-full" />
        <Skeleton className="h-4 w-40" />
        <Skeleton className="h-16 w-full" />
        <Skeleton className="h-4 w-32" />
        <Skeleton className="h-24 w-full" />
      </div>
      <Skeleton className="hidden h-96 w-full min-[1100px]:block" />
      <span className="sr-only">Loading the card. It appears in a moment.</span>
    </div>
  );
}

type Tab = "brief" | "plan" | "proof" | "route";

/**
 * Under the header: what waits on you, pinned; then the card itself in tabs, opening on the one
 * its phase is about, with the activity beside it. Narrow windows scroll it as one column.
 */
function CardBody({ cardId, onOpenCard }: { cardId: number; onOpenCard: (id: number) => void }) {
  const { page, error, reload } = useCardPage(cardId, { pollMs: 4000 });
  const board = useBoard();
  const wide = useWide();
  const { data: activity } = useActivity();
  const [picked, setPicked] = useState<Tab | null>(null);
  if (!page) {
    return error ? (
      <div className="p-5">
        <ErrorState message={`Could not open this card: ${error}. Nothing was changed; sync the board and try again.`} onRetry={() => void reload()} />
      </div>
    ) : (
      <BodySkeleton />
    );
  }
  const { card, criteria } = page;
  const stage = board.stage(card);
  const retro = card.kind === "retro";

  const evidence = page.proof_files.length > 0 || page.approval_question !== null;
  const proof = evidence || card.kind === "review" || page.proving !== null || stage === "proving" || page.versions.length > 0;
  const plan = page.plan !== null || stage === "planning" || (stage === "inbox" && (card.kind === "ticket" || card.kind === "idea") && criteria.length > 0);
  const tabs: { value: Tab; label: string }[] = [{ value: "brief", label: retro ? "Report" : "Brief" }];
  if (plan) tabs.push({ value: "plan", label: "Plan" });
  if (proof) tabs.push({ value: "proof", label: "Proof" });
  // A Retro report and a Spec walk no Blueprint of their own.
  const drawn = retro || card.kind === "spec" ? null : page.diagram;
  if (drawn) tabs.push({ value: "route", label: "Route" });
  const wanted: Tab = picked ?? (stage === "planning" ? "plan" : evidence || stage === "proving" || stage === "review" ? "proof" : "brief");
  const tab = tabs.some((t) => t.value === wanted) ? wanted : "brief";

  const criteriaShown = !retro && card.kind !== "review" && card.kind !== "spec";
  const proved = criteria.filter((c) => c.state === "proved" || c.state === "not_applicable").length;
  const panel = cn("flex flex-col gap-6 data-[state=inactive]:hidden", wide && "min-h-0 flex-1 overflow-y-auto p-5");

  return (
    <div className={cn("flex flex-col", wide && "min-h-0 flex-1")}>
      {/* Everything waiting on you. Gone when nothing is. */}
      <div className={cn("flex shrink-0 flex-col gap-3 border-b px-5 py-3 empty:hidden", wide && "max-h-[45%] overflow-y-auto")}>
        <ActionError cardId={card.id} />
        <LapseNotice page={page} onAnswered={(choice) => {
          void board.refresh();
          if (choice === "delete") closeCard();
          else void reload();
        }} />
        {isRecovered(page) && <RecoveryBanner page={page} />}
        <RunBanner page={page} />
        <HeldForProject card={page.card.id} />
        {stoppedAtCap(page, stage) && <CapBanner page={page} />}
        {awaitingRework(page, stage) && <ReworkBanner page={page} />}
        {page.pending_approval && <ApprovalPanel cardId={card.id} pending={page.pending_approval} />}
        <QuestionsPanel mine={page.questions_for_founder} others={[]} />
        <TaskPanel page={page} />
        <WaitPanel page={page} />
        <PlanDecision page={page} />
        <ProvingDecision page={page} />
        <PullRequestPanel page={page} />
        <RunContext page={page} />
      </div>

      <div className={cn("flex flex-col", wide && "grid min-h-0 flex-1 grid-cols-[minmax(0,1fr)_minmax(22rem,30rem)] grid-rows-[minmax(0,1fr)]")}>
        <Tabs value={tab} onValueChange={(v) => setPicked(v as Tab)} className={cn("flex min-w-0 flex-col", wide ? "min-h-0" : "gap-4 p-5")}>
          {tabs.length > 1 && (
            <TabsList aria-label="Card" className={cn("shrink-0 self-start", wide && "w-full self-stretch border-b px-4 py-2")}>
              {tabs.map((t) => (
                <TabsTrigger key={t.value} value={t.value}>
                  {t.label}
                </TabsTrigger>
              ))}
            </TabsList>
          )}

          <TabsContent value="brief" forceMount className={panel}>
            {card.origin.source === "board" ? <CardText key={card.id} cardId={card.id} body={page.body} /> : <IssueText key={card.id} body={page.body} />}
            {card.kind === "idea" && <PromoteIdea page={page} />}
            <ResultSent page={page} heading={heading} />
            {retro && page.retro && (
              <section aria-label="Retro report" className="flex flex-col gap-3">
                <div className="flex flex-wrap items-center justify-between gap-2">
                  <h3 className={heading}>Retro report</h3>
                  <RunRetroButton />
                </div>
                <RetroPanel page={page} onOpenCard={onOpenCard} />
              </section>
            )}
            <SpecTickets spec={card.id} heading={heading} onOpenCard={onOpenCard} />
            {criteriaShown && (
              <section aria-label="Acceptance criteria">
                <h3 className={cn(heading, "mb-1")}>
                  Acceptance criteria
                  {criteria.length > 0 && ` · ${proved} of ${criteria.length} proved`}
                </h3>
                {criteria.length === 0 ? (
                  <p className="text-sm text-muted-foreground">
                    {card.kind === "idea"
                      ? "None yet. Press Start to go without them."
                      : "No numbered criteria were found. Add an Acceptance criteria list to the issue body and sync."}
                  </p>
                ) : (
                  <ul className="divide-y">
                    {criteria.map((c) => (
                      <CriterionRow key={`${card.id}-${c.number}`} cardId={card.id} c={c} judging={stage === "proving" || stage === "review"} />
                    ))}
                  </ul>
                )}
              </section>
            )}
            {page.knowledge && <CardKnowledgeNote knowledge={page.knowledge} />}
            {card.origin.source === "dpaperwork" && <SuggestRule key={card.id} card={card.id} />}
            <QuestionsPanel mine={[]} others={page.questions_earlier} />
          </TabsContent>

          {plan && (
            <TabsContent value="plan" forceMount className={panel}>
              <PlanPanel page={page} />
            </TabsContent>
          )}

          {proof && (
            <TabsContent value="proof" forceMount className={panel}>
              <PhaseProofPanel page={page} />
              {card.kind === "review" && <ProofReview page={page} onOpenCard={onOpenCard} />}
              <ProvingPanel page={page} />
              <VersionsPanel page={page} />
            </TabsContent>
          )}

          {drawn && (
            <TabsContent value="route" className={panel}>
              <BlueprintDiagram diagram={drawn.diagram} route={drawn.route} label={`Route of card ${card.id} through the ${drawn.blueprint} blueprint`} />
            </TabsContent>
          )}
        </Tabs>
        <div className={cn("min-w-0 border-t p-5", wide && "overflow-y-auto border-l border-t-0")}>
          <StopsPanel page={page} />
          <ActivityFeed key={card.id} page={page} spent={activity?.cards.find((c) => c.card === card.id)?.cost_usd} />
        </div>
      </div>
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
        className="flex h-[min(60rem,calc(100vh-var(--titlebar)-1.5rem))] w-[96vw] max-w-[1600px] flex-col gap-0 overflow-hidden p-0 max-[768px]:max-h-[94dvh]"
        aria-describedby={undefined}
        // Not the first button: its tooltip would open and swallow the first Esc.
        onOpenAutoFocus={(e) => {
          e.preventDefault();
          (e.currentTarget as HTMLElement | null)?.focus();
        }}
      >
        {shown !== null && (
          <>
            <header className="flex flex-col gap-2 border-b px-5 py-3">
              <div className="flex min-w-0 items-center gap-3 pr-10">
                {trail.length > 0 && (
                  <IconButton label="Back" dense onClick={() => setTrail(trail.slice(0, -1))}>
                    <ArrowLeft />
                  </IconButton>
                )}
                <CardNumber id={shown} className="text-sm" />
                <DialogTitle className="min-w-0 flex-1 truncate text-lg leading-snug" title={page?.card.title}>
                  {page ? page.card.title : `Card #${shown}`}
                </DialogTitle>
              </div>
              <DialogDescription className="sr-only">Card detail. Press Escape to go back to the page.</DialogDescription>
              {page && (
                <div className="flex flex-wrap items-center gap-x-3 gap-y-2">
                  <PhaseField key={shown} page={page} />
                  <CodebaseField key={`codebase-${shown}`} page={page} />
                  <StatusDot status={page.card.status} />
                  <StartButton page={page} />
                  {page.card.status === "running" && stage === "building" && <StopRunButton cardId={shown} />}
                  <GateNotice page={page} />
                  {page.pending_approval && (
                    <span className="inline-flex items-center gap-1 rounded-full border border-status-warning-border bg-status-warning-muted px-2 py-0.5 text-xs text-status-warning-fg">
                      <ShieldAlert className="size-3" aria-hidden />
                      Approval pending
                    </span>
                  )}
                  <KindChip kind={page.card.kind} />
                  <span className="text-xs text-muted-foreground">
                    <Age since={page.since} /> in this state · Created {when(page.card.created_at)}
                  </span>
                  {page.issue_url && (
                    <a href={page.issue_url} target="_blank" rel="noreferrer" className="ml-auto inline-flex items-center gap-1 rounded-md py-1 text-xs underline underline-offset-4">
                      {page.card.origin.source === "github" ? "GitHub issue" : "Open in dpaperwork"} <ExternalLink className="size-3" aria-hidden />
                    </a>
                  )}
                </div>
              )}
            </header>
            <div className="flex min-h-0 flex-1 flex-col overflow-y-auto">
              <CardBody key={shown} cardId={shown} onOpenCard={(next) => setTrail([...trail, next])} />
            </div>
          </>
        )}
      </DialogContent>
    </Dialog>
  );
}
