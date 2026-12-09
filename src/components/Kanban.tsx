import { useCallback, useEffect, useState } from "react";
import { AlertTriangle, CheckCheck, Circle, Hand, Loader, Lock, Pause, Play, type LucideIcon } from "lucide-react";
import { CardPage } from "@/components/CardPage";
import { cn } from "@/lib/utils";
import { engine, type Card, type Kanban as KanbanData, type Phase, type Status } from "@/lib/engine";

type PhaseKind = "resting" | "working" | "terminal";

const PHASES: Record<Phase, { label: string; kind: PhaseKind }> = {
  inbox: { label: "Inbox", kind: "resting" },
  planning: { label: "Planning", kind: "working" },
  ready: { label: "Ready", kind: "resting" },
  building: { label: "Building", kind: "working" },
  proving: { label: "Proving", kind: "working" },
  review: { label: "Review", kind: "resting" },
  shipped: { label: "Shipped", kind: "terminal" },
};

const KIND: Record<PhaseKind, { label: string; icon: LucideIcon; column: string; head: string }> = {
  resting: {
    label: "Resting",
    icon: Pause,
    column: "border-dashed bg-muted",
    head: "text-muted-foreground",
  },
  working: {
    label: "Working",
    icon: Loader,
    column: "border-status-info-border bg-status-info-muted",
    head: "text-status-info-fg",
  },
  terminal: {
    label: "Terminal",
    icon: CheckCheck,
    column: "border-status-success-border bg-status-success-muted",
    head: "text-status-success-fg",
  },
};

const STATUS: Record<Status, { label: string; icon: LucideIcon; tone: string }> = {
  idle: { label: "Idle", icon: Circle, tone: "text-muted-foreground" },
  running: { label: "Running", icon: Play, tone: "text-status-info-fg" },
  needs_you: { label: "Needs you", icon: Hand, tone: "text-status-warning-fg" },
  failed: { label: "Failed", icon: AlertTriangle, tone: "text-status-danger-fg" },
  blocked: { label: "Blocked", icon: Lock, tone: "text-muted-foreground" },
};

function KanbanCard({ card, onOpen }: { card: Card; onOpen: (id: number) => void }) {
  const s = STATUS[card.status];
  const Icon = s.icon;
  return (
    <li
      draggable
      tabIndex={0}
      role="button"
      aria-label={`Open card #${card.id}: ${card.title}`}
      onClick={() => onOpen(card.id)}
      onKeyDown={(e) => (e.key === "Enter" || e.key === " ") && onOpen(card.id)}
      onDragStart={(e) => {
        e.dataTransfer.setData("text/plain", String(card.id));
        e.dataTransfer.effectAllowed = "move";
      }}
      className={cn(
        "cursor-grab rounded-md border bg-card p-2 text-sm text-card-foreground shadow-card active:cursor-grabbing",
        card.status === "needs_you" && "border-status-warning-border",
        card.status === "failed" && "border-status-danger-border",
      )}
    >
      <p className="font-mono text-xs text-muted-foreground">#{card.id}</p>
      <p className="mt-0.5">{card.title}</p>
      <p className={cn("mt-1.5 flex items-center gap-1 text-xs", s.tone)} aria-label={`Status: ${s.label}`}>
        <Icon className="size-3" aria-hidden />
        {s.label}
      </p>
    </li>
  );
}

export function Kanban() {
  const [data, setData] = useState<KanbanData | null>(null);
  const [over, setOver] = useState<Phase | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [open, setOpen] = useState<number | null>(null);
  const [version, setVersion] = useState(0);

  const load = useCallback(async () => {
    try {
      setData(await engine.kanban());
    } catch (e) {
      setError(`Could not load the board: ${String(e)}. Restart the app and try again.`);
    }
  }, []);

  useEffect(() => {
    void load();
  }, [load]);

  const drop = async (e: React.DragEvent, to: Phase) => {
    e.preventDefault();
    setOver(null);
    const id = Number(e.dataTransfer.getData("text/plain"));
    const from = data?.columns.find((c) => c.cards.some((card) => card.id === id));
    if (!id || !from || from.phase === to) return;
    try {
      await engine.moveCard(id, to);
      setError(null);
    } catch (err) {
      setError(`Could not move #${id} to ${PHASES[to].label}: ${String(err)}. The card stays where it was.`);
    }
    await load();
    setVersion((v) => v + 1);
  };

  return (
    <div className="flex flex-1 flex-col overflow-hidden">
      <div className="flex items-center gap-3 border-b px-6 py-2 text-sm">
        <span
          className={cn(
            "inline-flex items-center gap-1.5 rounded-full border px-2.5 py-0.5 font-mono text-xs",
            data?.need_you
              ? "border-status-warning-border bg-status-warning-muted text-status-warning-fg"
              : "text-muted-foreground",
          )}
        >
          <Hand className="size-3" aria-hidden />
          {data?.need_you ?? 0} need you
        </span>
        <span className="text-muted-foreground">Drag a card to any phase to move it yourself.</span>
      </div>
      {error && (
        <p role="alert" className="border-b bg-status-danger-muted px-6 py-2 text-sm text-status-danger-fg">
          {error}
        </p>
      )}
      <div className="flex flex-1 overflow-hidden">
      <div className="flex flex-1 gap-3 overflow-x-auto p-4">
        {(data?.columns ?? []).map((col) => {
          const phase = PHASES[col.phase];
          const kind = KIND[phase.kind];
          const KindIcon = kind.icon;
          return (
            <section
              key={col.phase}
              aria-label={`${phase.label}, ${kind.label.toLowerCase()}`}
              onDragOver={(e) => {
                e.preventDefault();
                setOver(col.phase);
              }}
              onDragLeave={() => setOver((o) => (o === col.phase ? null : o))}
              onDrop={(e) => void drop(e, col.phase)}
              className={cn(
                "flex w-60 shrink-0 flex-col rounded-lg border p-2",
                kind.column,
                over === col.phase && "ring-2 ring-ring",
              )}
            >
              <h2 className={cn("mb-2 flex items-center justify-between px-1 font-mono text-xs uppercase tracking-wider", kind.head)}>
                <span className="flex items-center gap-1.5">
                  <KindIcon className="size-3" aria-hidden />
                  {phase.label}
                </span>
                <span>{col.cards.length}</span>
              </h2>
              <p className={cn("mb-2 px-1 text-xs", kind.head)}>{kind.label}</p>
              <ul className="flex flex-1 flex-col gap-2 overflow-y-auto">
                {col.cards.map((c) => (
                  <KanbanCard key={c.id} card={c} onOpen={setOpen} />
                ))}
              </ul>
            </section>
          );
        })}
      </div>
      {open !== null && (
        <aside aria-label="Card page" className="w-[26rem] shrink-0 overflow-y-auto border-l p-4">
          <button
            type="button"
            onClick={() => setOpen(null)}
            className="mb-2 text-sm text-muted-foreground underline-offset-4 hover:underline"
          >
            Close card
          </button>
          <CardPage key={`${open}-${version}`} cardId={open} />
        </aside>
      )}
      </div>
    </div>
  );
}
