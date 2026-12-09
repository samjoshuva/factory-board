import { useCallback, useEffect, useRef, useState } from "react";
import { Folder, GitBranch } from "lucide-react";
import { Button } from "@/components/ui/button";
import { Dialog, DialogContent, DialogDescription, DialogFooter, DialogHeader, DialogTitle } from "@/components/ui/dialog";
import { Progress } from "@/components/ui/progress";
import { Skeleton } from "@/components/ui/skeleton";
import { engine, isDemo, repos as reposApi, type CloneProgress, type LocalClone, type RepoChoice } from "@/lib/engine";

const message = (e: unknown) => (e instanceof Error ? e.message : String(e));

/** `/Users/sam/dev` as `~/dev`, for reading. */
const tidy = (path: string) => path.replace(/^\/Users\/[^/]+/, "~");

const sameRepo = (a: string, b: string) => a.toLowerCase() === b.toLowerCase();

type CloneState =
  | { kind: "idle" }
  | { kind: "running"; stage: string; percent: number | null }
  | { kind: "failed"; text: string };

/** The demo has no native picker: this small dialog lists pretend folders instead. */
function DemoFolderDialog({ onDone }: { onDone: (path: string | null) => void }) {
  const folders = reposApi.demoFolders();
  return (
    <Dialog open onOpenChange={(open) => !open && onDone(null)}>
      <DialogContent className="max-w-md">
        <DialogHeader>
          <DialogTitle>Choose a folder</DialogTitle>
          <DialogDescription>The demo has no file system, so these pretend folders stand in for the macOS picker.</DialogDescription>
        </DialogHeader>
        <ul className="flex flex-col gap-1">
          {folders.map((f) => (
            <li key={f.path}>
              <Button variant="ghost" className="h-auto w-full flex-col items-start gap-0.5 px-2.5 py-2 text-left" onClick={() => onDone(f.path)}>
                <span className="w-full truncate font-medium">{f.path}</span>
                <span className="text-xs font-normal text-muted-foreground">{f.github ? `Origin: ${f.github}` : "Not a git repo"}</span>
              </Button>
            </li>
          ))}
        </ul>
        <DialogFooter>
          <Button variant="outline" onClick={() => onDone(null)}>
            Cancel
          </Button>
        </DialogFooter>
      </DialogContent>
    </Dialog>
  );
}

/**
 * Step 3 of the connect dialog: where the chosen repo lives on this computer. Detected copies are
 * one-click suggestions; the folder picker takes any other folder and checks it is this repo; Clone
 * makes a fresh copy. There is no typed path. `onConnect` runs the connect for a folder.
 */
export function FindLocalCopy({
  repo,
  folder,
  onFolder,
  onConnect,
  onSwitchRepo,
  repos,
  busy,
}: {
  repo: RepoChoice;
  folder: string | null;
  onFolder: (path: string | null) => void;
  onConnect: (path: string) => void;
  /** The founder chose a folder that belongs to another of their repos and wants that one. */
  onSwitchRepo: (repo: RepoChoice, folder: string) => void;
  repos: RepoChoice[];
  busy: boolean;
}) {
  const [clones, setClones] = useState<LocalClone[] | null>(null);
  const [problem, setProblem] = useState<{ text: string; other?: RepoChoice; path?: string } | null>(null);
  const [clone, setClone] = useState<CloneState>({ kind: "idle" });
  const [parent, setParent] = useState("");
  const [demoPick, setDemoPick] = useState<((path: string | null) => void) | null>(null);
  const [checking, setChecking] = useState(false);
  const name = repo.full_name.split("/")[1] ?? repo.full_name;
  const onFolderRef = useRef(onFolder);
  onFolderRef.current = onFolder;

  useEffect(() => {
    let live = true;
    setClones(null);
    setProblem(null);
    setClone({ kind: "idle" });
    reposApi
      .findLocalClones(repo.full_name)
      .then((found) => {
        if (!live) return;
        setClones(found);
        if (found[0]) onFolderRef.current(found[0].path);
      })
      .catch(() => live && setClones([]));
    return () => {
      live = false;
    };
  }, [repo.full_name]);

  useEffect(() => {
    void reposApi.defaultCloneParent().then(setParent, () => undefined);
  }, []);

  useEffect(() => {
    if (clone.kind !== "running") return;
    return reposApi.onCloneProgress((p: CloneProgress) => {
      if (sameRepo(p.full_name, repo.full_name)) setClone({ kind: "running", stage: p.stage, percent: p.percent });
    });
  }, [clone.kind, repo.full_name]);

  const pick = useCallback(
    (start?: string): Promise<string | null> =>
      isDemo ? new Promise((resolve) => setDemoPick(() => (path: string | null) => (setDemoPick(null), resolve(path)))) : reposApi.chooseFolder(start),
    [],
  );

  /** Choose a folder, then check it is a copy of this repo before it can be used. */
  const chooseFolder = async () => {
    setProblem(null);
    let path: string | null;
    try {
      path = await pick(folder ?? undefined);
    } catch (e) {
      return setProblem({ text: `Could not open the folder picker. ${message(e)}` });
    }
    if (!path) return;
    setChecking(true);
    try {
      const found = await engine.inspectRepo(path);
      if (!found.github) {
        return setProblem({
          text: `${tidy(path)} is not linked to a GitHub repo, so the board cannot sync it. Choose the folder that holds ${repo.full_name}, or clone it.`,
        });
      }
      if (!sameRepo(found.github, repo.full_name)) {
        const other = repos.find((r) => sameRepo(r.full_name, found.github ?? "") && r.connectable);
        return setProblem({
          text: `${tidy(path)} is a copy of ${found.github}, not ${repo.full_name}. Choose the folder that holds ${repo.full_name}, or clone it.`,
          other,
          path,
        });
      }
      onFolder(path);
    } catch (e) {
      setProblem({ text: message(e) });
    } finally {
      setChecking(false);
    }
  };

  const chooseParent = async () => {
    try {
      const path = await pick(parent || undefined);
      if (path) setParent(path);
    } catch (e) {
      setClone({ kind: "failed", text: `Could not open the folder picker. ${message(e)}` });
    }
  };

  const startClone = async () => {
    setProblem(null);
    setClone({ kind: "running", stage: "Starting", percent: null });
    try {
      const path = await reposApi.clone(repo.full_name, parent);
      setClone({ kind: "idle" });
      onFolder(path);
      onConnect(path);
    } catch (e) {
      setClone({ kind: "failed", text: message(e) });
    }
  };

  const detected = clones ?? [];
  const chosenElsewhere = folder !== null && !detected.some((c) => c.path === folder);
  const running = clone.kind === "running";
  const noSuggestions = clones !== null && detected.length === 0 && !folder;

  return (
    <section aria-labelledby="local-step" className="flex flex-col gap-3">
      <h3 id="local-step" className="font-mono text-xs uppercase tracking-widest text-muted-foreground">
        Step 3 · Find it on this computer
      </h3>

      {clones === null ? (
        <div className="flex flex-col gap-2" aria-busy="true" aria-label="Looking for copies on this computer">
          <Skeleton className="h-12 w-full" />
          <Skeleton className="h-12 w-full" />
        </div>
      ) : (
        <>
          {detected.length > 0 && (
            <fieldset className="flex flex-col gap-1.5">
              <legend className="mb-1.5 text-sm text-muted-foreground">
                {detected.length === 1 ? "Found a copy of this repo here:" : "Found copies of this repo here:"}
              </legend>
              {detected.map((c) => (
                <label
                  key={c.path}
                  className="flex cursor-pointer items-center gap-3 rounded-md border bg-card px-3 py-2 text-sm has-[:checked]:border-foreground has-[:focus-visible]:ring-2 has-[:focus-visible]:ring-ring"
                >
                  <input
                    type="radio"
                    name="local-copy"
                    className="size-4 accent-primary"
                    checked={folder === c.path}
                    onChange={() => (setProblem(null), onFolder(c.path))}
                  />
                  <span className="min-w-0 flex-1">
                    <span className="block truncate font-medium">{tidy(c.path)}</span>
                  </span>
                  {c.branch && (
                    <span className="flex shrink-0 items-center gap-1 font-mono text-xs text-muted-foreground">
                      <GitBranch className="size-3.5" aria-hidden />
                      {c.branch}
                    </span>
                  )}
                </label>
              ))}
            </fieldset>
          )}

          {noSuggestions && <p className="text-sm text-muted-foreground">No copy of {repo.full_name} was found in the usual folders.</p>}

          {chosenElsewhere && (
            <div className="flex items-center gap-2 rounded-md border bg-card px-3 py-2 text-sm">
              <Folder className="size-4 shrink-0 text-muted-foreground" aria-hidden />
              <span className="min-w-0 flex-1 truncate font-medium" title={folder ?? undefined}>
                {tidy(folder ?? "")}
              </span>
              <Button variant="ghost" size="sm" onClick={() => void chooseFolder()} disabled={checking || running}>
                Change
              </Button>
            </div>
          )}

          {problem && (
            <div role="alert" className="flex flex-col gap-2 rounded-md border border-status-danger-border bg-status-danger-muted px-3 py-2 text-sm text-status-danger-fg">
              <p>{problem.text}</p>
              {problem.other && problem.path && (
                <div>
                  <Button variant="outline" size="sm" onClick={() => onSwitchRepo(problem.other as RepoChoice, problem.path as string)}>
                    Connect {problem.other.full_name} instead
                  </Button>
                </div>
              )}
            </div>
          )}

          {running ? (
            <div className="flex flex-col gap-2 rounded-md border bg-muted p-3" aria-live="polite">
              <p className="text-sm">
                Cloning {repo.full_name} into {tidy(parent)}/{name}
              </p>
              <Progress value={clone.percent ?? 0} aria-label="Clone progress" />
              <div className="flex items-center justify-between gap-2">
                <p className="font-mono text-xs uppercase tracking-widest tabular-nums text-muted-foreground">
                  {clone.stage}
                  {clone.percent !== null ? ` ${clone.percent}%` : "..."}
                </p>
                <Button variant="ghost" size="sm" onClick={() => void reposApi.cancelClone()}>
                  Cancel
                </Button>
              </div>
            </div>
          ) : (
            <>
              <div className="flex flex-wrap items-center gap-2">
                {folder ? (
                  <Button onClick={() => onConnect(folder)} disabled={busy || checking}>
                    Connect {repo.full_name}
                  </Button>
                ) : (
                  <Button onClick={() => void chooseFolder()} disabled={checking}>
                    <Folder aria-hidden />
                    Choose folder...
                  </Button>
                )}
                {folder && !chosenElsewhere && (
                  <Button variant="outline" onClick={() => void chooseFolder()} disabled={checking}>
                    Choose another folder...
                  </Button>
                )}
              </div>

              {clone.kind === "failed" && (
                <div role="alert" className="flex flex-col gap-2 rounded-md border border-status-danger-border bg-status-danger-muted px-3 py-2 text-sm text-status-danger-fg">
                  <p>{clone.text}</p>
                  <div className="flex gap-2">
                    <Button variant="outline" size="sm" onClick={() => void startClone()}>
                      Retry
                    </Button>
                    <Button variant="ghost" size="sm" onClick={() => void chooseParent()}>
                      Choose another folder to clone into
                    </Button>
                  </div>
                </div>
              )}

              <div className="flex flex-wrap items-center gap-x-3 gap-y-2 border-t pt-3">
                <Button variant="outline" size="sm" onClick={() => void startClone()} disabled={!parent || busy}>
                  Clone to {tidy(parent)}
                </Button>
                <Button variant="ghost" size="sm" onClick={() => void chooseParent()} disabled={!parent}>
                  Change clone folder...
                </Button>
                <span className="text-xs text-muted-foreground">Makes a fresh copy at {tidy(parent)}/{name}.</span>
              </div>
            </>
          )}
        </>
      )}
      {demoPick && <DemoFolderDialog onDone={demoPick} />}
    </section>
  );
}
