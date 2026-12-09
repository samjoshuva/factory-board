import { useCallback, useEffect, useState } from "react";
import { Plug } from "lucide-react";
import { Button } from "@/components/ui/button";
import { Input } from "@/components/ui/input";
import { Dialog, DialogContent, DialogDescription, DialogHeader, DialogTitle } from "@/components/ui/dialog";
import { engine, type ConfigDraft } from "@/lib/engine";

/** Connect wizard: draft a project file, read it, approve it. Nothing is written before approval. */
export function ConnectRepo() {
  const [open, setOpen] = useState(false);
  const [repo, setRepo] = useState("");
  const [draft, setDraft] = useState<ConfigDraft | null>(null);
  const [done, setDone] = useState(false);
  const [error, setError] = useState<string | null>(null);

  const reload = useCallback(async (path: string) => {
    setDraft((await engine.pendingConfigs()).find((d) => d.repo === path) ?? null);
  }, []);

  useEffect(() => {
    if (!open) {
      setDone(false);
      setError(null);
    }
  }, [open]);

  const run = async (action: () => Promise<unknown>, failure: string) => {
    try {
      await action();
      setError(null);
      await reload(repo.trim());
    } catch (e) {
      setError(`${failure} ${String(e)}`);
    }
  };

  return (
    <>
      <Button variant="ghost" size="sm" onClick={() => setOpen(true)}>
        <Plug /> Connect repo
      </Button>
      <Dialog open={open} onOpenChange={setOpen}>
        <DialogContent className="max-w-2xl">
          <DialogHeader>
            <DialogTitle>Connect a repo</DialogTitle>
            <DialogDescription>
              The board drafts a project file from the repo's scripts, CI config and rules files. Nothing is
              written until you approve it.
            </DialogDescription>
          </DialogHeader>
          <form
            className="flex gap-2"
            onSubmit={(e) => {
              e.preventDefault();
              void run(() => engine.proposeConfig(repo.trim()), "Could not draft the file.");
            }}
          >
            <Input
              aria-label="Repo folder"
              placeholder="/path/to/repo"
              value={repo}
              onChange={(e) => setRepo(e.target.value)}
            />
            <Button type="submit" disabled={!repo.trim()}>
              Draft
            </Button>
          </form>
          {error && (
            <p role="alert" className="rounded-md bg-status-danger-muted px-3 py-2 text-sm text-status-danger-fg">
              {error}
            </p>
          )}
          {done && <p className="text-sm text-muted-foreground">factory.toml was written to the repo.</p>}
          {draft && (
            <div className="flex flex-col gap-3">
              <pre className="max-h-72 overflow-auto rounded-md border bg-muted p-3 font-mono text-xs">{draft.text}</pre>
              <ul className="list-disc pl-5 text-sm text-muted-foreground">
                {draft.notes.map((n) => (
                  <li key={n}>{n}</li>
                ))}
              </ul>
              <Button
                onClick={() =>
                  void run(async () => {
                    await engine.approveConfig(draft.repo);
                    setDone(true);
                  }, "Could not write the file.")
                }
              >
                Approve and write factory.toml
              </Button>
            </div>
          )}
        </DialogContent>
      </Dialog>
    </>
  );
}
