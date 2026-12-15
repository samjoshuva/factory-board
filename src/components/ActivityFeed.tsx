import { Markdown } from "@/components/Markdown";
import { RunningDot } from "@/components/card-bits";
import { useState } from "react";
import { Bot, CircleDot, FlaskConical, GitPullRequest, Send, TriangleAlert, User, type LucideIcon } from "lucide-react";
import { ResultBadge } from "@/components/ProvingPanel";
import { Badge } from "@/components/ui/badge";
import { Button } from "@/components/ui/button";
import { SegmentedControl } from "@/components/ui/segmented";
import { Textarea } from "@/components/ui/textarea";
import { useActions } from "@/lib/actions";
import { spanOf, usd } from "@/lib/age";
import { cn } from "@/lib/utils";
import type { CardPage, TimelineEntry } from "@/lib/engine";

/*
 * The card's timeline, grouped for reading. Grouping, labels and filters are presentation only:
 * every line is an entry the engine recorded, and nothing here decides a board rule.
 */

type Type = TimelineEntry["kind"]["type"];
type Who = "you" | "agent" | "proving" | "board";
type Filter = "all" | "you" | "agents" | "problems";

interface Item {
  /** `build` and `proving` gather the entries of one run; `entry` is a single line. */
  group: "build" | "proving" | "entry";
  entries: TimelineEntry[];
  number: number;
  /** The entry that closed the run, when one has. */
  end: Type | null;
}

const YOU: Type[] = [
  "captured",
  "promoted",
  "comment",
  "criterion_updated",
  "task_done",
  "gate_decision",
  "plan_approved",
  "plan_denied",
  "changes_requested",
  "unproved_approved",
  "merge_gate_approved",
  "pull_request_merged",
  "merged_locally",
  "version_restored",
  "caps_changed",
  "saved_to_folder",
];
const AGENT: Type[] = ["decision", "worker_started", "worker_report", "question_asked", "tool_refused", "gate_blocked", "plan_drafted", "run_started", "run_progress", "run_ended", "run_cap_reached", "usage_limit", "autopilot"];
const PROVING: Type[] = ["proving_started", "check_finished", "proof_recorded", "proving_passed", "proving_failed"];
const PROBLEMS: Type[] = ["proving_failed", "environment_problem", "run_cap_reached", "move_refused", "tool_refused", "gate_blocked", "recovered", "merge_refused", "pull_request_warning", "teardown_failed", "save_held", "plan_denied"];

/** Entries a run takes in while it is open. Anything else stands on its own. */
const IN_BUILD: Type[] = ["run_progress", "worker_started", "worker_report", "version_kept", "comments_delivered", "run_ended", "run_cap_reached", "usage_limit", "recovered"];
const IN_PROVING: Type[] = ["check_finished", "proof_recorded", "proving_passed", "proving_failed", "usage_limit"];

function whoOf(e: TimelineEntry, retro: boolean): Who {
  const t = e.kind.type;
  if (e.kind.type === "moved" || e.kind.type === "move_refused") return e.kind.by === "founder" ? "you" : "agent";
  if (e.kind.type === "wait_ended") return e.kind.file ? "board" : "you";
  // A Retro's comments are the board's own notes about its proposals.
  if (t === "comment" && retro) return "board";
  if (YOU.includes(t)) return "you";
  if (AGENT.includes(t)) return "agent";
  if (PROVING.includes(t)) return "proving";
  return "board";
}

function group(timeline: TimelineEntry[]): Item[] {
  const items: Item[] = [];
  let build: Item | null = null;
  let proving: Item | null = null;
  let provingRuns = 0;
  for (const e of timeline) {
    const t = e.kind.type;
    if (t === "run_started") {
      build = { group: "build", entries: [e], number: 0, end: null };
      items.push(build);
    } else if (t === "proving_started") {
      proving = { group: "proving", entries: [e], number: ++provingRuns, end: null };
      items.push(proving);
    } else if (build && IN_BUILD.includes(t)) {
      build.entries.push(e);
      if (t === "run_ended" || t === "run_cap_reached" || t === "usage_limit" || t === "recovered") {
        build.end = t;
        build = null;
      }
    } else if (proving && IN_PROVING.includes(t)) {
      proving.entries.push(e);
      if (t === "proving_passed" || t === "proving_failed") {
        proving.end = t;
        proving = null;
      }
    } else {
      items.push({ group: "entry", entries: [e], number: 0, end: null });
    }
  }
  // Newest first, by the latest thing that happened in each.
  return items.sort((a, b) => last(b).at - last(a).at);
}

const last = (i: Item) => i.entries[i.entries.length - 1];

const matches = (i: Item, filter: Filter, retro: boolean) => {
  if (filter === "all") return true;
  if (filter === "problems") return i.entries.some((e) => PROBLEMS.includes(e.kind.type));
  return i.entries.some((e) => (filter === "you") === (whoOf(e, retro) === "you"));
};

const time = (at: number) => new Date(at * 1000).toLocaleTimeString(undefined, { hour: "numeric", minute: "2-digit" });

function dayLabel(at: number): string {
  const day = new Date(at * 1000);
  const today = new Date();
  const yesterday = new Date(today.getFullYear(), today.getMonth(), today.getDate() - 1);
  if (day.toDateString() === today.toDateString()) return "Today";
  if (day.toDateString() === yesterday.toDateString()) return "Yesterday";
  return day.toLocaleDateString(undefined, { month: "short", day: "numeric", year: day.getFullYear() === today.getFullYear() ? undefined : "numeric" });
}

function iconOf(i: Item, retro: boolean): { Icon: LucideIcon; tone: string; who: string } {
  const e = i.entries[0];
  const problem = i.entries.some((x) => x.kind.type === "recovered" || x.kind.type === "run_cap_reached")
    ? "border-status-warning-border text-status-warning-fg"
    : PROBLEMS.includes(last(i).kind.type)
      ? "border-status-danger-border text-status-danger-fg"
      : "";
  if (i.group === "proving") {
    const passed = i.end === "proving_passed" ? "border-status-success-border text-status-success-fg" : "";
    return { Icon: FlaskConical, tone: problem || passed, who: "Proving" };
  }
  if (i.group === "build") return { Icon: Bot, tone: problem, who: "Agent" };
  if (PROBLEMS.includes(e.kind.type) && whoOf(e, retro) !== "you") return { Icon: TriangleAlert, tone: problem, who: "Problem" };
  if (e.kind.type.startsWith("pull_request")) return { Icon: GitPullRequest, tone: problem, who: "Pull request" };
  const who = whoOf(e, retro);
  if (who === "you") return { Icon: User, tone: "", who: "You" };
  if (who === "agent") return { Icon: Bot, tone: problem, who: "Agent" };
  if (who === "proving") return { Icon: FlaskConical, tone: problem, who: "Proving" };
  return { Icon: CircleDot, tone: problem, who: "Board" };
}

const Time = ({ children }: { children: React.ReactNode }) => (
  <span className="ml-auto shrink-0 whitespace-nowrap pl-2 font-mono text-xs tabular-nums text-muted-foreground">{children}</span>
);

const words = "min-w-0 whitespace-pre-wrap break-words";

/** Entries holding what a person or an agent wrote. The rest is the board's own text or command output, shown as it is. */
const WRITTEN: TimelineEntry["kind"]["type"][] = ["worker_report", "question_asked", "question_answered", "decision", "run_progress", "run_ended"];

/** One build run: how long it took, and its latest step with the earlier ones folded. */
function BuildRun({ item, running }: { item: Item; running: boolean }) {
  const [open, setOpen] = useState(false);
  const [first, ...rest] = item.entries;
  const steps = rest.length > 0 ? rest : [first];
  const shown = open ? steps : steps.slice(-1);
  const hidden = steps.length - 1;
  const took = spanOf((running ? Date.now() / 1000 : last(item).at) - first.at);
  return (
    <>
      <div className="flex min-h-7 items-center gap-2 text-sm">
        <h4 className="font-semibold">Agent build</h4>
        {running && <Badge variant="outline" className="border-transparent bg-status-info-muted text-status-info-fg"><span className="mr-1.5 inline-flex"><RunningDot /></span>Running</Badge>}
        {item.end === "run_cap_reached" && <Badge variant="outline" className="border-transparent bg-status-warning-muted text-status-warning-fg">Cap reached</Badge>}
        {item.end === "recovered" && <Badge variant="outline" className="border-transparent bg-status-warning-muted text-status-warning-fg">Cut off</Badge>}
        <Time>
          {time(first.at)}
          {(running || item.end) && ` · ${took}`}
        </Time>
      </div>
      <div className="mt-1 flex flex-col gap-1 rounded-lg border bg-card px-3 py-2 shadow-card">
        <ol className="flex flex-col gap-1">
          {shown.map((e, i) => (
            <li key={i} className="flex gap-2 text-sm">
              <span className="w-16 shrink-0 pt-0.5 font-mono text-xs tabular-nums text-muted-foreground">{time(e.at)}</span>
              <Markdown text={e.text} className="flex-1" />
            </li>
          ))}
        </ol>
        {hidden > 0 && (
          <Button variant="link" size="sm" aria-expanded={open} onClick={() => setOpen(!open)} className="h-6 self-start p-0 text-xs font-normal text-muted-foreground">
            {open ? "Hide earlier steps" : `Show ${hidden} earlier ${hidden === 1 ? "step" : "steps"}`}
          </Button>
        )}
      </div>
    </>
  );
}

/** One Proving run: what it came to, then each line it recorded. */
function ProvingRun({ item, running }: { item: Item; running: boolean }) {
  const [first, ...rest] = item.entries;
  return (
    <>
      <div className="flex min-h-7 items-center gap-2 text-sm">
        <h4 className="font-semibold">Proving run {item.number}</h4>
        {item.end && <ResultBadge status={item.end === "proving_passed" ? "passed" : "failed"} />}
        {running && <Badge variant="outline" className="border-transparent bg-status-info-muted text-status-info-fg"><span className="mr-1.5 inline-flex"><RunningDot /></span>Running</Badge>}
        <Time>
          {time(first.at)}
          {item.end && ` · ${spanOf(last(item).at - first.at)}`}
        </Time>
      </div>
      {rest.length > 0 && (
        <ul className="flex flex-col gap-1 text-sm text-muted-foreground">
          {rest.map((e, i) => (
            <li key={i} className={words}>
              {e.text}
            </li>
          ))}
        </ul>
      )}
    </>
  );
}

function Single({ e, retro }: { e: TimelineEntry; retro: boolean }) {
  if (e.kind.type === "comment") {
    return (
      <>
        <div className="flex min-h-7 items-center gap-2 text-sm">
          <h4 className="font-semibold">{retro ? "Note" : "You commented"}</h4>
          <Time>{time(e.at)}</Time>
        </div>
        <div className="mt-1 rounded-lg bg-muted px-3 py-2">
          <Markdown text={e.text} />
          {!retro && <p className="mt-0.5 text-xs text-muted-foreground">{e.delivered ? "Passed to the agent" : "Waiting for the next run"}</p>}
        </div>
      </>
    );
  }
  return (
    <div className="flex min-h-7 items-baseline pt-1 text-sm">
      {WRITTEN.includes(e.kind.type) ? (
        <Markdown text={e.text} className="flex-1" />
      ) : (
        <p className={words}>{e.kind.type === "recovered" ? `Recovered after the app closed. ${e.text}` : e.text}</p>
      )}
      <Time>{time(e.at)}</Time>
    </div>
  );
}

function CommentBox({ page }: { page: CardPage }) {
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
      <Textarea
        aria-label="Send an update or instruction"
        rows={2}
        placeholder="Tell the agent what changed or what to do next"
        value={text}
        onChange={(e) => setText(e.target.value)}
        onKeyDown={(e) => {
          if (e.key === "Enter" && (e.metaKey || e.ctrlKey)) void send();
        }}
      />
      <div className="flex flex-wrap items-center justify-between gap-2">
        <p className="text-xs text-muted-foreground">
          {page.pending_comments.length > 0
            ? `${page.pending_comments.length} ${page.pending_comments.length === 1 ? "comment" : "comments"} will be passed to the agent on its next run.`
            : "Passed to the agent on its next run."}
        </p>
        <Button type="submit" size="sm" variant="outline" disabled={!text.trim() || sending}>
          <Send /> Send comment
        </Button>
      </div>
    </form>
  );
}

const FILTERS: { value: Filter; label: string }[] = [
  { value: "all", label: "All" },
  { value: "you", label: "You" },
  { value: "agents", label: "Agents" },
  { value: "problems", label: "Problems" },
];

/** The card's activity, newest first: the comment box, then runs and events by day. */
export function ActivityFeed({ page, spent }: { page: CardPage; spent?: number }) {
  const [filter, setFilter] = useState<Filter>("all");
  const retro = page.card.kind === "retro";
  const items = group(page.timeline);
  const shown = items.filter((i) => matches(i, filter, retro));
  // Only the newest run of a running card can still be going.
  const live = page.card.status === "running" ? items.find((i) => i.group !== "entry" && !i.end) : undefined;

  return (
    <section aria-label="Activity" className="flex flex-col gap-3">
      <div className="flex flex-wrap items-center justify-between gap-2">
        <h3 className="font-mono text-xs uppercase tracking-widest text-muted-foreground">
          Activity{spent ? ` · ${usd(spent)} spent` : ""}
        </h3>
        <SegmentedControl label="Filter activity" value={filter} onChange={setFilter} options={FILTERS} />
      </div>
      <CommentBox page={page} />
      {shown.length === 0 ? (
        <p className="text-sm text-muted-foreground">
          {items.length === 0 ? "Nothing has happened on this card yet. Comments, criterion changes and agent runs show up here." : "Nothing here matches this filter."}
        </p>
      ) : (
        <ol className="flex flex-col">
          {shown.map((item, i) => {
            const day = dayLabel(last(item).at);
            const newDay = i === 0 || dayLabel(last(shown[i - 1]).at) !== day;
            const { Icon, tone, who } = iconOf(item, retro);
            const ends = i === shown.length - 1 || dayLabel(last(shown[i + 1]).at) !== day;
            return (
              <li key={`${item.entries[0].at}-${item.entries[0].kind.type}-${items.indexOf(item)}`}>
                {newDay && <p className="pb-2 pt-1 font-mono text-xs uppercase tracking-widest text-muted-foreground">{day}</p>}
                <div className="relative pb-3 pl-10">
                  {!ends && <span className="absolute bottom-0 left-3.5 top-7 w-px bg-border" aria-hidden />}
                  <span className={cn("absolute left-0 top-0 flex size-7 items-center justify-center rounded-full border bg-card text-muted-foreground", tone)}>
                    <Icon className="size-3.5" aria-hidden />
                    <span className="sr-only">{who}</span>
                  </span>
                  {item.group === "build" ? (
                    <BuildRun item={item} running={item === live} />
                  ) : item.group === "proving" ? (
                    <ProvingRun item={item} running={item === live} />
                  ) : (
                    <Single e={item.entries[0]} retro={retro} />
                  )}
                </div>
              </li>
            );
          })}
        </ol>
      )}
    </section>
  );
}
