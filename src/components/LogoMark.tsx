import { cn } from "@/lib/utils";

/** The dpaperwork Factory mark: a sawtooth factory roof with one lit window. Same paths as public/favicon.svg and the app icon. */
export function LogoMark({ className }: { className?: string }) {
  return (
    <svg viewBox="0 0 24 24" fill="currentColor" aria-hidden className={cn("size-5", className)}>
      <path d="M3 21V9l6 4V9l6 4V4.5a1 1 0 0 1 1-1h4a1 1 0 0 1 1 1V20a1 1 0 0 1-1 1Z" />
      <rect x="16" y="15" width="4" height="4" rx=".8" className="fill-status-success" />
    </svg>
  );
}
