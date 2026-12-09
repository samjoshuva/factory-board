export type AgeTone = "neutral" | "warning" | "danger";

export interface Age {
  label: string;
  days: number;
  tone: AgeTone;
}

/**
 * The one age-escalation rule: neutral under 3 days, warning from 3, danger from 5. The age is
 * always shown as text; the tone only adds emphasis.
 */
export function ageOf(createdAt: number, nowMs = Date.now()): Age {
  const seconds = Math.max(0, nowMs / 1000 - createdAt);
  const days = Math.floor(seconds / 86400);
  const hours = Math.floor(seconds / 3600);
  const label = days >= 1 ? `${days}d` : hours >= 1 ? `${hours}h` : "<1h";
  return { label, days, tone: days >= 5 ? "danger" : days >= 3 ? "warning" : "neutral" };
}

export const AGE_TEXT: Record<AgeTone, string> = {
  neutral: "text-muted-foreground",
  warning: "text-status-warning-fg",
  danger: "font-medium text-status-danger-fg",
};
