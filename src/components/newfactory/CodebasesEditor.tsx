import { useState } from "react";
import { FolderOpen, GitBranch, Loader2, Plus, Sparkles, Trash2, X } from "lucide-react";
import { Button } from "@/components/ui/button";
import { Card } from "@/components/ui/card";
import { IconButton } from "@/components/ui/icon-button";
import { Input } from "@/components/ui/input";
import { Label } from "@/components/ui/label";
import { ChooseRepo } from "@/components/ChooseRepo";
import { FindLocalCopy } from "@/components/FindLocalCopy";
import { GithubSignIn } from "@/components/GithubSignIn";
import { usePickFolder } from "@/components/PickFolder";
import { type DraftCodebase, type RepoChoice } from "@/lib/engine";
import { repoName } from "@/lib/repoFolder";
import { useGithubAuth } from "@/lib/useGithubAuth";

/** The name a Codebase is shown by: the one typed, else its folder's. */
export const codebaseName = (c: DraftCodebase) => c.name.trim() || repoName(c.folder.trim());

/** A GitHub repo and where its copy is on this computer: find one, clone it, or pick its folder. */
function AddRepo({ taken, onAdd, onCancel }: { taken: string[]; onAdd: (c: DraftCodebase) => void; onCancel: () => void }) {
  const auth = useGithubAuth();
  const [selected, setSelected] = useState<RepoChoice | null>(null);
  const [folder, setFolder] = useState<string | null>(null);
  const [repos, setRepos] = useState<RepoChoice[]>([]);
  const signedIn = !!auth.status && auth.status.via !== "signed_out";
  const already = selected && taken.includes(selected.full_name.toLowerCase());
  return (
    <Card className="flex flex-col gap-4 p-4">
      <div className="flex items-center justify-between gap-2">
        <h3 className="flex items-center gap-2 text-sm font-medium">
          <GitBranch className="size-4 text-muted-foreground" aria-hidden /> Add a GitHub repo
        </h3>
        <IconButton dense label="Cancel adding a repo" onClick={onCancel}>
          <X />
        </IconButton>
      </div>
      <GithubSignIn active compact />
      {signedIn &&
        (selected ? (
          <div className="flex items-center gap-2 rounded-md border bg-card px-3 py-2 text-sm">
            <span className="min-w-0 flex-1 truncate font-medium">{selected.full_name}</span>
            <Button
              variant="ghost"
              size="sm"
              onClick={() => {
                setSelected(null);
                setFolder(null);
              }}
            >
              Change
            </Button>
          </div>
        ) : (
          <ChooseRepo active reloadKey={`${auth.status?.via ?? ""}:${auth.status?.login ?? ""}`} onSelect={(r) => (setSelected(r), setFolder(null))} onLoaded={setRepos} />
        ))}
      {signedIn && selected && already && (
        <p role="alert" className="rounded-md border border-status-danger-border bg-status-danger-muted px-3 py-2 text-sm text-status-danger-fg">
          {selected.full_name} is already one of this Factory&apos;s Codebases. Choose another repo.
        </p>
      )}
      {signedIn && selected && !already && (
        <FindLocalCopy
          repo={selected}
          folder={folder}
          onFolder={setFolder}
          onConnect={(path) => onAdd({ name: selected.full_name.split("/")[1] ?? selected.full_name, folder: path, repo: selected.full_name, owns: "" })}
          onSwitchRepo={(other, path) => (setSelected(other), setFolder(path))}
          repos={repos}
          busy={false}
          actionLabel={`Add ${selected.full_name}`}
          simple
        />
      )}
    </Card>
  );
}

/**
 * The Factory's Codebases: add and remove them, each a GitHub repo's copy or a plain folder, and
 * say what each owns. Drafting the sentences is the engine's job; this only asks for it.
 */
export function CodebasesEditor({
  codebases,
  onChange,
  drafting,
  failures,
  onDraft,
}: {
  codebases: DraftCodebase[];
  onChange: (next: DraftCodebase[]) => void;
  /** Names of the Codebases whose sentence is being drafted now. */
  drafting: string[];
  /** Why a Codebase's sentence could not be drafted, by name. */
  failures: Record<string, string>;
  /** Draft these (every one without a sentence when empty). */
  onDraft: (names: string[]) => void;
}) {
  const { pick, dialog } = usePickFolder();
  const [adding, setAdding] = useState<"repo" | null>(null);
  const [error, setError] = useState<string | null>(null);
  const taken = codebases.flatMap((c) => (c.repo ? [c.repo.toLowerCase()] : []));
  const missing = codebases.filter((c) => !c.owns.trim() && c.folder.trim());
  const busy = drafting.length > 0;
  // One Codebase takes all the work, so its name and what it owns decide nothing.
  const several = codebases.length > 1;

  /** A name nobody has yet: the folder's, then `name-2`. */
  const unique = (base: string) => {
    let name = base;
    for (let n = 2; codebases.some((c) => c.name === name); n++) name = `${base}-${n}`;
    return name;
  };
  const add = (c: DraftCodebase) => {
    setError(null);
    if (codebases.some((x) => x.folder === c.folder)) {
      setError(`${c.folder} is already one of this Factory's Codebases.`);
      return;
    }
    onChange([...codebases, { ...c, name: unique(c.name) }]);
    setAdding(null);
  };
  const addFolder = async () => {
    try {
      const path = await pick();
      if (path) add({ name: repoName(path), folder: path, repo: null, owns: "" });
    } catch (e) {
      setError(e instanceof Error ? e.message : String(e));
    }
  };
  /** A Codebase of a linked home may come without a folder: folders belong to one computer. */
  const folderFor = async (i: number) => {
    setError(null);
    try {
      const path = await pick();
      if (!path) return;
      if (codebases.some((x) => x.folder === path)) setError(`${path} is already one of this Factory's Codebases.`);
      else edit(i, { folder: path });
    } catch (e) {
      setError(e instanceof Error ? e.message : String(e));
    }
  };
  const edit = (i: number, patch: Partial<DraftCodebase>) => onChange(codebases.map((c, j) => (j === i ? { ...c, ...patch } : c)));

  return (
    <section aria-labelledby="codebases-heading" className="flex flex-col gap-3">
      <div className="flex flex-wrap items-center justify-between gap-2">
        <h2 id="codebases-heading" className="font-mono text-xs uppercase tracking-widest text-muted-foreground">
          Codebases ({codebases.length})
        </h2>
        {several && missing.length > 0 && (
          <Button variant="outline" size="sm" disabled={busy} onClick={() => onDraft([])}>
            {busy ? <Loader2 className="animate-spin motion-reduce:animate-none" aria-hidden /> : <Sparkles aria-hidden />}
            Draft what {missing.length === 1 ? "it owns" : "each owns"}
          </Button>
        )}
      </div>

      {codebases.length === 0 && <p className="text-sm text-muted-foreground">None yet. Add the folders this Factory builds in.</p>}

      {codebases.map((c, i) => {
        const working = drafting.includes(c.name);
        const failure = failures[c.name];
        return (
          <Card key={`${c.folder}:${i}`} className="flex flex-col gap-3 p-4">
            <div className="flex items-start gap-2">
              <div className="min-w-0 flex-1">
                <p className="flex flex-wrap items-center gap-x-2 text-sm font-medium">
                  {codebaseName(c)}
                  {c.repo && (
                    <span className="flex items-center gap-1 font-mono text-xs font-normal text-muted-foreground">
                      <GitBranch className="size-3.5" aria-hidden /> {c.repo}
                    </span>
                  )}
                </p>
                {c.folder.trim() ? (
                  <p className="truncate font-mono text-xs text-muted-foreground" title={c.folder}>
                    {c.folder}
                  </p>
                ) : (
                  <Button variant="outline" size="sm" className="mt-2" disabled={busy} onClick={() => void folderFor(i)}>
                    <FolderOpen aria-hidden /> Choose its folder
                  </Button>
                )}
              </div>
              <IconButton dense label={`Remove ${codebaseName(c)}`} disabled={busy} onClick={() => onChange(codebases.filter((_, j) => j !== i))}>
                <Trash2 />
              </IconButton>
            </div>
            {several && <div className="grid gap-3 sm:grid-cols-[12rem_1fr]">
              <div className="flex flex-col gap-1.5">
                <Label htmlFor={`codebase-name-${i}`}>Name</Label>
                <Input id={`codebase-name-${i}`} value={c.name} placeholder={repoName(c.folder)} onChange={(e) => edit(i, { name: e.target.value })} />
              </div>
              <div className="flex flex-col gap-1.5">
                <Label htmlFor={`codebase-owns-${i}`}>What it owns</Label>
                <div className="flex gap-2">
                  <Input
                    id={`codebase-owns-${i}`}
                    value={c.owns}
                    disabled={working}
                    placeholder={working ? "Reading the folder..." : "The React app: screens and styles."}
                    onChange={(e) => edit(i, { owns: e.target.value })}
                  />
                  <IconButton label={`Draft what ${codebaseName(c)} owns again`} disabled={busy || !c.folder.trim()} onClick={() => onDraft([c.name])}>
                    {working ? <Loader2 className="animate-spin motion-reduce:animate-none" /> : <Sparkles />}
                  </IconButton>
                </div>
              </div>
            </div>}
            {failure && (
              <p role="alert" className="rounded-md border border-status-danger-border bg-status-danger-muted px-3 py-2 text-sm text-status-danger-fg">
                {failure}
              </p>
            )}
          </Card>
        );
      })}

      {adding === "repo" ? (
        <AddRepo taken={taken} onAdd={add} onCancel={() => setAdding(null)} />
      ) : (
        <div className="flex flex-wrap gap-2">
          <Button variant="outline" disabled={busy} onClick={() => setAdding("repo")}>
            <Plus aria-hidden /> Add a GitHub repo
          </Button>
          <Button variant="outline" disabled={busy} onClick={() => void addFolder()}>
            <FolderOpen aria-hidden /> Add a folder
          </Button>
        </div>
      )}
      {codebases.length >= 2 && missing.length > 0 && !busy && (
        <p className="text-sm text-muted-foreground">With two or more Codebases, each needs a sentence on what it owns before the Factory can be created: work is sent to the Codebase whose sentence fits.</p>
      )}
      {error && (
        <p role="alert" className="text-sm text-status-danger-fg">
          {error}
        </p>
      )}
      {dialog}
    </section>
  );
}
