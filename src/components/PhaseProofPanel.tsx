import { Markdown } from "@/components/Markdown";
import { FileText, TriangleAlert } from "lucide-react";
import { Badge } from "@/components/ui/badge";
import type { CardPage as Page } from "@/lib/engine";

const heading = "font-mono text-xs uppercase tracking-widest text-muted-foreground";

/** The text files the work left in the card's folder, shown where a person approves. */
export function PhaseProofPanel({ page }: { page: Page }) {
  const files = page.proof_files;
  if (files.length === 0) return null;
  const missing = files.filter((f) => f.missing).length;
  return (
    <section aria-label="Files to read" className="flex flex-col gap-3">
      <h3 className={heading}>Files to read</h3>
      {missing > 0 && (
        <p className="flex items-center gap-2 rounded-lg border border-status-warning-border bg-status-warning-muted px-3 py-2 text-sm">
          <TriangleAlert className="size-4 shrink-0" />
          {missing === 1 ? "A file is no longer in this card's folder." : `${missing} files are no longer in this card's folder.`}
        </p>
      )}
      <ul className="flex flex-col gap-3">
        {files.map((f) => (
          <li key={`${f.phase}/${f.name}`} className="flex flex-col gap-2 rounded-lg border bg-card px-3 py-2">
            <div className="flex flex-wrap items-center gap-2 text-sm">
              <FileText className="size-4 shrink-0 text-muted-foreground" />
              <span className="font-mono">{f.name}</span>
              <Badge variant="outline">{f.phase}</Badge>
              {f.missing && <Badge variant="outline">Missing</Badge>}
            </div>
            {f.text !== null && /\.(md|markdown)$/i.test(f.name) && (
              <div tabIndex={0} className="max-h-64 overflow-auto rounded-md bg-background px-3 py-2">
                <Markdown text={f.text} breaks={false} />
              </div>
            )}
            {f.text !== null && !/\.(md|markdown)$/i.test(f.name) && (
              <pre className="max-h-64 overflow-auto whitespace-pre-wrap rounded-md bg-muted px-3 py-2 font-mono text-xs">{f.text}</pre>
            )}
            {f.truncated && <p className="text-xs text-muted-foreground">Only the start of this file is shown.</p>}
          </li>
        ))}
      </ul>
    </section>
  );
}
