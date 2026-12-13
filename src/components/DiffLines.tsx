import type { DiffLine } from "@/lib/lineDiff";
import { cn } from "@/lib/utils";

/** The lines a change adds and removes, with a little of what is around them. */
export function DiffLines({ lines, className }: { lines: DiffLine[]; className?: string }) {
  return (
    <div className={cn("overflow-auto rounded-md border bg-card py-2 font-mono text-xs leading-relaxed", className)} role="region" aria-label="Changed lines" tabIndex={0}>
      {lines.map((l, i) =>
        l.kind === "gap" ? (
          <div key={i} className="px-3 py-1 text-muted-foreground" aria-hidden>
            ...
          </div>
        ) : (
          <div
            key={i}
            className={cn(
              "flex whitespace-pre px-3",
              l.kind === "add" && "bg-status-success-muted text-status-success-fg",
              l.kind === "del" && "bg-status-danger-muted text-status-danger-fg",
            )}
          >
            <span className="w-4 shrink-0 select-none" aria-hidden>{l.kind === "add" ? "+" : l.kind === "del" ? "-" : ""}</span>
            {l.kind !== "same" && <span className="sr-only">{l.kind === "add" ? "Added: " : "Removed: "}</span>}
            <span>{l.text || " "}</span>
          </div>
        ),
      )}
    </div>
  );
}
