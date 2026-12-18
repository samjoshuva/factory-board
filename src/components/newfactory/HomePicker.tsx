import { useEffect, useState } from "react";
import { HardDrive } from "lucide-react";
import { GithubMark } from "@/components/BrandMarks";
import { Card } from "@/components/ui/card";
import { Button } from "@/components/ui/button";
import { Input } from "@/components/ui/input";
import { Label } from "@/components/ui/label";
import { RadioGroup, RadioGroupItem } from "@/components/ui/radio-group";
import { Switch } from "@/components/ui/switch";
import { ChooseRepo } from "@/components/ChooseRepo";
import { FindLocalCopy } from "@/components/FindLocalCopy";
import { GithubSignIn } from "@/components/GithubSignIn";
import { FolderField, type StepProps } from "@/components/newfactory/steps";
import type { DraftHome, DraftView, RepoChoice } from "@/lib/engine";
import { useGithubAuth } from "@/lib/useGithubAuth";
import { repoName } from "@/lib/repoFolder";
import { cn } from "@/lib/utils";

type Kind = DraftHome["type"];

/**
 * The home step's choice: this machine, an existing GitHub repo, or a new repo. Signing in to
 * GitHub happens here, with the same pieces the board uses. Picking a repo only reads; nothing
 * is made on GitHub until Create.
 */
export function HomePicker({ view, setPending }: Pick<StepProps, "setPending"> & { view: DraftView }) {
  const home = view.draft.home;
  const auth = useGithubAuth();
  const signedIn = !!auth.status && auth.status.via !== "signed_out";
  const [kind, setKind] = useState<Kind>(home?.type ?? "local");
  const [localFolder, setLocalFolder] = useState(home?.type === "local" ? home.folder : "");
  const [newFolder, setNewFolder] = useState(home?.type === "new_repo" ? home.folder : "");
  // The repo's name follows the folder's until it is typed over.
  const [typedName, setTypedName] = useState<string | null>(home?.type === "new_repo" && home.name ? home.name : null);
  const newName = typedName ?? repoName(newFolder.trim());
  const [isPrivate, setPrivate] = useState(home?.type === "new_repo" ? home.private : true);
  const [selected, setSelected] = useState<string | null>(home?.type === "existing_repo" ? home.repo : null);
  const [copy, setCopy] = useState<string | null>(home?.type === "existing_repo" ? home.folder : null);
  const [repos, setRepos] = useState<RepoChoice[]>([]);
  const chosen = repos.find((r) => r.full_name === selected) ?? null;

  useEffect(() => {
    let commands: DraftHome | null = null;
    if (kind === "local" && localFolder.trim()) commands = { type: "local", folder: localFolder };
    else if (kind === "new_repo" && signedIn && newFolder.trim()) commands = { type: "new_repo", folder: newFolder, private: isPrivate, name: newName.trim() };
    else if (kind === "existing_repo" && signedIn && selected && copy) commands = { type: "existing_repo", repo: selected, folder: copy };
    setPending(commands ? [{ type: "set_draft_home", home: commands }] : []);
    return () => setPending([]);
  }, [kind, localFolder, newFolder, newName, isPrivate, selected, copy, signedIn, setPending]);

  const option = (value: Kind, id: string, icon: React.ReactNode, title: string, text: string) => (
    <div className="flex items-start gap-3">
      <RadioGroupItem value={value} id={id} />
      <div className="min-w-0 flex-1">
        <Label htmlFor={id} className="flex items-center gap-2 text-sm font-medium">
          {icon} {title}
        </Label>
        <p className="text-sm text-muted-foreground">{text}</p>
      </div>
    </div>
  );

  const github = kind !== "local";
  return (
    <div className="grid gap-3">
      <RadioGroup value={kind} onValueChange={(v) => setKind(v as Kind)} aria-label="Where the files live" className="gap-3">
        <Card className={cn("flex flex-col gap-4 p-4", kind === "existing_repo" && "border-primary")}>
          {option("existing_repo", "home-existing", <GithubMark className="size-4 text-foreground" />, "A repo I already have on GitHub", "Pick one of your repos. Create adds the Factory's files in a pull request, and its default branch is never touched.")}
          {kind === "existing_repo" && body()}
        </Card>
        <Card className={cn("flex flex-col gap-4 p-4", kind === "new_repo" && "border-primary")}>
          {option("new_repo", "home-new", <GithubMark className="size-4 text-foreground" />, "A new repo on GitHub", "Make a new repo just for the Factory's files, with the name you give it below. It is made when you press Create.")}
          {kind === "new_repo" && body()}
        </Card>
        <Card className={cn("flex flex-col gap-4 p-4", kind === "local" && "border-primary")}>
          {option("local", "home-local", <HardDrive aria-hidden className="size-4 text-muted-foreground" />, "This machine", "A folder here. No account needed, and Git is optional.")}
          {kind === "local" && <FolderField id="home-folder" label="Folder for the Factory's files" value={localFolder} onChange={setLocalFolder} />}
        </Card>
      </RadioGroup>
    </div>
  );

  function body() {
    return (
      <div className="flex flex-col gap-4 pl-7">
        <GithubSignIn active={github} compact />
        {signedIn && kind === "existing_repo" && (
          <>
            <section aria-labelledby="home-repo" className="flex flex-col gap-3">
              <h3 id="home-repo" className="font-mono text-xs uppercase tracking-widest text-muted-foreground">Repo</h3>
              {selected ? (
                <div className="flex items-center gap-2 rounded-md border bg-card px-3 py-2 text-sm">
                  <span className="min-w-0 flex-1 truncate font-medium">{selected}</span>
                  <Button
                    variant="ghost"
                    size="sm"
                    onClick={() => {
                      setSelected(null);
                      setCopy(null);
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
                    setSelected(r.full_name);
                    setCopy(null);
                  }}
                  onLoaded={setRepos}
                />
              )}
            </section>
            {chosen && (
              <FindLocalCopy
                repo={chosen}
                folder={copy}
                onFolder={setCopy}
                onConnect={setCopy}
                onSwitchRepo={(other, path) => {
                  setSelected(other.full_name);
                  setCopy(path);
                }}
                repos={repos}
                busy={false}
                simple
              />
            )}
          </>
        )}
        {signedIn && kind === "new_repo" && (
          <>
            <FolderField id="home-new-folder" label="Folder on this machine for the new repo" value={newFolder} onChange={setNewFolder} />
            <div className="flex flex-col gap-1.5">
              <Label htmlFor="home-new-name">Name of the new repo</Label>
              <Input id="home-new-name" value={newName} placeholder="factory-files" onChange={(e) => setTypedName(e.target.value)} autoComplete="off" />
            </div>
            <div className="flex items-center gap-3">
              <Switch id="home-private" checked={isPrivate} onCheckedChange={setPrivate} />
              <Label htmlFor="home-private" className="text-sm font-normal">
                Private repo
              </Label>
            </div>
            <p className="text-sm text-muted-foreground">Not made until you press Create. If you already have a repo of this name, choose it above as an existing repo instead.</p>
          </>
        )}
      </div>
    );
  }
}
