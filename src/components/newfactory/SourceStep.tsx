import { useEffect, useState, type ReactNode } from "react";
import { Inbox, Loader2, Ban } from "lucide-react";
import { DpaperworkMark, GithubMark, JiraMark, LinearMark } from "@/components/BrandMarks";
import { RepoSelect } from "@/components/RepoSelect";
import { Badge } from "@/components/ui/badge";
import { Button } from "@/components/ui/button";
import { Card } from "@/components/ui/card";
import { Input } from "@/components/ui/input";
import { Label } from "@/components/ui/label";
import { RadioGroup, RadioGroupItem } from "@/components/ui/radio-group";
import { Select, SelectContent, SelectItem, SelectTrigger, SelectValue } from "@/components/ui/select";
import type { StepProps } from "@/components/newfactory/steps";
import { source, type DraftView, type SourceAccount } from "@/lib/engine";
import { message } from "@/lib/message";
import { cn } from "@/lib/utils";

type Kind = "github" | "dpaperwork" | "none";

/** The logo of a Source, in a quiet tile so every mark sits at the same size. */
function Tile({ children }: { children: ReactNode }) {
  return <span className="flex size-9 shrink-0 items-center justify-center rounded-lg border bg-background text-foreground [&_svg]:size-5">{children}</span>;
}

/** One Source you can take. */
function Choice({ value, picked, icon, title, children, body }: { value: Kind; picked: string; icon: ReactNode; title: string; children: ReactNode; body?: ReactNode }) {
  return (
    <div className={cn("rounded-lg border bg-card p-4 shadow-card", picked === value && "border-primary")}>
      <Label htmlFor={`source-${value}`} className="cursor-pointer font-normal">
        <span className="flex items-start gap-3">
          <RadioGroupItem value={value} id={`source-${value}`} />
          <Tile>{icon}</Tile>
          <span className="flex min-w-0 flex-1 flex-col gap-0.5">
            <span className="text-sm font-medium">{title}</span>
            <span className="text-sm text-muted-foreground">{children}</span>
          </span>
        </span>
      </Label>
      {picked === value && body && <div className="mt-4 flex flex-col gap-4 border-t pt-4">{body}</div>}
    </div>
  );
}

/** A Source that is shown but cannot be taken yet. */
function Coming({ title, icon }: { title: string; icon: ReactNode }) {
  return (
    <div className="flex items-center gap-3 rounded-lg border bg-card p-4 opacity-60" aria-disabled>
      <RadioGroupItem value={title} id={`source-${title}`} disabled />
      <Tile>{icon}</Tile>
      <Label htmlFor={`source-${title}`} className="flex flex-1 items-center gap-2 text-sm font-medium">
        {title}
        <Badge variant="outline" className="font-normal text-muted-foreground">Coming later</Badge>
      </Label>
    </div>
  );
}

function GithubBody({ view, repos, setRepos, issues, setIssues }: { view: DraftView; repos: Record<string, string>; setRepos: (r: Record<string, string>) => void; issues: string; setIssues: (v: string) => void }) {
  return (
    <div className="flex flex-col gap-3">
      <p className="text-sm text-muted-foreground">Pick the repo each Codebase's issues are in. A card says which repo its issue is in.</p>
      {view.draft.codebases.map((c) => (
        <div key={c.name} className="flex flex-col gap-1.5">
          <Label htmlFor={`repo-${c.name}`}>
            Issues for <span className="font-medium">{c.name}</span>
          </Label>
          <RepoSelect id={`repo-${c.name}`} value={repos[c.name] ?? ""} onChange={(r) => setRepos({ ...repos, [c.name]: r })} />
        </div>
      ))}
      <div className="flex flex-col gap-1.5">
        <Label htmlFor="issues-repo">A repo that holds only issues (optional)</Label>
        <RepoSelect id="issues-repo" value={issues} onChange={setIssues} placeholder="None" optional />
      </div>
    </div>
  );
}

function DpaperworkBody({ view, act, busy }: Pick<StepProps, "act" | "busy"> & { view: DraftView }) {
  const connected = view.draft.source?.kind === "dpaperwork" ? view.draft.source : null;
  const [address, setAddress] = useState(connected?.address ?? "");
  const [token, setToken] = useState("");
  const [account, setAccount] = useState<SourceAccount | null>(null);
  const [project, setProject] = useState("");
  const [error, setError] = useState<string | null>(null);
  const [looking, setLooking] = useState(false);

  const find = async () => {
    setLooking(true);
    setError(null);
    try {
      const found = await source.projects(address, token);
      setAccount(found);
      setProject(found.projects[0]?.id ?? "");
    } catch (e) {
      setAccount(null);
      setError(message(e));
    } finally {
      setLooking(false);
    }
  };

  const connect = async () => {
    const picked = account?.projects.find((p) => p.id === project);
    if (!picked) return;
    if (await act({ type: "connect_draft_dpaperwork", address, token, project_id: picked.id, project_name: picked.name })) setToken("");
  };

  return (
    <div className="flex flex-col gap-3">
      {connected && !account && (
        <p className="text-sm">
          Connected to <span className="font-medium">{connected.project_name}</span>. To use another Project or token, paste a token below.
        </p>
      )}
      <p className="text-sm text-muted-foreground">
        In dpaperwork, open Settings, then MCP. Copy the address and make a token. The token is kept in your keychain when you create the Factory, never in the draft.
      </p>
      <form
        className="flex flex-col gap-3"
        onSubmit={(e) => {
          e.preventDefault();
          void find();
        }}
      >
        <div className="flex flex-col gap-1.5">
          <Label htmlFor="dp-address">Address</Label>
          <Input id="dp-address" value={address} onChange={(e) => { setAddress(e.target.value); setAccount(null); }} placeholder="https://.../api/workspaces/.../mcp" autoComplete="off" />
        </div>
        <div className="flex flex-col gap-1.5">
          <Label htmlFor="dp-token">Token</Label>
          <Input id="dp-token" type="password" value={token} onChange={(e) => { setToken(e.target.value); setAccount(null); }} autoComplete="off" />
        </div>
        {!account && (
          <div>
            <Button type="submit" variant="outline" disabled={!address.trim() || !token.trim() || looking}>
              {looking && <Loader2 className="animate-spin motion-reduce:animate-none" aria-hidden />}
              Show Projects
            </Button>
          </div>
        )}
      </form>
      {error && <p role="alert" className="text-sm text-status-danger-fg">{error}</p>}
      {account && (
        <div className="flex flex-col gap-3">
          <div className="flex flex-col gap-1.5">
            <Label htmlFor="dp-project">Project in {account.workspace}</Label>
            <Select value={project} onValueChange={setProject}>
              <SelectTrigger id="dp-project">
                <SelectValue />
              </SelectTrigger>
              <SelectContent>
                {account.projects.map((p) => (
                  <SelectItem key={p.id} value={p.id}>{p.name}</SelectItem>
                ))}
              </SelectContent>
            </Select>
          </div>
          <div>
            <Button disabled={busy || !project} onClick={() => void connect()}>
              Connect dpaperwork
            </Button>
          </div>
        </div>
      )}
    </div>
  );
}

/**
 * Step 5: where work comes from. GitHub issues (every Codebase's repo, and an optional repo that
 * holds only issues), dpaperwork, or none. The rest are shown, not offered.
 */
export function SourceStep({ view, act, busy, setPending }: StepProps & { view: DraftView }) {
  const [picked, setPicked] = useState<string>(view.draft.source?.kind ?? "");
  const [repos, setRepos] = useState<Record<string, string>>({
    // Each Codebase that came from a GitHub repo starts with that repo.
    ...Object.fromEntries(view.draft.codebases.flatMap((c) => (c.repo ? [[c.name, c.repo]] : []))),
    ...view.draft.github.codebase_repos,
  });
  const [issues, setIssues] = useState(view.draft.github.issues_repo ?? "");
  useEffect(() => {
    if (picked === "none") setPending([{ type: "choose_draft_source", source: { kind: "none" } }]);
    else if (picked === "github")
      setPending([
        { type: "set_draft_github_repos", codebase_repos: repos, issues_repo: issues.trim() || null },
        { type: "choose_draft_source", source: { kind: "github" } },
      ]);
    else setPending([]);
    return () => setPending([]);
  }, [picked, repos, issues, setPending]);
  return (
    <>
      <div className="flex flex-col gap-1.5">
        <h1 className="text-xl font-semibold">Where does work come from?</h1>
        <p className="max-w-[65ch] text-sm text-muted-foreground">A Source turns what lives elsewhere into Cards. You can change it later in Settings.</p>
      </div>
      <RadioGroup value={picked} onValueChange={setPicked} aria-label="Source" className="gap-3">
        <Choice value="github" picked={picked} icon={<GithubMark />} title="GitHub issues" body={<GithubBody view={view} repos={repos} setRepos={setRepos} issues={issues} setIssues={setIssues} />}>
          Issues from each Codebase&apos;s repo, and from a repo that holds only issues.
        </Choice>
        <Choice value="dpaperwork" picked={picked} icon={<DpaperworkMark />} title="dpaperwork" body={<DpaperworkBody view={view} act={act} busy={busy} />}>
          Tasks from a dpaperwork Project become Cards.
        </Choice>
        <Choice value="none" picked={picked} icon={<Ban aria-hidden />} title="None">
          You type the work in on the board. No account needed.
        </Choice>
        <Coming title="Jira" icon={<JiraMark />} />
        <Coming title="Linear" icon={<LinearMark />} />
        <Coming title="GitHub Projects" icon={<GithubMark />} />
      </RadioGroup>
      <p className="flex items-center gap-2 text-xs text-muted-foreground">
        <Inbox aria-hidden className="size-3.5" />
        Jira, Linear and GitHub Projects are planned.
      </p>
    </>
  );
}
