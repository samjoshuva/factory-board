import { useState } from "react";
import { FolderOpen } from "lucide-react";
import { toast } from "sonner";
import { Button } from "@/components/ui/button";
import { Input } from "@/components/ui/input";
import { engine, isDemo, repos as reposApi } from "@/lib/engine";
import { repoName, writeConnection } from "@/lib/repoFolder";

const message = (e: unknown) => (e instanceof Error ? e.message : String(e));

/** Use any folder as the Project, with or without Git. Without Git each card works in its own folder beside it. */
export function ConnectFolder({ onConnected }: { onConnected: (folder: string, git: boolean) => void }) {
  const [path, setPath] = useState("");
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);

  const choose = async () => {
    try {
      const picked = await reposApi.chooseFolder(path || undefined);
      if (picked) setPath(picked);
    } catch (e) {
      setError(`Could not open the folder picker. ${message(e)}`);
    }
  };

  const connect = async () => {
    const folder = path.trim();
    if (!folder) return;
    setBusy(true);
    try {
      const git = await engine.connectFolder(folder);
      writeConnection(repoName(folder), folder);
      setError(null);
      toast.success(git ? "Folder connected." : "Folder connected. Typed cards run in a folder of their own.");
      onConnected(folder, git);
    } catch (e) {
      setError(message(e));
    } finally {
      setBusy(false);
    }
  };

  return (
    <section aria-labelledby="folder-step" className="flex flex-col gap-3 border-t pt-4">
      <h3 id="folder-step" className="font-mono text-xs uppercase tracking-widest text-muted-foreground">
        Or use a folder without Git
      </h3>
      <p className="text-sm text-muted-foreground">
        Any folder can be a Project. Type a piece of work and the agent does it in a folder of its own beside this one, with no
        GitHub issue, repository or pull request.
      </p>
      <div className="flex gap-2">
        <Input
          aria-label="Project folder"
          placeholder="/Users/you/notes"
          value={path}
          onChange={(e) => setPath(e.target.value)}
          className="font-mono"
        />
        {!isDemo && (
          <Button variant="outline" onClick={() => void choose()} disabled={busy}>
            <FolderOpen className="size-4" aria-hidden />
            Choose
          </Button>
        )}
        <Button onClick={() => void connect()} disabled={busy || !path.trim()}>
          Use this folder
        </Button>
      </div>
      {error && (
        <p role="alert" className="rounded-md border border-status-danger-border bg-status-danger-muted px-3 py-2 text-sm text-status-danger-fg">
          {error}
        </p>
      )}
    </section>
  );
}
