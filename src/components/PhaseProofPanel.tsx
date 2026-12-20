import { Markdown } from "@/components/Markdown";
import { FileText, TriangleAlert } from "lucide-react";
import { Badge } from "@/components/ui/badge";
import type { CardPage as Page } from "@/lib/engine";

const heading = "font-mono text-xs uppercase tracking-widest text-muted-foreground";

/** The files the phases named as their evidence, from the Card's folder, shown where a person approves. */
export function PhaseProofPanel({ page }: { page: Page }) {
  const files = page.proof_files;
  const question = page.approval_question;
  if (files.length === 0 && !question) return null;
  const missing = files.filter((f) => f.missing).length;
  return (
    <section aria-label="Evidence files" className="flex flex-col gap-3">
      {question && (
        <div className="flex flex-col gap-1 rounded-lg border bg-muted px-4 py-3">
          <h3 className={heading}>To check: {question.phase}</h3>
          <Markdown text={question.instructions} />
        </div>
      )}
      {files.length > 0 && <h3 className={heading}>Evidence files</h3>}
      {missing > 0 && (
        <p className="flex items-center gap-2 rounded-lg border border-status-warning-border bg-status-warning-muted px-3 py-2 text-sm">
          <TriangleAlert className="size-4 shrink-0" />
          {missing === 1 ? "A file the blueprint names is not in this Card's folder." : `${missing} files the blueprint names are not in this Card's folder.`}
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
