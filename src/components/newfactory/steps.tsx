import { useEffect, useState, type ReactNode } from "react";
import { FolderOpen, GitPullRequest, HardDrive, Inbox, ListChecks, Pencil, Plus, Sparkles } from "lucide-react";
import { Badge } from "@/components/ui/badge";
import { Button } from "@/components/ui/button";
import { Card } from "@/components/ui/card";
import { Input } from "@/components/ui/input";
import { Label } from "@/components/ui/label";
import { RadioGroup, RadioGroupItem } from "@/components/ui/radio-group";
import { Textarea } from "@/components/ui/textarea";
import { usePickFolder } from "@/components/PickFolder";
import { Files } from "@/components/SetupSteps";
import { Problems, WaySummary } from "@/components/WaySummary";
import { BundleContents, BundleStart } from "@/components/newfactory/BundleImport";
import { engine, type DraftView, type FactoryCommand, type WorkflowTemplate } from "@/lib/engine";
import { repoName } from "@/lib/repoFolder";
import { cn } from "@/lib/utils";

export interface StepProps {
  busy: boolean;
  /** Send commands to the engine; resolves false when it refused (the words are on the page). */
  act: (...commands: FactoryCommand[]) => Promise<boolean>;
  /** What this step sends when the person moves on. Empty when it has nothing to send yet. */
  setPending: (commands: FactoryCommand[]) => void;
}

function Heading({ title, children }: { title: string; children: ReactNode }) {
  return (
    <div className="flex flex-col gap-1.5">
      <h1 className="text-xl font-semibold">{title}</h1>
      <p className="max-w-[65ch] text-sm text-muted-foreground">{children}</p>
    </div>
  );
}

/** A choice that is shown but cannot be taken yet, with the reason in a word or two. */
function Later({ icon, title, children, tag = "Later" }: { icon: ReactNode; title: string; children: ReactNode; tag?: string }) {
  return (
    <Card className="flex items-start gap-3 p-4 opacity-70" aria-disabled>
      <span className="mt-0.5 text-muted-foreground [&_svg]:size-4">{icon}</span>
      <div className="min-w-0 flex-1">
        <p className="flex items-center gap-2 text-sm font-medium">
          {title}
          <Badge variant="outline" className="font-normal text-muted-foreground">{tag}</Badge>
        </p>
        <p className="text-sm text-muted-foreground">{children}</p>
      </div>
    </Card>
  );
}

export function StartStep({ act, busy, setPending, started }: StepProps & { started: boolean }) {
  useEffect(() => setPending([]), [setPending]);
  return (
    <>
      <Heading title="Make a Factory">
        A Factory is one board for one scope of work, named after it, such as &ldquo;Issue tracker factory&rdquo;. It groups the folders it builds in. Nothing is written
        until the last step.
      </Heading>
      <div className="grid gap-3">
        <Card className="flex items-start gap-3 p-4">
          <Sparkles aria-hidden className="mt-0.5 size-4 text-muted-foreground" />
          <div className="min-w-0 flex-1">
            <p className="text-sm font-medium">From scratch</p>
            <p className="text-sm text-muted-foreground">
              {started ? "You are making a Factory from scratch. What you entered is kept." : "Name it, say which folders it builds in, and start from a Template."}
            </p>
          </div>
          {!started && (
            <Button disabled={busy} onClick={() => void act({ type: "start_draft", start: { type: "scratch" } })}>
              Start
            </Button>
          )}
        </Card>
        <Later icon={<FolderOpen aria-hidden />} title="Link a home that already holds a Factory">
          Open a Factory a teammate, or you, made earlier.
        </Later>
        <BundleStart busy={busy} act={act} started={started} />
      </div>
    </>
  );
}

/** A folder, typed or chosen. The pick fills the box; the box is what is kept. */
function FolderField({ id, value, onChange, label }: { id: string; value: string; onChange: (folder: string) => void; label: string }) {
  const { pick, dialog } = usePickFolder();
  return (
    <div className="flex flex-col gap-1.5">
      <Label htmlFor={id}>{label}</Label>
      <div className="flex gap-2">
        <Input id={id} value={value} placeholder="/Users/you/work/folder" onChange={(e) => onChange(e.target.value)} className="font-mono text-xs" />
        <Button
          type="button"
          variant="outline"
          onClick={() =>
            void pick(value || undefined).then((path) => {
              if (path) onChange(path);
            })
          }
        >
          <FolderOpen aria-hidden /> Choose
        </Button>
      </div>
      {dialog}
    </div>
  );
}

export function HomeStep({ view, setPending }: StepProps & { view: DraftView }) {
  const [folder, setFolder] = useState(view.draft.home?.folder ?? "");
  useEffect(() => {
    setPending(folder.trim() ? [{ type: "set_draft_home", home: { type: "local", folder } }] : []);
    return () => setPending([]);
  }, [folder, setPending]);
  return (
    <>
      <Heading title="Where do the Factory's files live?">
        The Factory&apos;s own files (its name, Codebases, Workflows and instructions) are kept in a <span className="font-mono text-xs">.factory</span> folder in one home, so they can be read and
        shared like code.
      </Heading>
      <div className="grid gap-3">
        <Later icon={<GitPullRequest aria-hidden />} title="An existing GitHub repo" tag="After sign-in">
          Create opens a pull request with the files.
        </Later>
        <Later icon={<Plus aria-hidden />} title="A new GitHub repo" tag="After sign-in">
          Made when you press Create, named after the Factory.
        </Later>
        <Card className="flex flex-col gap-4 border-primary p-4">
          <RadioGroup value="local" aria-label="Where the files live">
            <div className="flex items-start gap-3">
              <RadioGroupItem value="local" id="home-local" />
              <div className="min-w-0 flex-1">
                <Label htmlFor="home-local" className="flex items-center gap-2 text-sm font-medium">
                  <HardDrive aria-hidden className="size-4 text-muted-foreground" /> This machine
                </Label>
                <p className="text-sm text-muted-foreground">A folder here. No account needed, and Git is optional.</p>
              </div>
            </div>
          </RadioGroup>
          <FolderField id="home-folder" label="Folder for the Factory's files" value={folder} onChange={setFolder} />
        </Card>
      </div>
    </>
  );
}

export function FactoryStep({ view, setPending }: StepProps & { view: DraftView }) {
  const first = view.draft.codebases[0];
  const [name, setName] = useState(view.draft.name);
  const [description, setDescription] = useState(view.draft.description);
  const [folder, setFolder] = useState(first?.folder ?? "");
  const [cbName, setCbName] = useState(first?.name ?? "");
  const [owns, setOwns] = useState(first?.owns ?? "");
  const codebaseName = cbName.trim() || (folder.trim() ? repoName(folder.trim()) : "");
  useEffect(() => {
    setPending(
      name.trim() && folder.trim()
        ? [
            { type: "set_draft_factory", name, description },
            { type: "set_draft_codebases", codebases: [{ name: codebaseName, folder, owns }] },
          ]
        : [],
    );
    return () => setPending([]);
  }, [name, description, folder, codebaseName, owns, setPending]);
  return (
    <>
      <Heading title="Name the Factory and the Codebase it builds in">
        A Codebase is a folder, with Git or without. Say in a sentence what it owns, so work goes to the right one.
      </Heading>
      <div className="flex flex-col gap-4">
        <div className="flex flex-col gap-1.5">
          <Label htmlFor="factory-name">Name</Label>
          <Input id="factory-name" autoFocus value={name} placeholder="Issue tracker factory" onChange={(e) => setName(e.target.value)} />
        </div>
        <div className="flex flex-col gap-1.5">
          <Label htmlFor="factory-description">Description</Label>
          <Textarea id="factory-description" rows={2} value={description} placeholder="What this Factory is for, for someone reading its files." onChange={(e) => setDescription(e.target.value)} />
        </div>
        <Card className="flex flex-col gap-4 p-4">
          <h2 className="font-mono text-xs uppercase tracking-widest text-muted-foreground">Codebase</h2>
          <FolderField id="codebase-folder" label="Folder" value={folder} onChange={setFolder} />
          <div className="flex flex-col gap-1.5">
            <Label htmlFor="codebase-name">Name</Label>
            <Input id="codebase-name" value={cbName} placeholder={folder.trim() ? repoName(folder.trim()) : "app"} onChange={(e) => setCbName(e.target.value)} />
          </div>
          <div className="flex flex-col gap-1.5">
            <Label htmlFor="codebase-owns">What it owns</Label>
            <Input id="codebase-owns" value={owns} placeholder="The React app: screens and styles." onChange={(e) => setOwns(e.target.value)} />
          </div>
        </Card>
      </div>
    </>
  );
}

export function WorkflowStep({ view, setPending }: StepProps & { view: DraftView }) {
  const [all, setAll] = useState<WorkflowTemplate[] | null>(null);
  const [picked, setPicked] = useState<string | null>(view.draft.template);
  useEffect(() => {
    void engine.workflowTemplates().then(setAll, () => setAll([]));
  }, []);
  useEffect(() => {
    setPending(picked ? [{ type: "choose_draft_template", template: picked }] : []);
    return () => setPending([]);
  }, [picked, setPending]);
  return (
    <>
      <Heading title="How does work go through the Factory?">
        Start from a Template. It runs no agent and costs nothing, and you read every phase and command before anything is written.
      </Heading>
      {view.draft.bundle && view.import && (
        <section aria-label="The imported Bundle" className="flex flex-col gap-2">
          <p className="text-sm text-muted-foreground">
            This Workflow came with the Bundle you imported, and it is what Create writes. Choosing a Template below replaces it.
          </p>
          <BundleContents view={view.import} />
        </section>
      )}
      <RadioGroup value={picked ?? ""} onValueChange={setPicked} aria-label="Template" className="gap-3">
        {(all ?? []).map((t) => (
          <Label key={t.id} htmlFor={`template-${t.id}`} className={cn("cursor-pointer rounded-lg border bg-card p-4 font-normal shadow-card", picked === t.id && "border-primary")}>
            <span className="flex items-start gap-3">
              <RadioGroupItem value={t.id} id={`template-${t.id}`} />
              <span className="flex min-w-0 flex-1 flex-col gap-2">
                <span className="text-sm font-medium">{t.name}</span>
                <span className="text-sm text-muted-foreground">{t.summary}</span>
                <span className="flex flex-wrap gap-1.5">
                  {t.phases.map((p) => (
                    <Badge key={p.name} variant="outline" className="font-normal">{p.name}</Badge>
                  ))}
                </span>
              </span>
            </span>
          </Label>
        ))}
      </RadioGroup>
      <Later icon={<Pencil aria-hidden />} title="Say how you work in your own words" tag="Next">
        An agent reads every Codebase and drafts the Workflow for you.
      </Later>
    </>
  );
}

export function SourceStep({ view, setPending }: StepProps & { view: DraftView }) {
  const [picked, setPicked] = useState(view.draft.source ? "none" : "");
  useEffect(() => {
    setPending(picked === "none" ? [{ type: "choose_draft_source", source: { kind: "none" } }] : []);
    return () => setPending([]);
  }, [picked, setPending]);
  return (
    <>
      <Heading title="Where does work come from?">A Source turns what lives elsewhere into Cards. You can add one later in Settings.</Heading>
      <div className="grid gap-3">
        <RadioGroup value={picked} onValueChange={setPicked} aria-label="Source">
          <Label htmlFor="source-none" className={cn("cursor-pointer rounded-lg border bg-card p-4 font-normal shadow-card", picked === "none" && "border-primary")}>
            <span className="flex items-start gap-3">
              <RadioGroupItem value="none" id="source-none" />
              <span className="flex flex-col gap-0.5">
                <span className="text-sm font-medium">None</span>
                <span className="text-sm text-muted-foreground">You type the work in on the board. No account needed.</span>
              </span>
            </span>
          </Label>
        </RadioGroup>
        <Later icon={<GitPullRequest aria-hidden />} title="GitHub issues" tag="Next">
          Issues from each Codebase&apos;s repo become Cards.
        </Later>
        <Later icon={<ListChecks aria-hidden />} title="dpaperwork" tag="Next">
          Tasks from a dpaperwork Project become Cards.
        </Later>
        <Later icon={<Inbox aria-hidden />} title="Jira, Linear and GitHub Projects" tag="Coming later">
          Not available yet.
        </Later>
      </div>
    </>
  );
}

export function ReviewStep({ view, setPending }: StepProps & { view: DraftView }) {
  useEffect(() => setPending([]), [setPending]);
  const way = view.way;
  const commands = way?.commands.reduce((n, p) => n + p.commands.length, 0) ?? 0;
  const files = view.files.map((f) => ({ path: `${f.folder}/${f.path}`, text: f.text, before: f.before }));
  return (
    <>
      <Heading title="Read it, then create it">
        These are the files the board read from your draft, in full, and the commands it will run. Creating writes {files.length} {files.length === 1 ? "file" : "files"}
        {commands > 0 ? ` and allows the ${commands === 1 ? "command" : `${commands} commands`} shown in the phases` : ""}. If a file changes on disk before you create, you are asked to read it again.
      </Heading>
      <Problems title="It cannot be created yet. Go back and change it" problems={view.problems} />
      {view.notes.length > 0 && (
        <section aria-label="Notes" className="flex flex-col gap-1 rounded-md border bg-card px-4 py-3 text-sm text-muted-foreground">
          {view.notes.map((n) => (
            <p key={n}>{n}</p>
          ))}
        </section>
      )}
      <section aria-labelledby="review-factory" className="flex flex-col gap-2">
        <h2 id="review-factory" className="font-mono text-xs uppercase tracking-widest text-muted-foreground">Factory</h2>
        <Card className="flex flex-col gap-1 px-4 py-3 text-sm">
          <p className="font-medium">{view.draft.name}</p>
          {view.draft.description && <p className="text-muted-foreground">{view.draft.description}</p>}
          <p className="text-muted-foreground">
            Files in <span className="font-mono text-xs">{view.draft.home?.folder}</span>. Source: none.
          </p>
          <ul className="mt-1 flex flex-col gap-0.5">
            {view.draft.codebases.map((c) => (
              <li key={c.name}>
                <span className="font-medium">{c.name}</span> <span className="font-mono text-xs text-muted-foreground">{c.folder}</span>
                {c.owns && <span className="text-muted-foreground"> owns {c.owns}</span>}
              </li>
            ))}
          </ul>
        </Card>
      </section>
      {way && <WaySummary way={way} picked={null} />}
      <section aria-labelledby="review-files" className="flex flex-col gap-2">
        <h2 id="review-files" className="font-mono text-xs uppercase tracking-widest text-muted-foreground">Files to write ({files.length})</h2>
        <Files files={files} />
      </section>
    </>
  );
}
