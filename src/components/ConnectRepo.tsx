import { useCallback, useEffect, useState } from "react";
import { toast } from "sonner";
import { Button } from "@/components/ui/button";
import { Input } from "@/components/ui/input";
import { Dialog, DialogContent, DialogDescription, DialogHeader, DialogTitle } from "@/components/ui/dialog";
import { GithubSignIn } from "@/components/GithubSignIn";
import { engine, type ConfigDraft } from "@/lib/engine";
import { readRepoFolder, writeRepoFolder } from "@/lib/repoFolder";
import { useUi } from "@/lib/ui";

const message = (e: unknown) => (e instanceof Error ? e.message : String(e));

/** Connect wizard: draft a project file, read it, approve it. Nothing is written before approval. */
export function ConnectRepo() {
  const { connectOpen, setConnectOpen } = useUi();
  const [repo, setRepo] = useState(readRepoFolder);
  const [draft, setDraft] = useState<ConfigDraft | null>(null);
  const [done, setDone] = useState<string | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);

  const reload = useCallback(async (path: string) => {
    setDraft((await engine.pendingConfigs()).find((d) => d.repo === path) ?? null);
  }, []);

  useEffect(() => {
    if (connectOpen) {
      setRepo(readRepoFolder());
    } else {
      setDone(null);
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
      setError(`${failure} ${message(e)}`);
    } finally {
      setBusy(false);
    }
  };

  return (
    <Dialog open={connectOpen} onOpenChange={setConnectOpen}>
      <DialogContent className="max-h-[90vh] max-w-2xl overflow-y-auto">
        <DialogHeader>
          <DialogTitle>Connect a repo</DialogTitle>
          <DialogDescription>
            Sign in to GitHub, then enter the repo's folder. The board links it to its GitHub issues and drafts a
            project file if it has none. Nothing is written until you approve it.
          </DialogDescription>
        </DialogHeader>
        <GithubSignIn active={connectOpen} />
        <h3 className="font-mono text-xs uppercase tracking-widest text-muted-foreground">Step 2 · Choose the repo folder</h3>
        <form
          className="flex gap-2"
          onSubmit={(e) => {
            e.preventDefault();
            const folder = repo.trim();
            setDone(null);
            setDraft(null);
            void run(
              async () => {
                const found = await engine.inspectRepo(folder);
                if (!found.github) {
                  throw new Error(
                    "This folder has no GitHub origin, so the board cannot sync its issues. Add one with 'git remote add origin <url>' and try again.",
                  );
                }
                await engine.connectRepo(found.github);
                writeRepoFolder(folder);
                void engine.sync().catch(() => undefined);
                if (found.config_error) {
                  throw new Error(
                    `Connected to ${found.github}, but its project file has a problem. ${found.config_error}`,
                  );
                }
                if (found.has_config) {
                  setDone(`Connected to ${found.github}. Its factory.toml is valid, so nothing needs drafting.`);
                  return;
                }
                await engine.proposeConfig(folder);
                setDone(`Connected to ${found.github}. It has no factory.toml yet: read the draft below, then approve it.`);
              },
              "Could not connect.",
              "Connected. Syncing issues now.",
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
        {done && <p className="text-sm text-muted-foreground">{done}</p>}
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
                    setDone("factory.toml was written to the repo. It is connected.");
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
