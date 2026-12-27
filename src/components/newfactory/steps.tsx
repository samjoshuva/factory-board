import { useEffect, useState, type ReactNode } from "react";
import { FolderOpen, Loader2, Sparkles } from "lucide-react";
import { Badge } from "@/components/ui/badge";
import { Button } from "@/components/ui/button";
import { Card } from "@/components/ui/card";
import { Input } from "@/components/ui/input";
import { Label } from "@/components/ui/label";
import { RadioGroup, RadioGroupItem } from "@/components/ui/radio-group";
import { Textarea } from "@/components/ui/textarea";
import { LinkHomeCard } from "@/components/newfactory/LinkHome";
import { usePickFolder } from "@/components/PickFolder";
import { Fold } from "@/components/newfactory/Fold";
import { BlueprintWords, wordsTyped } from "@/components/newfactory/BlueprintWords";
import { Files } from "@/components/SetupSteps";
import { Problems, WaySummary } from "@/components/WaySummary";
import { CodebasesEditor, codebaseName } from "@/components/newfactory/CodebasesEditor";
import { HomePicker } from "@/components/newfactory/HomePicker";
import { engine, factories, type DraftCodebase, type DraftHome, type DraftView, type FactoryCommand, type BlueprintTemplate } from "@/lib/engine";
import { message } from "@/lib/message";
import { BundleContents, BundleStart } from "@/components/newfactory/BundleImport";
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

/** The first screen: choose a folder. Everything else a person may start from waits behind one press. */
export function StartStep({ act, busy, found }: Pick<StepProps, "act" | "busy"> & { found?: ReactNode }) {
  const { pick, dialog } = usePickFolder();
  const fromFolder = async () => {
    const folder = await pick();
    if (folder) await act({ type: "start_draft", start: { type: "folder", folder } });
  };
  return (
    <>
      <Heading title="Choose your project folder">
        Factory looks at the folder and fills in the rest. You check it in a few short steps, and nothing is written until the last one.
      </Heading>
      <div>
        <Button size="lg" autoFocus disabled={busy} onClick={() => void fromFolder()}>
          {busy ? <Loader2 className="animate-spin motion-reduce:animate-none" aria-hidden /> : <FolderOpen aria-hidden />}
          Choose folder
        </Button>
      </div>
      {found}
      <Fold label="Other ways to start">
        <div className="divide-y rounded-lg border bg-card">
          <div className="flex flex-wrap items-center gap-3 p-4">
            <Sparkles aria-hidden className="size-4 self-start text-muted-foreground" />
            <div className="min-w-[14rem] flex-1">
              <p className="text-sm font-medium">Several folders, or a GitHub repo</p>
              <p className="text-sm text-muted-foreground">Fill it in yourself. A repo that is not on this computer yet can be cloned.</p>
            </div>
            <Button variant="outline" disabled={busy} onClick={() => void act({ type: "start_draft", start: { type: "scratch" } })}>
              Start
            </Button>
          </div>
          <LinkHomeCard busy={busy} act={act} />
          <BundleStart busy={busy} act={act} started={false} />
        </div>
      </Fold>
      {dialog}
    </>
  );
}

/** A folder, typed or chosen. The pick fills the box; the box is what is kept. */
export function FolderField({ id, value, onChange, label }: { id: string; value: string; onChange: (folder: string) => void; label: string }) {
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

/** Where a home is, in a few words. */
function homeWords(home: DraftHome): string {
  if (home.type === "local") return home.folder;
  return home.type === "existing_repo" ? home.repo : "a new GitHub repo";
}

/** What the Factory is called, what it builds in, and where its own files go: in the first folder unless told otherwise. */
export function ProjectStep({ view, setPending, act }: StepProps & { view: DraftView }) {
  const [name, setName] = useState(view.draft.name);
  const [description, setDescription] = useState(view.draft.description);
  const [list, setList] = useState<DraftCodebase[]>(view.draft.codebases);
  const [drafting, setDrafting] = useState<string[]>(view.draft.drafting_owns);
  const [failures, setFailures] = useState<Record<string, string>>({});
  const named = list.map((c) => ({ ...c, name: codebaseName(c) }));
  const home = view.draft.home;
  const [choosingHome, setChoosingHome] = useState(false);
  const [homeCommands, setHomeCommands] = useState<FactoryCommand[]>([]);
  // The home follows the first folder until the person puts it somewhere else.
  const first = list[0]?.folder.trim() ?? "";
  const follows = !home || (home.type === "local" && home.folder === view.draft.codebases[0]?.folder);
  const wanted: DraftHome | null = follows ? (first ? { type: "local", folder: first } : null) : home;
  const setHome: FactoryCommand[] = choosingHome ? homeCommands : follows && wanted && home?.folder !== first ? [{ type: "set_draft_home", home: wanted }] : [];
  const ready = name.trim() && named.length > 0 && named.every((c) => c.folder.trim()) && (!choosingHome || homeCommands.length > 0);
  useEffect(() => {
    setPending(ready ? [...setHome, { type: "set_draft_factory", name, description }, { type: "set_draft_codebases", codebases: named }] : []);
    return () => setPending([]);
    // `named` and `setHome` are derived from what is listed.
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [name, description, list, ready, choosingHome, homeCommands, home, setPending]);

  // A sentence the engine drafted fills a box that is still empty, as the engine does.
  useEffect(() => {
    setList((now) =>
      now.map((c) => {
        const drafted = view.draft.codebases.find((x) => x.folder === c.folder && codebaseName(x) === codebaseName(c));
        return drafted?.owns && !c.owns.trim() ? { ...c, owns: drafted.owns } : c;
      }),
    );
  }, [view.draft.codebases]);

  /** The first folder added names a Factory that has no name yet. */
  const relist = (next: DraftCodebase[]) => {
    if (!name.trim() && list.length === 0 && next[0]) setName(`${codebaseName(next[0])} factory`);
    setList(next);
  };

  /** Keep the list as it is (the engine drafts from what it holds), then have the sentences drafted. */
  const draft = async (names: string[]) => {
    const wanted = names.length ? names : named.filter((c) => !c.owns.trim()).map((c) => c.name);
    setFailures({});
    setDrafting(wanted);
    try {
      if (!(await act(...setHome, { type: "set_draft_codebases", codebases: named }))) return;
      const events = await factories.draftOwns(names.length ? names : []);
      const failed = Object.fromEntries(events.flatMap((e) => (e.type === "owns_drafted" ? (e as { failed: [string, string][] }).failed : [])));
      setFailures(failed);
      await act();
    } catch (e) {
      setFailures(Object.fromEntries(wanted.map((n) => [n, message(e)])));
    } finally {
      setDrafting([]);
    }
  };
  return (
    <>
      <Heading title="Your project">
        A Factory is one board for one scope of work. It builds in the folders below, with Git or without.
      </Heading>
      <div className="flex flex-col gap-4">
        <div className="flex flex-col gap-1.5">
          <Label htmlFor="factory-name">Name</Label>
          <Input id="factory-name" autoFocus value={name} placeholder="Issue tracker factory" onChange={(e) => setName(e.target.value)} />
        </div>
        <CodebasesEditor codebases={list} onChange={relist} drafting={drafting} failures={failures} onDraft={(n) => void draft(n)} />
        <Fold label="More options" open={!!view.draft.description} onOpen={(open) => !open && setChoosingHome(false)}>
          <div className="flex flex-col gap-4">
            <div className="flex flex-col gap-1.5">
              <Label htmlFor="factory-description">Description</Label>
              <Textarea id="factory-description" rows={2} value={description} placeholder="What this Factory is for, for someone reading its files." onChange={(e) => setDescription(e.target.value)} />
            </div>
            <section aria-label="Where the Factory's files live" className="flex flex-col gap-3">
              <div className="flex flex-wrap items-center gap-2 text-sm">
                <p className="min-w-0 flex-1 basis-64 text-muted-foreground">
                  The Factory&apos;s own files go in a <span className="font-mono text-xs">.factory</span> folder in{" "}
                  {wanted ? <span className="break-all font-mono text-xs text-foreground">{homeWords(wanted)}</span> : "the first folder you add"}.
                </p>
                <Button size="sm" variant="outline" aria-expanded={choosingHome} onClick={() => setChoosingHome(!choosingHome)}>
                  {choosingHome ? "Leave it there" : "Put them elsewhere"}
                </Button>
              </div>
              {choosingHome && <HomePicker view={view} setPending={setHomeCommands} />}
            </section>
          </div>
        </Fold>
      </div>
    </>
  );
}

export function BlueprintStep({ view, setPending, busy, act }: StepProps & { view: DraftView }) {
  const [all, setAll] = useState<BlueprintTemplate[] | null>(null);
  const [picked, setPicked] = useState<string | null>(view.draft.template);
  useEffect(() => {
    void engine.blueprintTemplates().then(setAll, () => setAll([]));
  }, []);
  // Words that drafted the Blueprint replace the Template that was picked, and the other way round.
  useEffect(() => {
    if (!view.draft.template && view.setup) setPicked(null);
  }, [view.draft.template, view.setup]);
  useEffect(() => {
    setPending(picked ? [{ type: "choose_draft_template", template: picked }] : []);
    return () => setPending([]);
  }, [picked, setPending]);
  return (
    <>
      <Heading title="How does work go through the Factory?">
        These are the steps each piece of work takes. You can change them at any time on the Blueprint page.
      </Heading>
      {view.draft.bundle && view.import && (
        <section aria-label="The imported Bundle" className="flex flex-col gap-2">
          <p className="text-sm text-muted-foreground">
            This Blueprint came with the Bundle you imported, and it is what Create writes. Choosing a Template below replaces it.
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
                  {t.steps.map(({ step }) => (
                    <Badge key={step.name} variant="outline" className="font-normal">{step.name}</Badge>
                  ))}
                </span>
              </span>
            </span>
          </Label>
        ))}
      </RadioGroup>
      <Fold label="Say how you work in your own words instead" open={!!view.setup || wordsTyped()}>
        <BlueprintWords view={view} busy={busy} act={act} />
      </Fold>
    </>
  );
}

export { SourceStep } from "@/components/newfactory/SourceStep";

function sourceName(s: DraftView["draft"]["source"]): string {
  if (!s) return "none";
  return s.kind === "github" ? "GitHub issues" : s.kind === "dpaperwork" ? `dpaperwork (${s.project_name})` : "none";
}

export function ReviewStep({ view, setPending }: StepProps & { view: DraftView }) {
  useEffect(() => setPending([]), [setPending]);
  const way = view.way;
  const commands = way?.commands.reduce((n, p) => n + p.commands.length, 0) ?? 0;
  const files = view.files.map((f) => ({ path: `${f.folder}/${f.path}`, text: f.text, before: f.before }));
  return (
    <>
      <Heading title="Read it, then create it">
        Creating writes {files.length} {files.length === 1 ? "file" : "files"}
        {commands > 0 ? ` and allows the ${commands === 1 ? "command" : `${commands} commands`} shown in the steps` : ""}. Everything is shown here in full.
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
            Files in <span className="font-mono text-xs">{view.draft.home?.folder}</span>. Source: {sourceName(view.draft.source)}.
          </p>
          {view.home_effect && <p className="text-muted-foreground">{view.home_effect}</p>}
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
