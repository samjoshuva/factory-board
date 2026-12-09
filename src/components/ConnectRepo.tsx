import { useCallback, useEffect, useState } from "react";
import { toast } from "sonner";
import { Button } from "@/components/ui/button";
import { Input } from "@/components/ui/input";
import { Dialog, DialogContent, DialogDescription, DialogHeader, DialogTitle } from "@/components/ui/dialog";
import { engine, type ConfigDraft } from "@/lib/engine";
import { readRepoFolder, writeRepoFolder } from "@/lib/repoFolder";
import { useUi } from "@/lib/ui";

const message = (e: unknown) => (e instanceof Error ? e.message : String(e));

/** Connect wizard: draft a project file, read it, approve it. Nothing is written before approval. */
export function ConnectRepo() {
  const { connectOpen, setConnectOpen } = useUi();
  const [repo, setRepo] = useState(readRepoFolder);
  const [draft, setDraft] = useState<ConfigDraft | null>(null);
  const [done, setDone] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);

  const reload = useCallback(async (path: string) => {
    setDraft((await engine.pendingConfigs()).find((d) => d.repo === path) ?? null);
  }, []);

  useEffect(() => {
    if (connectOpen) {
      setRepo(readRepoFolder());
    } else {
      setDone(false);
      setError(null);
      setDraft(null);
    }
  }, [connectOpen]);

  const run = async (action: () => Promise<unknown>, failure: string, success: string) => {
    setBusy(true);
    try {
      await action();
      setError(null);
      await reload(repo.trim());
      toast.success(success);
    } catch (e) {
      setError(`${failure} ${message(e)} Check the folder and try again; nothing was written.`);
    } finally {
      setBusy(false);
    }
  };

  return (
    <Dialog open={connectOpen} onOpenChange={setConnectOpen}>
      <DialogContent className="max-w-2xl">
        <DialogHeader>
          <DialogTitle>Connect a repo</DialogTitle>
          <DialogDescription>
            The board drafts a project file from the repo's scripts, CI config and rules files. Nothing is written until
            you approve it.
          </DialogDescription>
        </DialogHeader>
        <form
          className="flex gap-2"
          onSubmit={(e) => {
            e.preventDefault();
            const folder = repo.trim();
            void run(
              async () => {
                writeRepoFolder(folder);
                await engine.proposeConfig(folder);
              },
              "Could not draft the file.",
              "Draft ready. Read it, then approve it.",
            );
          }}
        >
          <Input aria-label="Repo folder" placeholder="/path/to/repo" value={repo} onChange={(e) => setRepo(e.target.value)} />
          <Button type="submit" disabled={!repo.trim() || busy}>
            Draft
          </Button>
        </form>
        {error && (
          <p role="alert" className="rounded-md border border-status-danger-border bg-status-danger-muted px-3 py-2 text-sm text-status-danger-fg">
            {error}
          </p>
        )}
        {done && <p className="text-sm text-muted-foreground">factory.toml was written to the repo. It is connected.</p>}
        {draft && (
          <div className="flex flex-col gap-3">
            <pre className="max-h-72 overflow-auto rounded-md border bg-muted p-3 font-mono text-xs">{draft.text}</pre>
            <ul className="list-disc pl-5 text-sm text-muted-foreground">
              {draft.notes.map((n) => (
                <li key={n}>{n}</li>
              ))}
            </ul>
            <Button
              disabled={busy}
              onClick={() =>
                void run(
                  async () => {
                    await engine.approveConfig(draft.repo);
                    setDone(true);
                  },
                  "Could not write the file.",
                  "factory.toml written. The repo is connected.",
                )
              }
            >
              Approve and write factory.toml
            </Button>
          </div>
        )}
      </DialogContent>
    </Dialog>
  );
}
