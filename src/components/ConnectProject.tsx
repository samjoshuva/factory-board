import { useState } from "react";
import { Folder } from "lucide-react";
import { GithubMark } from "@/components/BrandMarks";
import { toast } from "sonner";
import { Button } from "@/components/ui/button";
import { Card } from "@/components/ui/card";
import { ChooseRepo } from "@/components/ChooseRepo";
import { FindLocalCopy } from "@/components/FindLocalCopy";
import { GithubSignIn } from "@/components/GithubSignIn";
import { usePickFolder } from "@/components/PickFolder";
import { engine, type RepoChoice } from "@/lib/engine";
import { message } from "@/lib/message";
import { repoName, writeConnection } from "@/lib/repoFolder";
import { useGithubAuth } from "@/lib/useGithubAuth";

/**
 * Where the work is: a folder on this computer, or a GitHub repo and its copy here. A folder needs
 * no account, no Git and no GitHub. Connecting writes nothing to either.
 */
export function ConnectProject({ onConnected }: { onConnected?: (folder: string) => void }) {
  const auth = useGithubAuth();
  const { pick, dialog } = usePickFolder();
  const [github, setGithub] = useState(false);
  const [selected, setSelected] = useState<RepoChoice | null>(null);
  const [folder, setFolder] = useState<string | null>(null);
  const [repos, setRepos] = useState<RepoChoice[]>([]);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const signedIn = !!auth.status && auth.status.via !== "signed_out";

  const run = async (action: () => Promise<string | null>) => {
    setBusy(true);
    setError(null);
    try {
      const path = await action();
      if (path) onConnected?.(path);
    } catch (e) {
      setError(message(e));
    } finally {
      setBusy(false);
    }
  };

  const connectFolder = () =>
    run(async () => {
      const path = await pick();
      if (!path) return null;
      await engine.connectFolder(path);
      writeConnection(repoName(path), path);
      toast.success(`Connected ${repoName(path)}`);
      return path;
    });

  const connectRepo = (path: string, expected: RepoChoice) =>
    run(async () => {
      const found = await engine.inspectRepo(path);
      if (!found.github) throw new Error("This folder has no GitHub origin, so the board cannot sync its issues. Choose the folder that holds the repo, or clone it.");
      if (found.github.toLowerCase() !== expected.full_name.toLowerCase()) {
        throw new Error(`This folder is a copy of ${found.github}, not ${expected.full_name}. Choose another folder.`);
      }
      await engine.connectRepo(found.github);
      writeConnection(found.github, path);
      void engine.sync().catch(() => undefined);
      toast.success(`Connected ${found.github}`, { description: "Its issues are syncing now." });
      return path;
    });

  return (
    <div className="flex flex-col gap-4">
      {!github ? (
        <div className="grid gap-3 sm:grid-cols-2">
          <Card className="flex flex-col items-start gap-2 p-4">
            <h3 className="flex items-center gap-2 text-sm font-medium">
              <Folder className="size-4 text-muted-foreground" aria-hidden /> A folder on this computer
            </h3>
            <p className="flex-1 text-sm text-muted-foreground">With Git or without, and for any kind of work. You type the work in. No account needed.</p>
            <Button variant="outline" disabled={busy} onClick={() => void connectFolder()}>
              Choose a folder
            </Button>
          </Card>
          <Card className="flex flex-col items-start gap-2 p-4">
            <h3 className="flex items-center gap-2 text-sm font-medium">
              <GithubMark className="size-4 text-foreground" /> A GitHub repo
            </h3>
            <p className="flex-1 text-sm text-muted-foreground">Its issues become cards and finished work becomes pull requests. You sign in to GitHub.</p>
            <Button variant="outline" disabled={busy} onClick={() => setGithub(true)}>
              Choose a repo
            </Button>
          </Card>
        </div>
      ) : (
        <>
          <GithubSignIn active />
          {signedIn && (
            <section aria-labelledby="repo-step" className="flex flex-col gap-3">
              <h3 id="repo-step" className="font-mono text-xs uppercase tracking-widest text-muted-foreground">Repo</h3>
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
                    Change
                  </Button>
                </div>
              ) : (
                <ChooseRepo
                  active
                  reloadKey={`${auth.status?.via ?? ""}:${auth.status?.login ?? ""}`}
                  onSelect={(r) => {
                    setSelected(r);
                    setFolder(null);
                    setError(null);
                  }}
                  onLoaded={setRepos}
                />
              )}
            </section>
          )}
          {signedIn && selected && (
            <FindLocalCopy
              repo={selected}
              folder={folder}
              onFolder={setFolder}
              onConnect={(path) => void connectRepo(path, selected)}
              onSwitchRepo={(other, path) => {
                setSelected(other);
                setFolder(path);
              }}
              repos={repos}
              busy={busy}
            />
          )}
          <Button variant="ghost" size="sm" className="w-fit" disabled={busy} onClick={() => setGithub(false)}>
            Use a folder instead
          </Button>
        </>
      )}
      {error && (
        <p role="alert" className="rounded-md border border-status-danger-border bg-status-danger-muted px-3 py-2 text-sm text-status-danger-fg">
          {error}
        </p>
      )}
      {dialog}
    </div>
  );
}
