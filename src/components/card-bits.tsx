import {
  AlertTriangle,
  Circle,
  Clock,
  Hand,
  Lightbulb,
  Lock,
  Play,
  Layers,
  Repeat2,
  Ticket,
  GitPullRequest,
  type LucideIcon,
} from "lucide-react";
import { Button } from "@/components/ui/button";
import { AGE_TEXT, ageOf } from "@/lib/age";
import { cn } from "@/lib/utils";
import { LOCAL_ID_BASE, type CardKind, type Status } from "@/lib/engine";

export const KIND_META: Record<CardKind, { label: string; icon: LucideIcon }> = {
  idea: { label: "Idea", icon: Lightbulb },
  ticket: { label: "Ticket", icon: Ticket },
  spec: { label: "Spec", icon: Layers },
  review: { label: "Review", icon: GitPullRequest },
  retro: { label: "Retro", icon: Repeat2 },
};

export const STATUS_META: Record<Status, { label: string; icon: LucideIcon; dot: string; text: string }> = {
  idle: { label: "Idle", icon: Circle, dot: "bg-muted-foreground/50", text: "text-muted-foreground" },
  running: { label: "Running", icon: Play, dot: "bg-status-info", text: "text-status-info-fg" },
  needs_you: { label: "Needs you", icon: Hand, dot: "bg-status-warning", text: "text-status-warning-fg" },
  failed: { label: "Failed", icon: AlertTriangle, dot: "bg-status-danger", text: "text-status-danger-fg" },
  blocked: { label: "Blocked", icon: Lock, dot: "bg-muted-foreground", text: "text-muted-foreground" },
  later: { label: "Later", icon: Clock, dot: "bg-muted-foreground/50", text: "text-muted-foreground" },
};

/** `#12` for an issue, `L-3` for a card that exists only on this board, `new` before it has an id. */
export function cardRef(id: number): string {
  if (id < 0) return "new";
  return id >= LOCAL_ID_BASE ? `L-${id - LOCAL_ID_BASE}` : `#${id}`;
}

/** The card number as a first-class identifier. */
export function CardNumber({ id, className }: { id: number; className?: string }) {
  return <span className={cn("font-mono text-xs tabular-nums text-muted-foreground", className)}>{cardRef(id)}</span>;
}

export function KindChip({ kind, className }: { kind: CardKind; className?: string }) {
  const { label, icon: Icon } = KIND_META[kind];
  return (
    <span
      className={cn(
        "inline-flex shrink-0 items-center gap-1 rounded-full border bg-card px-2 py-0.5 text-xs text-muted-foreground",
        className,
      )}
    >
      <Icon className="!size-3" aria-hidden />
      {label}
    </span>
  );
}

/** The dot for running work: a ring keeps growing outward from it. */
export function RunningDot() {
  return (
    <span className="relative flex size-2 shrink-0" aria-hidden>
      <span className="absolute inset-0 rounded-full border-2 border-status-info motion-safe:animate-ping" />
      <span className="size-2 rounded-full bg-status-info" />
    </span>
  );
}

/** A status dot that always carries its text label. */
export function StatusDot({ status, className }: { status: Status; className?: string }) {
  const s = STATUS_META[status];
  return (
    <span className={cn("inline-flex shrink-0 items-center gap-1.5 text-xs", s.text, className)}>
      {status === "running" ? <RunningDot /> : <span className={cn("size-2 rounded-full", s.dot)} aria-hidden />}
      {s.label}
    </span>
  );
}

/** How long the card has waited where it is, escalated by the shared rule. */
export function Age({ since, className }: { since: number; className?: string }) {
  const age = ageOf(since);
  return (
    <span
      className={cn("shrink-0 font-mono text-xs tabular-nums", AGE_TEXT[age.tone], className)}
      title={age.tone === "neutral" ? "Time in its current status" : "Time in its current status: it has waited a while"}
    >
      {age.label}
    </span>
  );
}

/** Calm error state: what happened, what is safe, and a retry. */
export function ErrorState({ message, onRetry, className }: { message: string; onRetry?: () => void; className?: string }) {
  return (
    <div role="alert" className={cn("flex flex-wrap items-center gap-3 rounded-lg border border-status-danger-border bg-status-danger-muted px-4 py-3 text-sm text-status-danger-fg", className)}>
      <AlertTriangle className="size-4 shrink-0" aria-hidden />
      <p className="min-w-0 flex-1">{message}</p>
      {onRetry && (
        <Button size="sm" variant="outline" onClick={onRetry}>
          Retry
        </Button>
      )}
    </div>
  );
}
