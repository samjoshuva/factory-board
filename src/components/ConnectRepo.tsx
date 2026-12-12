import { useCallback, useEffect, useState } from "react";
import { CircleCheck } from "lucide-react";
import { toast } from "sonner";
import { Button } from "@/components/ui/button";
import { Dialog, DialogContent, DialogDescription, DialogHeader, DialogTitle } from "@/components/ui/dialog";
import { ChooseRepo } from "@/components/ChooseRepo";
import { ConnectFolder } from "@/components/ConnectFolder";
import { FindLocalCopy } from "@/components/FindLocalCopy";
import { GithubSignIn } from "@/components/GithubSignIn";
import { engine, type ConfigDraft, type RepoChoice } from "@/lib/engine";
import { readRepoFolder, repoName, useRepoFolder, useRepoSlug, writeConnection } from "@/lib/repoFolder";
import { useGithubAuth } from "@/lib/useGithubAuth";
import { useUi } from "@/lib/ui";

const message = (e: unknown) => (e instanceof Error ? e.message : String(e));
const same = (a: string, b: string) => a.toLowerCase() === b.toLowerCase();

/** Connect wizard: sign in, choose a repo, find it on this computer, then draft a project file and approve it. Nothing is written before approval. */
export function ConnectRepo() {
  const { connectOpen, setConnectOpen } = useUi();
  const auth = useGithubAuth();
  const savedFolder = useRepoFolder();
  const savedSlug = useRepoSlug();
  const connected = savedFolder ? { slug: savedSlug || repoName(savedFolder), folder: savedFolder } : null;

  const [changing, setChanging] = useState(false);
  const [selected, setSelected] = useState<RepoChoice | null>(null);
  const [folder, setFolder] = useState<string | null>(null);
  const [repos, setRepos] = useState<RepoChoice[]>([]);
  const [draft, setDraft] = useState<ConfigDraft | null>(null);
  const [done, setDone] = useState<string | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);

  const reload = useCallback(async (path: string) => {
    setDraft((await engine.pendingConfigs()).find((d) => d.repo === path) ?? null);
  }, []);

  useEffect(() => {
    if (connectOpen) {
      const path = readRepoFolder();
      if (path) void reload(path).catch(() => undefined);
    } else {
      setChanging(false);
      setSelected(null);
      setFolder(null);
      setDone(null);
      setError(null);
      setDraft(null);
    }
  }, [connectOpen, reload]);

  const run = async (path: string, action: () => Promise<unknown>, failure: string, success: string) => {
    setBusy(true);
    try {
      await action();
      setError(null);
      await reload(path);
      toast.success(success);
    } catch (e) {
      setError(`${failure} ${message(e)}`);
    } finally {
      setBusy(false);
    }
  };

  /** Inspect the folder, connect its GitHub repo, sync, then check or draft the project file. */
  const connect = (path: string, expected: RepoChoice) => {
    setDone(null);
    setDraft(null);
    void run(
      path,
      async () => {
        const found = await engine.inspectRepo(path);
        if (!found.github) {
          throw new Error(
            "This folder has no GitHub origin, so the board cannot sync its issues. Add one with 'git remote add origin <url>' and try again.",
          );
        }
        if (!same(found.github, expected.full_name)) {
          throw new Error(`This folder is a copy of ${found.github}, not ${expected.full_name}. Choose another folder.`);
        }
        await engine.connectRepo(found.github);
        writeConnection(found.github, path);
        setSelected(null);
        setFolder(null);
        setChanging(false);
        void engine.sync().catch(() => undefined);
        if (found.config_error) {
          throw new Error(`Connected to ${found.github}, but its project file has a problem. ${found.config_error}`);
        }
        if (found.has_config) {
          setDone("Its factory.toml is valid, so nothing needs drafting.");
          return;
        }
        await engine.proposeConfig(path);
        setDone("It has no factory.toml yet: read the draft below, then approve it.");
      },
      "Could not connect.",
      "Connected. Syncing issues now.",
    );
  };

  const showPicker = !connected || changing;

  return (
    <Dialog open={connectOpen} onOpenChange={setConnectOpen}>
      <DialogContent className="max-h-[90vh] max-w-2xl overflow-y-auto [&_li]:max-w-[68ch] [&_p]:max-w-[68ch]">
        <DialogHeader>
          <DialogTitle>Connect a repo</DialogTitle>
          <DialogDescription>
            Sign in to GitHub, pick a repo, then say where it is on this computer. The board links it to its GitHub issues
            and drafts a project file if it has none. Nothing is written until you approve it.
          </DialogDescription>
        </DialogHeader>
        <GithubSignIn active={connectOpen} />

        {connected && !changing && (
          <section aria-label="Current repo" className="flex flex-wrap items-center gap-3 rounded-md border bg-card px-3 py-2.5 shadow-card">
            <CircleCheck className="size-4 shrink-0 text-status-success" aria-hidden />
            <p className="min-w-0 flex-1 text-sm">
              Connected to <span className="font-medium">{connected.slug}</span> at{" "}
              <span className="font-mono text-xs">{connected.folder.replace(/\//g, "/\u200b")}</span>
            </p>
            <Button
              variant="outline"
              size="sm"
              onClick={() => {
                setDone(null);
                setDraft(null);
                setChanging(true);
              }}
            >
              Change repo
            </Button>
          </section>
        )}

        {showPicker && (
          <section aria-labelledby="repo-step" className="flex flex-col gap-3">
            <h3 id="repo-step" className="font-mono text-xs uppercase tracking-widest text-muted-foreground">
              Repo
            </h3>
            {selected ? (
              <div className="flex items-center gap-2 rounded-md border bg-card px-3 py-2 text-sm">
                <span className="min-w-0 flex-1 truncate font-medium">{selected.full_name}</span>
                <Button
                  variant="ghost"
                  size="sm"
                  disabled={busy}
                  onClick={() => {
                    setSelected(null);
                    setFolder(null);
                  }}
                >
                  Change repo
                </Button>
              </div>
            ) : (
              <ChooseRepo
                active={connectOpen}
                reloadKey={`${auth.status?.via ?? ""}:${auth.status?.login ?? ""}`}
                onSelect={(r) => {
                  setSelected(r);
                  setFolder(null);
                  setError(null);
                  setDone(null);
                }}
                onLoaded={setRepos}
              />
            )}
          </section>
        )}

        {showPicker && selected && (
          <FindLocalCopy
            repo={selected}
            folder={folder}
            onFolder={setFolder}
            onConnect={(path) => connect(path, selected)}
            onSwitchRepo={(other, path) => {
              setSelected(other);
              setFolder(path);
            }}
            repos={repos}
            busy={busy}
          />
        )}

        {showPicker && !selected && (
          <ConnectFolder
            onConnected={(path, git) => {
              setChanging(false);
              setDone(`${repoName(path)} is connected as a folder ${git ? "with Git" : "with no Git"}.`);
            }}
          />
        )}

        {error && (
          <p role="alert" className="rounded-md border border-status-danger-border bg-status-danger-muted px-3 py-2 text-sm text-status-danger-fg">
            {error}
          </p>
        )}
        {done &&<p className="text-sm text-muted-foreground">{done}</p>}
        {draft && (
          <div className="flex flex-col gap-3">
            <pre className="max-h-72 overflow-auto rounded-md border bg-muted p-3 font-mono text-xs">{draft.text}</pre>
            <ul className="list-disc pl-5 text-sm text-muted-foreground">
              {draft.notes.map((n) => (
                <li key={n}>{n}</li>
              ))}
            </ul>
            <div>
              <Button
                disabled={busy}
                onClick={() =>
                  void run(
                    draft.repo,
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
          </div>
        )}
      </DialogContent>
    </Dialog>
  );
}
