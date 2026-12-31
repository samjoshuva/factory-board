import { createContext, useCallback, useContext, useEffect, useRef, useState } from "react";
import { ArrowDown, ArrowUp, FileDiff, Plus, Search, Trash2, TriangleAlert, Undo2 } from "lucide-react";
import { toast } from "sonner";
import {
  AlertDialog,
  AlertDialogCancel,
  AlertDialogContent,
  AlertDialogDescription,
  AlertDialogFooter,
  AlertDialogHeader,
  AlertDialogTitle,
} from "@/components/ui/alert-dialog";
import { Badge } from "@/components/ui/badge";
import { Button } from "@/components/ui/button";
import { IconButton } from "@/components/ui/icon-button";
import { Input } from "@/components/ui/input";
import { Label } from "@/components/ui/label";
import { RadioGroup, RadioGroupItem } from "@/components/ui/radio-group";
import { SegmentedControl } from "@/components/ui/segmented";
import { Select, SelectContent, SelectItem, SelectTrigger, SelectValue } from "@/components/ui/select";
import { Sheet, SheetContent, SheetDescription, SheetFooter, SheetHeader, SheetTitle } from "@/components/ui/sheet";
import { Skeleton } from "@/components/ui/skeleton";
import { Switch } from "@/components/ui/switch";
import { Textarea } from "@/components/ui/textarea";
import { EffortPicker, ModelPicker } from "@/components/AgentPickers";
import { ErrorState } from "@/components/card-bits";
import { engine, orchestrator, type AgentChoice, type ConfigChange, type ConfigCheck, type ConfigOutline, type ConfigValue, type Effort, type MergeMethod } from "@/lib/engine";
import { DiffLines } from "@/components/DiffLines";
import { lineDiff } from "@/lib/lineDiff";
import { cn } from "@/lib/utils";
import { repoForRun, repoName, useRepoFolder } from "@/lib/repoFolder";
import { openSettings } from "@/lib/route";

const message = (e: unknown) => (e instanceof Error ? e.message : String(e));

/** Unsaved text per repo, so leaving the page and coming back loses nothing. */
const drafts = new Map<string, { text: string; saved: string | null }>();

const SECTIONS = [
  { id: "checks", title: "Checks" },
  { id: "limits", title: "Limits" },
  { id: "sandbox", title: "Where work runs" },
  { id: "agent", title: "Agent and model" },
  { id: "repo", title: "Repository" },
  { id: "worktree", title: "Worktree commands" },
  { id: "review", title: "Reviewer" },
  { id: "gates", title: "Gates" },
  { id: "autopilot", title: "Orchestrator" },
  { id: "instructions", title: "Rules files" },
  { id: "proof", title: "Proof" },
] as const;
type SectionId = (typeof SECTIONS)[number]["id"];
/** What a person usually changes. The rest waits behind "More settings". */

/** A section another page asked for, shown once the file has loaded. */
let wanted: SectionId | null = null;

export function openProjectFileAt(section: SectionId) {
  wanted = section;
  openSettings("file");
}

type Apply = (section: string, key: string, value: ConfigValue | null) => void;

/** What a box shows: the person's typing while they are in it, the file's value otherwise. */
function useDraft(value: string) {
  const [draft, setDraft] = useState(value);
  const editing = useRef(false);
  useEffect(() => {
    if (!editing.current) setDraft(value);
  }, [value]);
  return {
    draft,
    setDraft,
    focus: () => {
      editing.current = true;
    },
    blur: () => {
      editing.current = false;
    },
  };
}

interface SettingsContext {
  apply: Apply;
  /** The file as saved, to show what changed; null when there is no file yet. */
  saved: ConfigOutline | null;
  current: ConfigOutline;
  query: string;
}
const SettingsCtx = createContext<SettingsContext | null>(null);

const at = (values: object | null | undefined, path: string): unknown =>
  path.split(".").reduce<unknown>((v, k) => (v && typeof v === "object" ? (v as Record<string, unknown>)[k] : undefined), values);

/** Whether a setting differs from the saved file, and how to put it back. */
function useChange(path: string) {
  const ctx = useContext(SettingsCtx)!;
  const before = ctx.saved?.values ? at(ctx.saved.values, path) : undefined;
  const changed = !!ctx.saved?.values && JSON.stringify(before) !== JSON.stringify(at(ctx.current.values, path));
  const revert = () => {
    const [section, ...rest] = path.split(".");
    ctx.apply(section, rest.join("."), ctx.saved!.set.includes(path) || path === "checks" ? (before as ConfigValue) : null);
  };
  return { changed, revert };
}

function ChangeMark({ path, label }: { path: string; label: string }) {
  const { changed, revert } = useChange(path);
  if (!changed) return null;
  return (
    <span className="flex items-center gap-1">
      <span className="text-xs text-status-info-fg">Changed</span>
      <Button variant="ghost" size="sm" className="h-6 px-1.5 text-xs" onClick={revert}>
        <Undo2 aria-hidden /> Revert<span className="sr-only"> {label}</span>
      </Button>
    </span>
  );
}

/** One setting: its name, the key it writes, what it does, then the control. */
function Setting({ id, label, name, help, error, children }: { id: string; label: string; name: string; help: string; error?: string; children: React.ReactNode }) {
  const { query } = useContext(SettingsCtx)!;
  const q = query.trim().toLowerCase();
  if (q && !`${label} ${name} ${help}`.toLowerCase().includes(q)) return null;
  return (
    <div data-setting className="flex flex-col gap-1.5">
      <div className="flex flex-wrap items-center justify-between gap-x-3">
        <Label htmlFor={id}>{label}</Label>
        <span className="flex items-center gap-3">
          <ChangeMark path={name} label={label} />
          <code className="font-mono text-xs text-muted-foreground">{name}</code>
        </span>
      </div>
      <p id={`${id}-help`} className="max-w-[65ch] text-sm text-muted-foreground">{help}</p>
      {children}
      {error && <p role="alert" className="text-sm text-status-danger-fg">{error}</p>}
    </div>
  );
}

interface TextSettingProps {
  id: string;
  label: string;
  help: string;
  value: string;
  placeholder?: string;
  onCommit: (v: string) => void;
}

function TextSetting({ id, label, help, value, placeholder, onCommit }: TextSettingProps) {
  const d = useDraft(value);
  return (
    <Setting id={id} label={label} name={id} help={help}>
      <Input
        id={id}
        aria-describedby={`${id}-help`}
        className="max-w-sm font-mono"
        spellCheck={false}
        autoCapitalize="off"
        autoCorrect="off"
        value={d.draft}
        placeholder={placeholder}
        onFocus={d.focus}
        onBlur={d.blur}
        onChange={(e) => {
          d.setDraft(e.target.value);
          onCommit(e.target.value);
        }}
      />
    </Setting>
  );
}

/** A number. Only a number reaches the file; anything else is said under the box. */
function NumberSetting({ id, label, help, value, placeholder, whole, onCommit }: Omit<TextSettingProps, "onCommit"> & { whole?: boolean; onCommit: (v: number | null) => void }) {
  const d = useDraft(value);
  const valid = (t: string) => t.trim() === "" || (whole ? /^\d+$/ : /^\d+(\.\d+)?$/).test(t.trim());
  return (
    <Setting id={id} label={label} name={id} help={help} error={valid(d.draft) ? undefined : `Enter ${whole ? "a whole number" : "an amount such as 5 or 2.50"}. The file keeps the last number.`}>
      <Input
        id={id}
        aria-describedby={`${id}-help`}
        aria-invalid={!valid(d.draft)}
        className="max-w-40 font-mono tabular-nums"
        inputMode={whole ? "numeric" : "decimal"}
        value={d.draft}
        placeholder={placeholder}
        onFocus={d.focus}
        onBlur={d.blur}
        onChange={(e) => {
          const next = e.target.value;
          d.setDraft(next);
          if (valid(next)) onCommit(next.trim() === "" ? null : Number(next));
        }}
      />
    </Setting>
  );
}

/** A list written one entry per line. */
function ListSetting({ id, label, help, value, placeholder, onCommit }: Omit<TextSettingProps, "value" | "onCommit"> & { value: string[]; onCommit: (v: string[]) => void }) {
  const d = useDraft(value.join("\n"));
  return (
    <Setting id={id} label={label} name={id} help={`${help} One per line.`}>
      <Textarea
        id={id}
        aria-describedby={`${id}-help`}
        className="min-h-0 resize-y font-mono md:text-xs md:leading-relaxed"
        rows={Math.max(2, d.draft.split("\n").length)}
        spellCheck={false}
        autoCapitalize="off"
        autoCorrect="off"
        value={d.draft}
        placeholder={placeholder}
        onFocus={d.focus}
        onBlur={d.blur}
        onChange={(e) => {
          d.setDraft(e.target.value);
          onCommit(e.target.value.split("\n").map((l) => l.trim()).filter(Boolean));
        }}
      />
    </Setting>
  );
}

function SwitchSetting({ id, label, help, checked, onChange }: { id: string; label: string; help: string; checked: boolean; onChange: (v: boolean) => void }) {
  return (
    <Setting id={id} label={label} name={id} help={help}>
      <div className="flex items-center gap-2">
        <Switch id={id} aria-describedby={`${id}-help`} checked={checked} onCheckedChange={onChange} />
        <span className="text-sm">{checked ? "On" : "Off"}</span>
      </div>
    </Setting>
  );
}

/** Which model the Workers run on and how hard they think. The lists come from the agent itself. */
function AgentModelSettings({ model, effort, onModel, onEffort }: { model: string; effort: Effort | null; onModel: (v: string) => void; onEffort: (v: Effort | null) => void }) {
  const [agent, setAgent] = useState<AgentChoice>();
  const d = useDraft(model);
  useEffect(() => {
    let live = true;
    // Without the list a name can still be typed.
    orchestrator.agents().then((all) => live && setAgent(all.find((a) => a.id === "claude")), () => {});
    return () => {
      live = false;
    };
  }, []);
  return (
    <>
      <Setting id="agent.model" label="Model" name="agent.model" help="What builds, plans and checks your cards. Default uses Claude Code's own default. The Orchestrator has its own, in its settings.">
        <div className="max-w-sm">
          <ModelPicker id="agent.model" agent={agent} value={model} onChange={onModel}>
            <Input
              aria-label="Model name"
              className="font-mono"
              spellCheck={false}
              autoCapitalize="off"
              autoCorrect="off"
              placeholder="The name as Claude Code spells it"
              value={d.draft}
              onFocus={d.focus}
              onBlur={d.blur}
              onChange={(e) => {
                d.setDraft(e.target.value);
                onModel(e.target.value);
              }}
            />
          </ModelPicker>
        </div>
      </Setting>
      <Setting id="agent.effort" label="Effort" name="agent.effort" help="How hard the agent thinks before it acts. Higher is slower and uses more of your limit.">
        <div className="max-w-sm">
          <EffortPicker id="agent.effort" agent={agent} value={effort} onChange={onEffort} />
        </div>
      </Setting>
    </>
  );
}

/** Sandboxes that are shown but cannot be chosen yet. */
const COMING = ["E2B", "Daytona"];

/** This computer, or a sandbox for the agent. */
function WhereWorkRuns({ value, onChange }: { value: "docker" | null; onChange: (place: "docker" | null) => void }) {
  const choice = (id: string, title: string, text: string) => (
    <div className="flex items-start gap-3">
      <RadioGroupItem value={id} id={`where-${id}`} />
      <Label htmlFor={`where-${id}`} className="flex max-w-[65ch] flex-col gap-0.5 font-normal">
        <span className="font-medium">{title}</span>
        <span className="text-sm text-muted-foreground">{text}</span>
      </Label>
    </div>
  );
  return (
    <Setting id="sandbox.agent" label="Run work" name="sandbox.agent" help="A sandbox keeps what an agent does away from the rest of your files. Docker, E2B and Daytona are sandboxes.">
      <RadioGroup id="sandbox.agent" value={value ?? "machine"} onValueChange={(v) => onChange(v === "docker" ? "docker" : null)} aria-label="Where work runs" className="gap-3 pt-1">
        {choice("machine", "On this computer (default)", "Nothing to set up. Agents and your project's commands run with your own access, so code an agent wrote can read what you can when it is tested.")}
        {choice("docker", "In a Docker sandbox", "The agent writes in a small virtual machine with its own copy of the project. Your checks still run on this computer, limited to the card's folder. Needs a Git project, Docker Sandboxes (sbx) and sandbox-runtime (srt).")}
        {COMING.map((name) => (
          <div key={name} className="flex items-center gap-3 opacity-60" aria-disabled>
            <RadioGroupItem value={name} id={`where-${name}`} disabled />
            <Label htmlFor={`where-${name}`} className="flex items-center gap-2 font-medium">
              {name}
              <Badge variant="outline" className="font-normal text-muted-foreground">Coming soon</Badge>
            </Label>
          </div>
        ))}
      </RadioGroup>
    </Setting>
  );
}

/** The named done-checks, in the order they run. */
function ChecksEditor({ checks, onChange }: { checks: ConfigCheck[]; onChange: (c: ConfigCheck[]) => void }) {
  const [rows, setRows] = useState(checks);
  const inside = useRef(false);
  useEffect(() => {
    if (!inside.current) setRows(checks);
  }, [checks]);

  const commit = (next: ConfigCheck[]) => {
    setRows(next);
    onChange(next);
  };
  const set = (i: number, patch: Partial<ConfigCheck>) => commit(rows.map((r, n) => (n === i ? { ...r, ...patch } : r)));
  const swap = (a: number, b: number) => {
    const next = [...rows];
    [next[a], next[b]] = [next[b], next[a]];
    commit(next);
  };

  return (
    <div
      className="flex flex-col gap-2"
      onFocus={() => {
        inside.current = true;
      }}
      onBlur={(e) => {
        if (!e.currentTarget.contains(e.relatedTarget)) inside.current = false;
      }}
    >
      {rows.length === 0 && <p className="rounded-md border border-dashed px-3 py-3 text-sm text-muted-foreground">No checks yet. Without one, nothing verifies a card&apos;s work.</p>}
      <ol className="flex flex-col gap-2">
        {rows.map((row, i) => (
          <li key={i} className="flex flex-wrap items-center gap-2">
            <span className="w-4 shrink-0 text-right font-mono text-xs tabular-nums text-muted-foreground">{i + 1}</span>
            <Input aria-label={`Name of check ${i + 1}`} placeholder="Name" className="w-32" value={row.name} onChange={(e) => set(i, { name: e.target.value })} />
            <Input
              aria-label={`Command of check ${i + 1}`}
              placeholder="Command, for example pnpm test"
              className="min-w-40 flex-1 font-mono"
              spellCheck={false}
              autoCapitalize="off"
              autoCorrect="off"
              value={row.command}
              onChange={(e) => set(i, { command: e.target.value })}
            />
            <div className="flex">
              <IconButton dense label={`Run ${row.name || `check ${i + 1}`} earlier`} disabled={i === 0} onClick={() => swap(i, i - 1)}>
                <ArrowUp />
              </IconButton>
              <IconButton dense label={`Run ${row.name || `check ${i + 1}`} later`} disabled={i === rows.length - 1} onClick={() => swap(i, i + 1)}>
                <ArrowDown />
              </IconButton>
              <IconButton dense label={`Remove ${row.name || `check ${i + 1}`}`} onClick={() => commit(rows.filter((_, n) => n !== i))}>
                <Trash2 />
              </IconButton>
            </div>
          </li>
        ))}
      </ol>
      <Button variant="outline" size="sm" className="w-fit" onClick={() => commit([...rows, { name: "", command: "" }])}>
        <Plus aria-hidden /> Add check
      </Button>
    </div>
  );
}

function Section({ id, title, intro, problems, children }: { id: SectionId; title: string; intro: string; problems: string[]; children?: React.ReactNode }) {
  const { query } = useContext(SettingsCtx)!;
  const searching = query.trim() !== "";
  return (
    <section id={`settings-${id}`} aria-labelledby={`settings-${id}-title`} tabIndex={-1} className={cn("flex scroll-mt-4 flex-col gap-5 border-t pt-8 focus:outline-none", searching && "[&:not(:has([data-setting]))]:hidden")}>
      <div className="flex flex-col gap-1">
        <h3 id={`settings-${id}-title`} className="text-base font-semibold">{title}</h3>
        <p className="max-w-[65ch] text-sm text-muted-foreground">{intro}</p>
      </div>
      {problems.length > 0 && <Problems problems={problems} />}
      {children}
    </section>
  );
}

function Problems({ problems }: { problems: string[] }) {
  return (
    <div role="alert" className="flex gap-2 rounded-md border border-status-danger-border bg-status-danger-muted px-3 py-2 text-sm text-status-danger-fg">
      <TriangleAlert className="mt-0.5 size-4 shrink-0" aria-hidden />
      <div className="min-w-0">
        {problems.map((p) => (
          <p key={p}>{p}</p>
        ))}
      </div>
    </div>
  );
}

function Fields({ outline, apply, openText }: { outline: ConfigOutline & { values: NonNullable<ConfigOutline["values"]> }; apply: Apply; openText: () => void }) {
  const v = outline.values;
  const isSet = (key: string) => outline.set.includes(key);
  const number = (key: string, n: number | null) => (isSet(key) && n !== null ? String(n) : "");
  const of = (id: SectionId) => outline.problems.filter((p) => p.section === id).map((p) => p.message);
  const optional = (section: string, key: string) => (text: string) => apply(section, key, text.trim() === "" ? null : text);
  const list = (section: string, key: string) => (items: string[]) => apply(section, key, items);
  const branches = [...new Set([v.repo.base_branch, ...Object.keys(v.repo.merge_method)])].filter(Boolean);
  const intro = (id: SectionId, title: string, text: string) => ({ id, title, intro: text, problems: of(id) });
  const title = (id: SectionId) => SECTIONS.find((s) => s.id === id)!.title;
  const section = (id: SectionId, text: string) => intro(id, title(id), text);

  return (
    <>
      <Section {...section("checks", "A card's work counts as done only when these commands pass. They run from top to bottom.")}>
        <Setting id="checks" label="Commands" name="checks" help="Each check needs a name and a command. Use the arrows to change the order.">
          <ChecksEditor checks={v.checks} onChange={(c) => apply("checks", "", c)} />
        </Setting>
      </Section>

      <Section {...section("limits", "Ceilings that stop a run before it costs more than you meant. An empty box uses the default shown.")}>
        <NumberSetting id="limits.concurrency" label="Cards at once" help="How many cards can run at the same time. At least 1." whole value={number("limits.concurrency", v.limits.concurrency)} placeholder="1" onCommit={(n) => apply("limits", "concurrency", n)} />
        <NumberSetting id="limits.retries" label="Retries" help="How often a failing check sends a card back to be fixed before it stops and needs you." whole value={number("limits.retries", v.limits.retries)} placeholder="2" onCommit={(n) => apply("limits", "retries", n)} />
        <NumberSetting id="limits.command_minutes" label="Command time limit (minutes)" help="A setup, check or proof command that runs longer is stopped, and the card needs you." whole value={number("limits.command_minutes", v.limits.command_minutes)} placeholder="30" onCommit={(n) => apply("limits", "command_minutes", n)} />
        <NumberSetting id="limits.cost_usd_per_card" label="Cost per card (US dollars)" help="A run stops when a card has cost this much." value={number("limits.cost_usd_per_card", v.limits.cost_usd_per_card)} placeholder="No cap" onCommit={(n) => apply("limits", "cost_usd_per_card", n)} />
        <NumberSetting id="limits.max_turns_per_card" label="Agent turns per card" help="A run stops when the agent has taken this many turns." whole value={number("limits.max_turns_per_card", v.limits.max_turns_per_card)} placeholder="200" onCommit={(n) => apply("limits", "max_turns_per_card", n)} />
      </Section>

      <Section {...section("sandbox", "Agents work directly on this computer unless you choose a sandbox.")}>
        <WhereWorkRuns value={v.sandbox.agent} onChange={(place) => apply("sandbox", "agent", place)} />
      </Section>

      <Section {...section("agent", "Claude Code does the work. These settings say how it starts and what it may see.")}>
        <AgentModelSettings model={v.agent.model ?? ""} effort={v.agent.effort} onModel={optional("agent", "model")} onEffort={(e) => apply("agent", "effort", e)} />
        <ListSetting id="agent.allowed_env" label="Environment variables" help="Names of the variables the agent and your commands may see. Names only, never values." value={v.agent.allowed_env} placeholder="For example: PATH" onCommit={list("agent", "allowed_env")} />
        <SwitchSetting id="agent.api_key_switch" label="Use an API key" help="Run with an API key from your environment instead of your local Claude login. The key itself is never written in this file." checked={v.agent.api_key_switch} onChange={(on) => apply("agent", "api_key_switch", on)} />
      </Section>

      <Section {...section("repo", "Where finished work goes.")}>
        <TextSetting id="repo.base_branch" label="Base branch" help="The branch each card starts from and its pull request merges into." value={v.repo.base_branch} placeholder="main" onCommit={(t) => apply("repo", "base_branch", t)} />
        {branches.map((branch) => (
          <Setting key={branch} id={`merge-${branch}`} label={`Merge method into ${branch}`} name="repo.merge_method" help="How a pull request into this branch is merged. Squash unless you choose otherwise.">
            <Select value={v.repo.merge_method[branch] ?? "squash"} onValueChange={(m) => apply("repo", "merge_method", { ...v.repo.merge_method, [branch]: m as MergeMethod })}>
              <SelectTrigger id={`merge-${branch}`} className="max-w-40">
                <SelectValue />
              </SelectTrigger>
              <SelectContent>
                <SelectItem value="squash">Squash</SelectItem>
                <SelectItem value="merge">Merge commit</SelectItem>
                <SelectItem value="rebase">Rebase</SelectItem>
              </SelectContent>
            </Select>
          </Setting>
        ))}
      </Section>

      <Section {...section("worktree", "Each card is built in its own copy of the repo. Prepare it here, and clean up after it.")}>
        <ListSetting id="worktree.setup" label="Setup" help="Commands run in a new copy before work starts. Write {db} for the card's private database name." value={v.worktree.setup} placeholder="For example: pnpm install" onCommit={list("worktree", "setup")} />
        <ListSetting id="worktree.teardown" label="Teardown" help="Commands run when the copy is removed." value={v.worktree.teardown} placeholder="For example: dropdb --if-exists {db}" onCommit={list("worktree", "teardown")} />
      </Section>

      <Section {...section("review", "What the reviewer gets besides the diff.")}>
        <TextSetting id="review.e2e" label="End-to-end suite" help="The command that runs your end-to-end suite. The board runs it before the reviewer starts; leave empty to skip it." value={v.review.e2e ?? ""} placeholder="pnpm e2e" onCommit={optional("review", "e2e")} />
      </Section>

      <Section {...section("gates", "The board stops and asks you before these go ahead. Changes to the Codebase file and blueprint.toml always ask.")}>
        <ListSetting id="gates.migration_paths" label="Migration files" help="Globs of files that change the database shape." value={v.gates.migration_paths} placeholder="For example: db/migrations/**" onCommit={list("gates", "migration_paths")} />
        <ListSetting id="gates.migration_commands" label="Migration commands" help="Commands that run a migration." value={v.gates.migration_commands} placeholder="For example: pnpm db:migrate" onCommit={list("gates", "migration_commands")} />
        <ListSetting id="gates.auth_paths" label="Sign-in and permission files" help="Globs of files that decide who can do what." value={v.gates.auth_paths} placeholder="For example: src/auth/**" onCommit={list("gates", "auth_paths")} />
        <ListSetting id="gates.outward_allow" label="Hosts allowed without asking" help="The agent asks before reaching any other host." value={v.gates.outward_allow} placeholder="For example: registry.npmjs.org" onCommit={list("gates", "outward_allow")} />
      </Section>

      <Section {...section("autopilot", "How far this project goes without you. Merging stays yours unless you turn on the last setting.")}>
        <SwitchSetting id="autopilot.build_ready_issues" label="Build ready issues as written" help="An issue or Task with the ready label and acceptance criteria is built without you promoting it or approving a plan." checked={v.autopilot.build_ready_issues} onChange={(on) => apply("autopilot", "build_ready_issues", on)} />
        <TextSetting id="autopilot.ready_label" label="Ready label" help="The label that marks an issue or Task ready to build as written. Empty means ready-for-agent." value={v.autopilot.ready_label ?? ""} placeholder="ready-for-agent" onCommit={optional("autopilot", "ready_label")} />
        <SwitchSetting id="autopilot.open_pull_request" label="Open pull requests" help="When the Checks pass, the board sends the card to review and opens a draft pull request." checked={v.autopilot.open_pull_request} onChange={(on) => apply("autopilot", "open_pull_request", on)} />
        <SwitchSetting id="autopilot.merge_when_proved" label="Merge when proved" help="Factory merges by itself when every check, proof and acceptance criterion passed and a reviewer cleared it. Gated paths, the board's rules, CI files, failed checks, comments and requested changes still wait for you. No agent can merge." checked={v.autopilot.merge_when_proved} onChange={(on) => apply("autopilot", "merge_when_proved", on)} />
      </Section>

      <Section {...section("instructions", "Files the agent reads before it works, such as your conventions.")}>
        <ListSetting id="instructions.files" label="Files" help="Paths inside the repo." value={v.instructions.files} placeholder="For example: CLAUDE.md" onCommit={list("instructions", "files")} />
      </Section>

      <Section {...section("proof", "How the board runs this project to prove work. [[services]] are started when they are down, and proof recipes ([proof]) say how to take screenshots and run one test. Both are written as text.")}>
        <p className="font-mono text-xs tabular-nums text-muted-foreground">
          {v.services.length} {v.services.length === 1 ? "service" : "services"} / {v.proof.screenshot.length} screenshot {v.proof.screenshot.length === 1 ? "recipe" : "recipes"} / behaviour {v.proof.behaviour ? "set" : "not set"}
        </p>
        {v.proof.performance != null && <p className="text-sm text-muted-foreground">[proof.performance] is no longer used. You can take it out.</p>}
        <Button variant="outline" size="sm" className="w-fit" onClick={openText}>
          Edit as text
        </Button>
      </Section>
    </>
  );
}

/** The Codebase file as a form with instructions, or as text. Both edit the same file. */
export function ProjectSettingsView() {
  useRepoFolder();
  const folder = repoForRun();
  const [view, setView] = useState<"form" | "text">("form");
  const [text, setText] = useState("");
  /** What is on disk; `null` when the repo has no file yet, `undefined` until loaded. */
  const [saved, setSaved] = useState<string | null | undefined>(undefined);
  const [fileName, setFileName] = useState("project.toml");
  const [ignoredNote, setIgnoredNote] = useState<string | null>(null);
  const [outline, setOutline] = useState<ConfigOutline | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);
  const [confirm, setConfirm] = useState(false);
  const [reviewing, setReviewing] = useState(false);
  const [query, setQuery] = useState("");
  /** The saved file as fields, so a changed setting can be marked. */
  const [savedOutline, setSavedOutline] = useState<ConfigOutline | null>(null);
  const [shown, setShown] = useState(0);
  const body = useRef<HTMLDivElement>(null);
  /** Bumped on a reload, so every box shows the file again. */
  const [version, setVersion] = useState(0);
  const latest = useRef("");
  /** Changes are made one after another, so each starts from the one before. */
  const queue = useRef<Promise<unknown>>(Promise.resolve());

  const show = useCallback((next: string) => {
    latest.current = next;
    setText(next);
  }, []);

  const load = useCallback(
    async (fromDisk: boolean) => {
      setError(null);
      setSaved(undefined);
      setOutline(null);
      if (!folder) return;
      const draft = drafts.get(folder);
      if (draft && !fromDisk) {
        show(draft.text);
        setSaved(draft.saved);
        return;
      }
      try {
        const file = await engine.readConfig(folder);
        drafts.delete(folder);
        show(file.text);
        setSaved(file.on_disk ? file.text : null);
        setFileName(file.path);
        setIgnoredNote(file.ignored);
        setVersion((n) => n + 1);
      } catch (e) {
        setError(message(e));
      }
    },
    [folder, show],
  );
  useEffect(() => {
    void load(false);
  }, [load]);

  const loaded = saved !== undefined;
  const dirty = loaded && saved !== null && text !== saved;

  useEffect(() => {
    if (!loaded) return;
    if (dirty) drafts.set(folder, { text, saved });
    else drafts.delete(folder);
  }, [folder, text, saved, loaded, dirty]);

  useEffect(() => {
    if (!loaded) return;
    let stale = false;
    engine.configOutlineOf(text).then(
      (o) => !stale && setOutline(o),
      (e) => !stale && setError(message(e)),
    );
    return () => {
      stale = true;
    };
  }, [text, loaded]);

  useEffect(() => {
    if (typeof saved !== "string") return setSavedOutline(null);
    let stale = false;
    engine.configOutlineOf(saved).then((o) => !stale && setSavedOutline(o), () => {});
    return () => {
      stale = true;
    };
  }, [saved]);

  const apply: Apply = (section, key, value) => {
    const change: ConfigChange = { section, key, value };
    queue.current = queue.current.then(async () => {
      try {
        show(await engine.editConfigText(latest.current, change));
        setError(null);
      } catch (e) {
        setError(message(e));
      }
    });
  };

  const problems = outline?.problems ?? [];
  const canSave = loaded && !busy && outline !== null && problems.length === 0 && (saved === null || dirty);

  const save = async (): Promise<boolean> => {
    if (!canSave) return false;
    setBusy(true);
    setError(null);
    try {
      await queue.current;
      const next = latest.current;
      await engine.saveConfig(folder, next, saved);
      setSaved(next);
      toast.success("Saved the Codebase file", { description: "It applies from the next agent run." });
      return true;
    } catch (e) {
      setError(message(e));
      return false;
    } finally {
      setBusy(false);
    }
  };

  const jump = (id: SectionId) => {
    const el = document.getElementById(`settings-${id}`);
    el?.scrollIntoView({ block: "start" });
    el?.focus({ preventScroll: true });
  };

  const readable = outline?.values ? { ...outline, values: outline.values } : null;
  const ready = !!readable && view === "form";
  useEffect(() => {
    if (!ready || !wanted) return;
    jump(wanted);
    wanted = null;
  }, [ready]);
  const diff = loaded ? lineDiff(saved ?? "", text) : null;
  const sectionChanged = (id: SectionId) => !!savedOutline?.values && !!readable && JSON.stringify(at(savedOutline.values, id)) !== JSON.stringify(at(readable.values, id));
  const state = !loaded
    ? ""
    : problems.length > 0
      ? "Fix the problems to save"
      : saved === null
        ? "Not written yet"
        : dirty && diff
          ? `${diff.added + diff.removed} ${diff.added + diff.removed === 1 ? "line" : "lines"} changed`
          : "Saved";

  // With a search typed, say so when nothing matches.
  useEffect(() => {
    setShown(body.current?.querySelectorAll("[data-setting]").length ?? 0);
  }, [query, outline, view]);

  return (
    <div
      className="flex min-h-0 flex-1 flex-col"
      onKeyDown={(e) => {
        if ((e.metaKey || e.ctrlKey) && e.key === "s") {
          e.preventDefault();
          void save();
        }
      }}
    >
      <header className="flex flex-wrap items-center gap-x-3 gap-y-2 border-b px-4 py-3 sm:px-6">
        <h2 className="text-xl font-semibold">Codebase file</h2>
        <span className="font-mono text-xs text-muted-foreground">{folder ? `${repoName(folder)}/${fileName}` : ""}</span>
        <span className="flex-1" />
        {folder && (
          <>
            <span role="status" className="text-sm text-muted-foreground">{state}</span>
            <SegmentedControl
              label="View"
              value={view}
              onChange={setView}
              options={[
                { value: "form", label: "Form" },
                { value: "text", label: "Text" },
              ]}
            />
            {(dirty || saved === null) && (
              <Button variant="outline" onClick={() => setReviewing(true)}>
                <FileDiff aria-hidden /> Review changes
              </Button>
            )}
            <Button variant="ghost" onClick={() => (dirty ? setConfirm(true) : void load(true))}>
              Reload from disk
            </Button>
            <Button disabled={!canSave} onClick={() => void save()}>
              Save
            </Button>
          </>
        )}
      </header>

      {!folder ? (
        <div className="mx-auto flex max-w-md flex-col items-center gap-3 px-4 py-20 text-center">
          <p className="text-base font-medium">No project yet.</p>
          <p className="text-sm text-muted-foreground">Connect a project to change its settings.</p>
          <Button onClick={() => openSettings("project")}>Connect a project</Button>
        </div>
      ) : (
        <div className="flex min-h-0 flex-1">
          {view === "form" && readable && (
            <nav aria-label="Sections" className="hidden w-48 shrink-0 flex-col gap-0.5 overflow-y-auto border-r p-3 xl:flex">
              {SECTIONS.map((s) => {
                const n = problems.filter((p) => p.section === s.id).length;
                return (
                  <Button key={s.id} variant="ghost" size="sm" className="justify-between px-2 text-muted-foreground" onClick={() => jump(s.id)}>
                    <span className="flex items-center gap-2">
                      {s.title}
                      {sectionChanged(s.id) && (
                        <>
                          <span aria-hidden className="size-1.5 rounded-full bg-status-info" />
                          <span className="sr-only">changed</span>
                        </>
                      )}
                    </span>
                    {n > 0 && (
                      <span className="flex items-center gap-1 font-mono text-xs tabular-nums text-status-danger-fg">
                        <TriangleAlert aria-hidden /> {n}
                        <span className="sr-only">{n === 1 ? "problem" : "problems"}</span>
                      </span>
                    )}
                  </Button>
                );
              })}
            </nav>
          )}
          <div ref={body} className="min-w-0 flex-1 overflow-y-auto px-4 py-6 sm:px-6">
            <div className="mx-auto flex max-w-2xl flex-col gap-8 pb-16">
              {error && <ErrorState message={error} onRetry={loaded ? undefined : () => void load(true)} />}
              {!loaded || !outline ? (
                !error && (
                  <div role="status" aria-label="Loading the Codebase file" className="flex flex-col gap-4">
                    <Skeleton className="h-16 w-full" />
                    <Skeleton className="h-40 w-full" />
                  </div>
                )
              ) : (
                <>
                  <div className="flex flex-col gap-2 text-sm">
                    <p className="max-w-[65ch]">
                      What must pass, when to stop, and which model does the work. Changes apply from the next run.
                    </p>
                    <p className="max-w-[65ch] text-muted-foreground">
                      Never put a secret value or a production database address here.
                    </p>
                    {ignoredNote && (
                      <p role="status" className="rounded-md border border-status-warning-border bg-status-warning-muted px-3 py-2 text-status-warning-fg">
                        {ignoredNote}
                      </p>
                    )}
                    {saved === null && (
                      <p className="rounded-md border border-status-info-border bg-status-info-muted px-3 py-2 text-status-info-fg">
                        This Codebase has no Codebase file yet. What you see is a draft; nothing is written until you save.
                      </p>
                    )}
                  </div>
                  {view === "text" ? (
                    <div className="flex flex-col gap-2">
                      {problems.length > 0 && <Problems problems={problems.map((p) => p.message)} />}
                      <Textarea
                        aria-label="Codebase file"
                        className="h-[60vh] resize-y font-mono leading-relaxed md:text-xs"
                        spellCheck={false}
                        autoCapitalize="off"
                        autoCorrect="off"
                        value={text}
                        onChange={(e) => show(e.target.value)}
                      />
                    </div>
                  ) : readable ? (
                    <SettingsCtx.Provider value={{ apply, saved: savedOutline, current: readable, query }}>
                      <div className="relative">
                        <Search className="pointer-events-none absolute left-3 top-1/2 size-4 -translate-y-1/2 text-muted-foreground" aria-hidden />
                        <Input
                          aria-label="Find a setting"
                          type="search"
                          className="pl-9"
                          placeholder="Find a setting, such as retries or model"
                          value={query}
                          onChange={(e) => setQuery(e.target.value)}
                        />
                      </div>
                      {query.trim() !== "" && shown === 0 && (
                        <p role="status" className="text-sm text-muted-foreground">
                          No setting matches &ldquo;{query.trim()}&rdquo;. Proof recipes and what a sandbox may reach are written as text.
                        </p>
                      )}
                      <Fields key={version} outline={readable} apply={apply} openText={() => setView("text")} />
                    </SettingsCtx.Provider>
                  ) : (
                    <div className="flex flex-col gap-3">
                      <Problems problems={problems.map((p) => p.message)} />
                      <p className="text-sm">The file cannot be shown as a form until this is fixed in the text.</p>
                      <Button className="w-fit" onClick={() => setView("text")}>
                        Edit as text
                      </Button>
                    </div>
                  )}
                </>
              )}
            </div>
          </div>
        </div>
      )}

      <Sheet open={reviewing} onOpenChange={setReviewing}>
        <SheetContent className="flex w-full flex-col gap-4 sm:max-w-xl">
          <SheetHeader>
            <SheetTitle>Review changes to the Codebase file</SheetTitle>
            <SheetDescription>
              {diff && diff.added + diff.removed === 0
                ? "Nothing differs from the file on disk."
                : `${diff?.added ?? 0} added, ${diff?.removed ?? 0} removed. Saving writes this to the repo; it applies from the next agent run.`}
            </SheetDescription>
          </SheetHeader>
          {diff && <DiffLines lines={diff.lines} className="max-h-full min-h-0" />}
          {problems.length > 0 && <Problems problems={problems.map((p) => p.message)} />}
          <SheetFooter>
            <Button variant="ghost" onClick={() => setReviewing(false)}>
              Keep editing
            </Button>
            <Button
              disabled={!canSave}
              onClick={async () => {
                if (await save()) setReviewing(false);
              }}
            >
              Save the Codebase file
            </Button>
          </SheetFooter>
        </SheetContent>
      </Sheet>
      <AlertDialog open={confirm} onOpenChange={setConfirm}>
        <AlertDialogContent>
          <AlertDialogHeader>
            <AlertDialogTitle>Discard your changes?</AlertDialogTitle>
            <AlertDialogDescription>Your edits to the Codebase file have not been saved.</AlertDialogDescription>
          </AlertDialogHeader>
          <AlertDialogFooter>
            <AlertDialogCancel>Keep editing</AlertDialogCancel>
            <Button
              onClick={() => {
                setConfirm(false);
                void load(true);
              }}
            >
              Discard
            </Button>
          </AlertDialogFooter>
        </AlertDialogContent>
      </AlertDialog>
    </div>
  );
}
