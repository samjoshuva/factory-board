import { useCallback, useEffect, useState } from "react";
import { Lock } from "lucide-react";
import { Button } from "@/components/ui/button";
import { Command, CommandEmpty, CommandInput, CommandItem, CommandList } from "@/components/ui/command";
import { Skeleton } from "@/components/ui/skeleton";
import { agoOf } from "@/lib/age";
import { repos as reposApi, type RepoChoice } from "@/lib/engine";
import { cn } from "@/lib/utils";

const message = (e: unknown) => (e instanceof Error ? e.message : String(e));

/** The list holds at most this many repos (the three most recent pages from GitHub). */
const LIMIT = 300;

/** Plain substring match on name and description, so a short search does not match by scattered letters. Name hits rank first. */
const matches = (value: string, search: string, keywords?: string[]) => {
  const q = search.trim().toLowerCase();
  if (!q) return 1;
  if (value.toLowerCase().includes(q)) return 1;
  return (keywords ?? []).some((k) => k.toLowerCase().includes(q)) ? 0.5 : 0;
};

/**
 * Step 2 of the connect dialog: a searchable list of the founder's GitHub repos. Repos the founder
 * cannot push to are shown but cannot be picked, with the reason. `reloadKey` changes when the
 * GitHub sign-in does, so the list always belongs to the signed-in account.
 */
export function ChooseRepo({
  active,
  reloadKey,
  onSelect,
  onLoaded,
}: {
  active: boolean;
  reloadKey: string;
  onSelect: (repo: RepoChoice) => void;
  onLoaded: (repos: RepoChoice[]) => void;
}) {
  const [rows, setRows] = useState<RepoChoice[] | null>(null);
  const [error, setError] = useState<string | null>(null);

  const load = useCallback(async () => {
    setRows(null);
    setError(null);
    try {
      const found = await reposApi.list();
      setRows(found);
      onLoaded(found);
    } catch (e) {
      setError(message(e));
    }
  }, [onLoaded]);

  useEffect(() => {
    if (active) void load();
  }, [active, reloadKey, load]);

  if (error) {
    return (
      <div role="alert" className="flex flex-col gap-2 rounded-md border border-status-danger-border bg-status-danger-muted px-3 py-2 text-sm text-status-danger-fg">
        <p>Could not load your repos. {error}</p>
        <div>
          <Button variant="outline" size="sm" onClick={() => void load()}>
            Retry
          </Button>
        </div>
      </div>
    );
  }

  if (rows === null) {
    return (
      <div className="flex flex-col gap-2 rounded-md border p-2" aria-busy="true" aria-label="Loading your repos">
        <Skeleton className="h-9 w-full" />
        {[0, 1, 2, 3].map((i) => (
          <div key={i} className="flex flex-col gap-1.5 px-2 py-1.5">
            <Skeleton className="h-4 w-48" />
            <Skeleton className="h-3 w-80 max-w-full" />
          </div>
        ))}
      </div>
    );
  }

  if (rows.length === 0) {
    return (
      <div className="flex flex-col items-start gap-2 rounded-md border bg-muted p-4 text-sm">
        <p className="text-muted-foreground">No repos found. Check you are signed in as the right account.</p>
        <Button variant="outline" size="sm" onClick={() => void load()}>
          Check again
        </Button>
      </div>
    );
  }

  return (
    <div className="flex flex-col gap-1.5">
      <Command className="rounded-md border" filter={matches}>
        <CommandInput placeholder="Search your repos" aria-label="Search your repos" />
        <CommandList className="max-h-64">
          <CommandEmpty>No repo matches that search.</CommandEmpty>
          {rows.map((r) => (
            <CommandItem
              key={r.full_name}
              value={r.full_name}
              keywords={r.description ? [r.description] : []}
              disabled={!r.connectable}
              onSelect={() => onSelect(r)}
              className="data-[disabled=true]:opacity-100"
            >
              <div className="flex min-w-0 flex-1 flex-col gap-0.5">
                <div className="flex items-center gap-2">
                  <span className={cn("truncate font-medium", !r.connectable && "text-muted-foreground")}>{r.full_name}</span>
                  {r.private && (
                    <>
                      <Lock className="size-3.5 text-muted-foreground" aria-hidden />
                      <span className="sr-only">Private</span>
                    </>
                  )}
                  <span className="ml-auto shrink-0 font-mono text-xs tabular-nums text-muted-foreground">
                    {agoOf(Date.parse(r.updated_at) / 1000)}
                  </span>
                </div>
                {r.description && <span className="truncate text-xs text-muted-foreground">{r.description}</span>}
                {!r.connectable && r.reason && (
                  <span className="text-xs text-status-warning-fg">No push access. {r.reason}</span>
                )}
              </div>
            </CommandItem>
          ))}
        </CommandList>
      </Command>
      {rows.length >= LIMIT && (
        <p className="text-xs text-muted-foreground">Showing your {LIMIT} most recently updated repos.</p>
      )}
    </div>
  );
}
