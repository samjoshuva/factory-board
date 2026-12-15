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

/** How long ago, as short text: "just now", "4m ago", "3h ago", "2d ago". */
export function agoOf(at: number, nowMs = Date.now()): string {
  const s = Math.max(0, nowMs / 1000 - at);
  if (s < 45) return "just now";
  const m = Math.round(s / 60);
  if (m < 60) return `${m}m ago`;
  const h = Math.floor(s / 3600);
  if (h < 24) return `${h}h ago`;
  return `${Math.floor(h / 24)}d ago`;
}

/** A moment to come, by the clock: "6:40 PM" today, "Thu, 18 Dec, 6:40 PM" on another day. */
export function clockOf(at: number, nowMs = Date.now()): string {
  const when = new Date(at * 1000);
  const time = { hour: "numeric", minute: "2-digit" } as const;
  if (when.toDateString() === new Date(nowMs).toDateString()) return when.toLocaleTimeString(undefined, time);
  return when.toLocaleString(undefined, { weekday: "short", day: "numeric", month: "short", ...time });
}

/** A length of time as short text: "<1m", "14m", "3h 12m", "2d 4h". */
export function spanOf(secs: number): string {
  if (secs < 60) return "<1m";
  const m = Math.floor(secs / 60);
  if (m < 60) return `${m}m`;
  const h = Math.floor(m / 60);
  if (h < 24) return `${h}h ${m % 60}m`;
  return `${Math.floor(h / 24)}d ${h % 24}h`;
}

export const usd = (n: number) => `$${n.toFixed(2)}`;

export const AGE_TEXT: Record<AgeTone, string> = {
  neutral: "text-muted-foreground",
  warning: "text-status-warning-fg",
  danger: "font-medium text-status-danger-fg",
};
