import { useState } from "react";
import { Button } from "@/components/ui/button";

/** Roughly where the issue's text stops fitting the folded box. */
const LONG = { lines: 12, chars: 800 };

/**
 * The issue as it was written, first on the card so a plan or a diff is read against it. Shown
 * as plain text: the body comes from GitHub and is never rendered as markup.
 */
export function IssueText({ body }: { body: string }) {
  const [open, setOpen] = useState(false);
  const text = body.trim();
  if (!text) return null;
  const long = text.length > LONG.chars || text.split("\n").length > LONG.lines;
  return (
    <section aria-label="Issue text" className="flex flex-col gap-1">
      <h3 className="font-mono text-xs uppercase tracking-widest text-muted-foreground">Issue</h3>
      <p className={`max-w-[75ch] whitespace-pre-wrap break-words text-sm ${long && !open ? "line-clamp-[12]" : ""}`}>{text}</p>
      {long && (
        <Button variant="link" size="sm" className="self-start px-0" aria-expanded={open} onClick={() => setOpen((o) => !o)}>
          {open ? "Show less" : "Show all of the issue"}
        </Button>
      )}
    </section>
  );
}
