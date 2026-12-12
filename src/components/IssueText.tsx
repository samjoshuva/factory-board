import { Markdown } from "@/components/Markdown";
import { useState } from "react";
import { Button } from "@/components/ui/button";

/** Roughly where the issue's text stops fitting the folded box. */
const LONG = { lines: 12, chars: 800 };

/**
 * The issue as it was written, first on the card so a plan or a diff is read against it.
 */
export function IssueText({ body }: { body: string }) {
  const [open, setOpen] = useState(false);
  const text = body.trim();
  if (!text) return null;
  const long = text.length > LONG.chars || text.split("\n").length > LONG.lines;
  return (
    <section aria-label="Issue text" className="flex flex-col gap-1">
      <h3 className="font-mono text-xs uppercase tracking-widest text-muted-foreground">Issue</h3>
      <div className={long && !open ? "max-h-64 overflow-hidden [mask-image:linear-gradient(to_bottom,black_75%,transparent)]" : ""}>
        <Markdown text={text} />
      </div>
      {long && (
        <Button variant="link" size="sm" className="self-start px-0" aria-expanded={open} onClick={() => setOpen((o) => !o)}>
          {open ? "Show less" : "Show all of the issue"}
        </Button>
      )}
    </section>
  );
}
