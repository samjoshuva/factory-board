import { Ban, Check, Circle, GitMerge, Hand, Lock, Pause, TriangleAlert, type LucideIcon } from "lucide-react";
import { RunningDot } from "@/components/card-bits";
import type { ChildStage } from "@/lib/engine";
import { cn } from "@/lib/utils";

/** One word for where a Ticket of a Spec is. The icon and the text carry it, never the colour alone. */
export const CHILD_STAGE: Record<ChildStage, { label: string; icon: LucideIcon | null; text: string }> = {
  waiting: { label: "Waiting", icon: Lock, text: "text-muted-foreground" },
  ready: { label: "Ready", icon: Circle, text: "text-muted-foreground" },
  running: { label: "Running", icon: null, text: "text-status-info-fg" },
  needs_you: { label: "Needs you", icon: Hand, text: "text-status-warning-fg" },
  failed: { label: "Failed", icon: TriangleAlert, text: "text-status-danger-fg" },
  paused: { label: "Paused", icon: Pause, text: "text-muted-foreground" },
  landed: { label: "Landed", icon: GitMerge, text: "text-status-success-fg" },
  left_out: { label: "Left out", icon: Ban, text: "text-muted-foreground" },
  done: { label: "Done", icon: Check, text: "text-status-success-fg" },
};

export function ChildStageChip({ stage, className }: { stage: ChildStage; className?: string }) {
  const s = CHILD_STAGE[stage];
  const Icon = s.icon;
  return (
    <span className={cn("inline-flex shrink-0 items-center gap-1.5 whitespace-nowrap text-xs font-medium", s.text, className)}>
      {Icon ? <Icon className="size-3.5" aria-hidden /> : <RunningDot />}
      {s.label}
    </span>
  );
}
