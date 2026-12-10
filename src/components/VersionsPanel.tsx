import { useState } from "react";
import { History, RotateCcw } from "lucide-react";
import { Button } from "@/components/ui/button";
import { useActions } from "@/lib/actions";
import type { CardPage } from "@/lib/engine";

const when = (at: number) => new Date(at * 1000).toLocaleString(undefined, { dateStyle: "medium", timeStyle: "short" });

/**
 * Earlier versions of a Card's work (a project without Git). Each run that changes the folder
 * leaves the version before it here; restoring one keeps the folder as it is now as a version
 * too, so nothing is lost. Shown only when the Card has versions.
 */
export function VersionsPanel({ page }: { page: CardPage }) {
  const actions = useActions();
  const [busy, setBusy] = useState<string | null>(null);
  const running = page.card.status === "running";
  if (page.versions.length === 0) return null;

  const restore = async (id: string) => {
    setBusy(id);
    await actions.restoreVersion(page.card.id, id);
    setBusy(null);
  };

  return (
    <section aria-label="Earlier versions" className="flex flex-col gap-3 rounded-lg border bg-card p-4 shadow-card">
      <h3 className="flex items-center gap-2 font-mono text-xs uppercase tracking-widest text-muted-foreground">
        <History className="size-4" aria-hidden />
        Earlier versions
      </h3>
      <ul className="flex flex-col divide-y rounded-md border">
        {page.versions.map((v, i) => (
          <li key={v.id} className="flex items-center gap-3 px-3 py-2 text-sm">
            <span className="font-mono text-xs tabular-nums text-muted-foreground">{v.id}</span>
            <span className="min-w-0 flex-1 truncate">
              {v.label}
              <span className="text-muted-foreground">, {when(v.at)}</span>
              {i === 0 && <span className="text-muted-foreground"> (latest)</span>}
            </span>
            <Button size="sm" variant="outline" disabled={busy !== null || running} onClick={() => void restore(v.id)}>
              <RotateCcw /> Restore
            </Button>
          </li>
        ))}
      </ul>
      <p className="text-xs text-muted-foreground">
        Restoring puts the folder back as it was then. The folder as it is now is kept as a version too, so no version is lost.
      </p>
    </section>
  );
}
