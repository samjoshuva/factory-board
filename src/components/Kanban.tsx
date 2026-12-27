import { cardRef } from "@/lib/engine";
import { useMemo, useState, type ReactNode } from "react";
import { ArrowDown, ArrowUp, CheckCheck, Hammer, TriangleAlert, Hourglass, ListFilter, Loader, Pause, Rows3, Search, StretchHorizontal, X, type LucideIcon } from "lucide-react";
import { IconButton } from "@/components/ui/icon-button";
import { Input } from "@/components/ui/input";
import { Popover, PopoverContent, PopoverTrigger } from "@/components/ui/popover";
import { SegmentedControl } from "@/components/ui/segmented";
import { Select, SelectContent, SelectItem, SelectTrigger, SelectValue } from "@/components/ui/select";
import { Skeleton } from "@/components/ui/skeleton";
import { ImportHint } from "@/components/SyncRow";
import { Button } from "@/components/ui/button";
import { Age, CardNumber, ErrorState, KIND_META, KindChip, STATUS_META, StatusDot } from "@/components/card-bits";
import { BuildAsWritten } from "@/components/BuildAsWritten";
import { GettingStarted, useGettingStarted } from "@/components/GettingStarted";
import { NeedsYouList } from "@/components/NeedsYouList";
import { ProjectNotReadyRow } from "@/components/ReadinessPanel";
import { useActions } from "@/lib/actions";
import { useBoard } from "@/lib/board";
import { repoForRun, useRepoFolder } from "@/lib/repoFolder";
import { navigate, openCard } from "@/lib/route";
import { prefetchCardPage } from "@/lib/useCardPage";
import { useDensity, type Density } from "@/lib/prefs";
import { focusCapture, useQueue, useUi } from "@/lib/ui";
import { cn } from "@/lib/utils";
import type { Card, CardKind, KanbanColumn, Status, StepType } from "@/lib/engine";

type PhaseKind = "resting" | "working" | "terminal";

/** How a column looks follows its Step type: a person moves resting columns on, the board works the others. */
function columnKind(col: KanbanColumn, last: boolean): PhaseKind {
  if (last) return "terminal";
  return col.step === "agent" || col.step === "checks" ? "working" : "resting";
}

const STEP_LABEL: Record<StepType, string> = {
  agent: "Agent",
  checks: "Checks",
  approval: "Approval",
  task: "Task",
};

const KIND: Record<PhaseKind, { label: string; icon: LucideIcon; column: string; head: string }> = {
  resting: { label: "Resting", icon: Pause, column: "border-dashed bg-muted", head: "text-muted-foreground" },
  working: { label: "Working", icon: Loader, column: "border-status-info-border bg-status-info-muted", head: "text-status-info-fg" },
  terminal: { label: "Terminal", icon: CheckCheck, column: "border-status-success-border bg-status-success-muted", head: "text-status-success-fg" },
};

/** Each card, with the Tickets it carries that are in the same list taken in under it. */
function groupByPullRequest(cards: Card[], carries: Record<number, number[]>): { card: Card; tickets: Card[] }[] {
  const taken = new Set(cards.flatMap((c) => carries[c.id] ?? []));
  return cards
    .filter((c) => !taken.has(c.id))
    .map((card) => ({ card, tickets: cards.filter((t) => carries[card.id]?.includes(t.id)) }));
}

/** Where a waiting card can go in the start order. `drop` puts the dragged card in this one's place; false when it is not waiting too. */
interface StartOrder {
  up?: () => void;
  down?: () => void;
  drop: (dragged: number) => boolean;
}

/**
 * `waitingAt` is the 1-based place in the start order of a card waiting for its turn. `held` is a card
 * Claude's usage limit stopped: it carries on by itself. `carried` are the Tickets of a Review card
 * that stand in the same column: they are drawn inside it, so a pull request and its work read as one.
 */
function KanbanCard({ card, since, compact, waitingAt, held, sameTitleAs, carried, codebase, order }: { card: Card; since?: number; compact: boolean; waitingAt?: number; held: boolean; sameTitleAs?: string; carried?: ReactNode; codebase?: string; order?: StartOrder }) {
  const { focusedId } = useUi();
  const s = STATUS_META[card.status];
  const Icon = s.icon;
  const attention = card.status === "needs_you";
  return (
    <li
      draggable
      data-card-row={card.id}
      onPointerEnter={() => prefetchCardPage(card.id)}
      onFocus={() => prefetchCardPage(card.id)}
      onDragStart={(e) => {
        // A carried Ticket's drag must not be taken over by the Review card around it.
        e.stopPropagation();
        e.dataTransfer.setData("text/plain", String(card.id));
        e.dataTransfer.effectAllowed = "move";
      }}
      onDrop={(e) => {
        // Taken here, the drop is a new place in the order; otherwise the column takes it as a move.
        if (order?.drop(Number(e.dataTransfer.getData("text/plain")))) {
          e.preventDefault();
          e.stopPropagation();
        }
      }}
      className={cn(
        "cursor-grab rounded-md border text-sm text-card-foreground active:cursor-grabbing",
        sameTitleAs === undefined ? "bg-card shadow-card" : "bg-muted",
        attention && "border-status-warning-border",
        card.status === "failed" && "border-status-danger-border",
        focusedId === card.id && "ring-2 ring-ring",
      )}
    >
      <Button
        variant="ghost"
        aria-label={`Open ${cardRef(card.id)}: ${card.title}`}
        onClick={() => openCard(card.id)}
        className={cn(
          "h-auto w-full justify-start rounded-md p-2 text-left font-normal hover:bg-accent/50",
          compact ? "items-center gap-2" : "flex-col items-stretch gap-1.5",
        )}
      >
        {compact ? (
          <>
            <CardNumber id={card.id} />
            <span className="min-w-0 flex-1 truncate">{card.title}</span>
            {held ? <Hourglass className="!size-3.5 shrink-0 text-status-info-fg" aria-label="Paused, carries on by itself" /> : waitingAt ? <Hourglass className="!size-3.5 shrink-0 text-muted-foreground" aria-label={`Waiting, number ${waitingAt} to start`} /> : null}
            <Icon className={cn("!size-3.5 shrink-0", s.text)} aria-label={s.label} />
          </>
        ) : (
          <>
            <span className="flex flex-wrap items-center gap-x-2 gap-y-1">
              <CardNumber id={card.id} />
              <KindChip kind={card.kind} />
              {codebase ? <span className="rounded border px-1.5 font-mono text-xs uppercase text-muted-foreground" title="The Codebase this card is built in">{codebase}</span> : null}
              <span className="ml-auto">
                <Age since={since ?? card.created_at} />
              </span>
            </span>
            {/* A Review card usually takes its Ticket's title: say it once. */}
            {sameTitleAs === card.title ? null : <span className="line-clamp-3 whitespace-normal break-words">{card.title}</span>}
            <span className={cn("flex items-center gap-1.5 text-xs", s.text)}>
              {attention || card.status === "failed" ? <Icon className="!size-3" aria-hidden /> : null}
              {attention || card.status === "failed" ? s.label : <StatusDot status={card.status} />}
              {held ? (
                <span className="ml-auto flex items-center gap-1 font-mono text-status-info-fg" title="Claude's usage limit stopped this. It carries on by itself.">
                  <Hourglass className="!size-3" aria-hidden />
                  Paused
                </span>
              ) : waitingAt ? (
                <span className="ml-auto flex items-center gap-1 font-mono text-muted-foreground">
                  <Hourglass className="!size-3" aria-hidden />
                  Waiting, {waitingAt === 1 ? "next" : `number ${waitingAt}`}
                </span>
              ) : null}
            </span>
          </>
        )}
      </Button>
      {!compact && (order?.up || order?.down) && (
        <div className="flex justify-end px-1 pb-1">
          <IconButton dense label="Start sooner" accessibleName={`Start ${cardRef(card.id)} sooner`} disabled={!order.up} onClick={order.up}>
            <ArrowUp />
          </IconButton>
          <IconButton dense label="Start later" accessibleName={`Start ${cardRef(card.id)} later`} disabled={!order.down} onClick={order.down}>
            <ArrowDown />
          </IconButton>
        </div>
      )}
      {carried}
    </li>
  );
}

export function Kanban() {
  const { kanban, review, cards: known, error, refresh, moveToColumn, reorderReady, chooseBlueprint } = useBoard();
  const actions = useActions();
  useRepoFolder();
  const folder = repoForRun();
  const starting = useGettingStarted(kanban !== null && known.length === 0) && !!folder && kanban !== null;
  const [density, setDensity] = useDensity();
  const [search, setSearch] = useState("");
  const [kind, setKind] = useState<CardKind | "all">("all");
  const [status, setStatus] = useState<Status | "all">("all");
  const [over, setOver] = useState<number | null>(null);
  const compact = density === "compact";

  const q = search.trim().toLowerCase().replace(/^#/, "");
  const columns = useMemo(
    () =>
      (kanban?.columns ?? []).map((col) => {
        const cards = col.cards.filter(
          (c) =>
            (kind === "all" || c.kind === kind) &&
            (status === "all" || c.status === status) &&
            (!q || String(c.id).includes(q) || c.title.toLowerCase().includes(q)),
        );
        return { ...col, cards, groups: groupByPullRequest(cards, kanban?.carries ?? {}) };
      }),
    [kanban, kind, status, q],
  );
  // The keyboard walks the cards in the order they are drawn.
  useQueue(useMemo(() => columns.flatMap((c) => c.groups.flatMap((g) => [g.card.id, ...g.tickets.map((t) => t.id)])), [columns]));

  const total = kanban?.columns.reduce((n, c) => n + c.cards.length, 0) ?? 0;
  const filtering = kind !== "all" || status !== "all" || q !== "";

  const drop = (e: React.DragEvent, column: number) => {
    e.preventDefault();
    setOver(null);
    const id = Number(e.dataTransfer.getData("text/plain"));
    if (id) void moveToColumn(id, column);
  };

  // The start order runs through every Blueprint, so a place in this column is looked up in the whole of it.
  const orderOf = (id: number, waiting: number[]): StartOrder | undefined => {
    const at = waiting.indexOf(id);
    if (at < 0) return undefined;
    const placeOf = (other: number) => review?.ready.findIndex((c) => c.id === other) ?? -1;
    const to = (card: number, other: number | undefined) => (other === undefined || placeOf(other) < 0 ? undefined : () => void reorderReady(card, placeOf(other)));
    return {
      up: to(id, waiting[at - 1]),
      down: to(id, waiting[at + 1]),
      drop: (dragged) => {
        if (!waiting.includes(dragged)) return false;
        setOver(null);
        if (dragged !== id) to(dragged, id)?.();
        return true;
      },
    };
  };

  return (
    <div className="flex min-h-0 flex-1 flex-col">
      <header className="flex flex-wrap items-center gap-x-3 gap-y-2 border-b px-4 py-3 sm:px-6">
        <h1 className="text-xl font-semibold">Board</h1>
        {kanban && kanban.blueprints.length > 1 && (
          <Select value={kanban.blueprint} onValueChange={chooseBlueprint}>
            <SelectTrigger aria-label="Blueprint" className="h-8 w-36 lg:w-44">
              <SelectValue />
            </SelectTrigger>
            <SelectContent>
              {kanban.blueprints.map((name) => (
                <SelectItem key={name} value={name}>
                  {name}
                </SelectItem>
              ))}
            </SelectContent>
          </Select>
        )}
        <span className="hidden font-mono text-xs tabular-nums text-muted-foreground xl:inline">{kanban ? `${total} cards` : ""}</span>
        <div className="relative">
          <Search className="pointer-events-none absolute left-2.5 top-1/2 size-4 -translate-y-1/2 text-muted-foreground" aria-hidden />
          <Input
            aria-label="Search cards by number or title"
            placeholder="Search number or title"
            value={search}
            onChange={(e) => setSearch(e.target.value)}
            className="h-8 w-40 pl-8 lg:w-52"
          />
        </div>
        <Popover>
          <PopoverTrigger asChild>
            <Button size="sm" variant={kind !== "all" || status !== "all" ? "secondary" : "outline"}>
              <ListFilter aria-hidden /> Filter{kind !== "all" || status !== "all" ? ` (${[kind, status].filter((v) => v !== "all").length})` : ""}
            </Button>
          </PopoverTrigger>
          <PopoverContent align="start" aria-label="Filter cards" className="flex w-52 flex-col gap-2">
            <Select value={kind} onValueChange={(v) => setKind(v as CardKind | "all")}>
              <SelectTrigger aria-label="Filter by kind" className="h-8 w-full">
                <SelectValue />
              </SelectTrigger>
              <SelectContent>
                <SelectItem value="all">All kinds</SelectItem>
                {(Object.keys(KIND_META) as CardKind[]).map((k) => (
                  <SelectItem key={k} value={k}>
                    {KIND_META[k].label}
                  </SelectItem>
                ))}
              </SelectContent>
            </Select>
            <Select value={status} onValueChange={(v) => setStatus(v as Status | "all")}>
              <SelectTrigger aria-label="Filter by status" className="h-8 w-full">
                <SelectValue />
              </SelectTrigger>
              <SelectContent>
                <SelectItem value="all">All statuses</SelectItem>
                {(Object.keys(STATUS_META) as Status[]).map((s) => (
                  <SelectItem key={s} value={s}>
                    {STATUS_META[s].label}
                  </SelectItem>
                ))}
              </SelectContent>
            </Select>
          </PopoverContent>
        </Popover>
        {filtering && (
          <IconButton
            label="Clear filters"
            onClick={() => {
              setSearch("");
              setKind("all");
              setStatus("all");
            }}
          >
            <X />
          </IconButton>
        )}
        <span className="flex-1" />
        <BuildAsWritten />
        {(review?.ready.length ?? 0) > 0 && (
          <Button size="sm" variant="outline" onClick={() => void actions.runBuilder()}>
            <Hammer aria-hidden /> Run builder
          </Button>
        )}
        <NeedsYouList />
        <SegmentedControl<Density>
          label="Card density"
          value={density}
          onChange={setDensity}
          options={[
            { value: "comfortable", label: "Comfortable", icon: <StretchHorizontal className="size-3.5" />, iconOnly: true },
            { value: "compact", label: "Compact", icon: <Rows3 className="size-3.5" />, iconOnly: true },
          ]}
        />
      </header>

      {kanban && kanban.conflicts.length > 0 && (
        <ul className="flex flex-col gap-1 border-b border-status-warning-border bg-status-warning-muted px-4 py-2 text-sm text-status-warning-fg sm:px-6" aria-label="Cards the board cannot place">
          {kanban.conflicts.map((c) => (
            <li key={c.card} className="flex items-start gap-2">
              <TriangleAlert className="mt-0.5 size-4 shrink-0" aria-hidden />
              <span>
                <CardNumber id={c.card} /> stays in the Inbox: {c.reason}
              </span>
            </li>
          ))}
        </ul>
      )}

      {kanban && (
        <div className="flex flex-col gap-3 px-4 pt-4 empty:hidden">
          <ProjectNotReadyRow onOpen={() => navigate("blueprints")} />
          {starting && <GettingStarted folder={folder} hasWork={known.length > 0} />}
        </div>
      )}

      {error && !kanban ? (
        <div className="p-6">
          <ErrorState message={error} onRetry={() => void refresh()} />
        </div>
      ) : !kanban ? (
        <div className="flex flex-1 gap-3 overflow-hidden p-4" role="status" aria-label="Loading the board">
          {[3, 2, 4, 2].map((rows, i) => (
            <div key={i} className="flex h-fit w-60 shrink-0 flex-col gap-2 rounded-lg border bg-muted p-2">
              <Skeleton className="h-4 w-20 bg-accent" />
              {Array.from({ length: rows }, (_, j) => (
                <Skeleton key={j} className="h-20 w-full bg-accent" />
              ))}
            </div>
          ))}
          <span className="sr-only">Loading the board. It appears in a moment.</span>
        </div>
      ) : (
        <>
          {total === 0 && !filtering && (
            <div className="flex flex-wrap items-center gap-x-4 gap-y-2 px-4 pt-4 empty:hidden">
              {/* Getting started already says how to add the first piece of work. */}
              {!starting && (
                <>
                  <div className="min-w-0 flex-1 basis-80">
                    <h2 className="text-sm font-medium">No cards yet</h2>
                    <p className="text-sm text-muted-foreground">Press c, say what needs doing and press Enter. Work starts, and it comes back to you to check.</p>
                  </div>
                  <Button onClick={focusCapture}>Add work</Button>
                </>
              )}
              <ImportHint />
            </div>
          )}
          <div className="flex min-h-0 flex-1 gap-2 overflow-x-auto p-4">
            {columns.map((col, index) => {
              const kindMeta = KIND[columnKind(col, index === columns.length - 1)];
              const KindIcon = kindMeta.icon;
              const empty = col.cards.length === 0;
              const step = col.step ? STEP_LABEL[col.step] : null;
              return (
                <section
                  key={`${index}-${col.name}`}
                  aria-label={`${col.name}, ${step ? `${step.toLowerCase()} step` : kindMeta.label.toLowerCase()}, ${col.cards.length} cards${col.waiting.length ? `, ${col.waiting.length} waiting` : ""}`}
                  onDragOver={(e) => {
                    e.preventDefault();
                    setOver(index);
                  }}
                  onDragLeave={(e) => {
                    if (!e.currentTarget.contains(e.relatedTarget as Node | null)) setOver((o) => (o === index ? null : o));
                  }}
                  onDrop={(e) => drop(e, index)}
                  className={cn(
                    "flex flex-col rounded-lg border",
                    kindMeta.column,
                    "min-w-36 flex-1 p-2",
                    compact ? "max-w-56" : "max-w-64",
                    over === index && "ring-2 ring-ring",
                  )}
                >
                  <h2 className={cn("mb-2 flex items-center justify-between px-1 font-mono text-xs uppercase tracking-widest", kindMeta.head)}>
                    <span className="flex items-center gap-1.5">
                      <KindIcon className="size-3" aria-hidden />
                      <span className="truncate">{col.name}</span>
                    </span>
                    <span className="tabular-nums">{col.cards.length}</span>
                  </h2>
                  <p className={cn("-mt-1 mb-2 px-1 text-xs", kindMeta.head)}>{step ? `${kindMeta.label}, ${step.toLowerCase()}` : kindMeta.label}</p>
                  {empty ? (
                    <p className="rounded-md border border-dashed px-2 py-4 text-center text-xs text-muted-foreground">
                      {over === index ? `Drop here to move to ${col.name}` : "No cards"}
                    </p>
                  ) : (
                    <ul className={cn("flex min-h-0 flex-1 flex-col overflow-y-auto", compact ? "gap-1" : "gap-2")}>
                      {col.groups.map(({ card, tickets }) => {
                        const draw = (c: Card, extra?: { sameTitleAs?: string; carried?: ReactNode }) => (
                          <KanbanCard key={c.id} card={c} since={kanban?.since[c.id]} compact={compact} waitingAt={col.waiting.indexOf(c.id) + 1 || undefined} held={kanban?.usage.held.includes(c.id) ?? false} codebase={kanban?.codebases?.[c.id]} order={orderOf(c.id, col.waiting)} {...extra} />
                        );
                        return draw(card, {
                          carried: tickets.length > 0 && (
                            <ul aria-label={`Tickets in ${cardRef(card.id)}`} className="flex flex-col gap-1 px-1 pb-1">
                              {tickets.map((t) => draw(t, { sameTitleAs: card.title }))}
                            </ul>
                          ),
                        });
                      })}
                    </ul>
                  )}
                </section>
              );
            })}
          </div>
        </>
      )}
    </div>
  );
}
