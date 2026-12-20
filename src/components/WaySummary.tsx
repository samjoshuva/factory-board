import { useCallback, useEffect, useState, type ReactNode } from "react";
import { ArrowDown, ArrowUp, ArrowUpLeft, Check, ChevronDown, ChevronRight, Copy, Hand, MessageCircleQuestion, MoreHorizontal, Pencil, Plus, Trash2, TriangleAlert } from "lucide-react";
import { Badge } from "@/components/ui/badge";
import { Button } from "@/components/ui/button";
import { Card, Tray, TrayHeader } from "@/components/ui/card";
import { DropdownMenu, DropdownMenuContent, DropdownMenuItem, DropdownMenuSeparator, DropdownMenuTrigger } from "@/components/ui/dropdown-menu";
import { IconButton } from "@/components/ui/icon-button";
import { SegmentedControl } from "@/components/ui/segmented";
import { SecretFields } from "@/components/SecretFields";
import { engine, type StepMove, type PhaseCommands, type PhaseSummary, type SecretStatus, type WayOfWorking, type BlueprintSummary } from "@/lib/engine";
import { message } from "@/lib/message";
import { cn } from "@/lib/utils";
import type { WayChanges } from "@/lib/wayChanges";
import { phaseSentence, routesFrom, stopsForYou } from "@/lib/steps";

/** The Blueprint being looked at: the one picked, else the default. */
export function pickBlueprint(way: WayOfWorking, picked: string | null): BlueprintSummary | undefined {
  const all = way.outline.blueprints;
  return all.find((w) => w.name === picked) ?? all.find((w) => w.is_default) ?? all[0];
}

/** Which kind of work to look at, when the project has more than one. */
export function BlueprintPicker({ way, value, onChange }: { way: WayOfWorking; value: string | null; onChange: (name: string) => void }) {
  const all = way.outline.blueprints;
  if (all.length < 2) return null;
  return (
    <SegmentedControl
      className="w-fit"
      label="Blueprint"
      value={pickBlueprint(way, value)?.name ?? ""}
      onChange={onChange}
      options={all.map((w) => ({ value: w.name, label: w.is_default ? `${w.name} (default)` : w.name }))}
    />
  );
}

export function Problems({ title, problems, children }: { title: string; problems: string[]; children?: ReactNode }) {
  if (problems.length === 0) return null;
  return (
    <div role="status" className="flex gap-2 rounded-md border border-status-warning-border bg-status-warning-muted px-3 py-2 text-sm">
      <TriangleAlert className="mt-0.5 size-4 shrink-0 text-status-warning-fg" aria-hidden />
      <div className="min-w-0">
        <p className="font-medium">{title}</p>
        {problems.map((p) => (
          <p key={p} className="whitespace-pre-line text-muted-foreground">{p}</p>
        ))}
        {children}
      </div>
    </div>
  );
}

/**
 * How a project works, to read in a minute: what happens to a piece of work, where it stops for
 * you, what "done" means and what it may do by itself. Everything here is read from the files, never
 * from what an agent says about them. With `folder`, phase commands can be allowed and the secrets
 * they use entered; a draft leaves it out.
 */
export function WaySummary({
  way,
  picked,
  folder,
  onChanged,
  changes,
  onEditPhase,
  onAddPhase,
  onReshape,
  onCopyPhase,
}: {
  way: WayOfWorking;
  picked: string | null;
  folder?: string;
  onChanged?: () => void;
  /** What a draft does differently from what the project does now. */
  changes?: WayChanges | null;
  /** With these the steps can be edited and added by form. */
  onEditPhase?: (phase: PhaseSummary) => void;
  onAddPhase?: (after: string | null) => void;
  /** Move a step a place or take it out; the page shows the change first. */
  onReshape?: (phase: PhaseSummary, how: StepMove) => void;
  /** Add a step that starts as a copy of this one. */
  onCopyPhase?: (phase: PhaseSummary) => void;
}) {
  const shown = pickBlueprint(way, picked);
  const [secrets, setSecrets] = useState<SecretStatus[]>([]);
  const readSecrets = useCallback(() => {
    if (folder) void engine.secrets(folder).then(setSecrets, () => setSecrets([]));
  }, [folder]);
  useEffect(readSecrets, [readSecrets, way]);

  if (!shown) return null;
  const judged = shown.phases.some((p) => p.checklist || p.judge_criteria || p.commands?.length);
  return (
    <div className="flex flex-col gap-4">
      <Tray>
        <TrayHeader>
          <h2>What happens to a card</h2>
          {shown.labels.length > 0 && <span className="normal-case tracking-normal">Cards labelled {shown.labels.join(", ")}</span>}
        </TrayHeader>
        <Card>
          {changes && changes.removed.length > 0 && (
            <p className="border-b px-4 py-3 text-sm">Removed: {changes.removed.join(", ")}</p>
          )}
          {shown.base && (
            <p className="border-b px-4 py-3 text-sm text-muted-foreground">Based on {shown.base}. A phase that differs from it says so.</p>
          )}
          <Routes routes={routesFrom(shown.diagram, "Inbox")} className="border-b px-4 py-3" lead="A new card" />
          <ol className="divide-y">
            {shown.phases.map((p, i) => (
              <PhaseRow
                key={p.name}
                number={i + 1}
                phase={p}
                routes={routesFrom(shown.diagram, p.name)}
                commands={way.commands.find((c) => c.blueprint === shown.name && c.phase === p.name)}
                secrets={secrets.filter((s) => s.used_by.includes(`${shown.name} / ${p.name}`))}
                folder={folder}
                onChanged={onChanged}
                onSecrets={readSecrets}
                change={changes?.phases[`${shown.name} / ${p.name}`]}
                changed={changes?.what[`${shown.name} / ${p.name}`]}
                onEdit={onEditPhase && (() => onEditPhase(p))}
                menu={
                  // A Blueprint that takes its steps from another has them moved and removed there.
                  onReshape && onCopyPhase && !shown.base
                    ? { first: i === 0, last: i === shown.phases.length - 1, move: (how) => onReshape(p, how), copy: () => onCopyPhase(p) }
                    : undefined
                }
              />
            ))}
          </ol>
          {onAddPhase && (
            <div className="border-t px-4 py-2">
              <Button size="sm" variant="ghost" className="-ml-2 text-muted-foreground" onClick={() => onAddPhase([...shown.phases].reverse().find((p) => p.step === "agent" || p.step === "checks")?.name ?? null)}>
                <Plus aria-hidden /> Add a step
              </Button>
            </div>
          )}
        </Card>
      </Tray>

      {way.outline.blueprints.length > 1 && (
        <p className="-mb-2 text-sm text-muted-foreground">What follows applies to every blueprint in the project, not only {shown.name}.</p>
      )}
      <div className="grid gap-4 lg:grid-cols-2">
        <Facts title="A card is done when">
          {way.checks.map((c) => (
            <li key={c.name} className="flex flex-col gap-1">
              <span>{c.name}</span>
              <Command text={c.command} />
            </li>
          ))}
          {way.checks.length === 0 && !judged && <li>Nothing is checked by the board, so you judge the work yourself.</li>}
          {way.checks.length === 0 && judged && <li>The checks phases above pass. The project has no commands of its own to run.</li>}
        </Facts>
        <Facts title="Without asking you">
          {way.alone.map((line) => (
            <li key={line}>{line}</li>
          ))}
          {way.alone.length === 0 && <li>Nothing beyond the phases above.</li>}
        </Facts>
        <Facts title="Before work starts" className="lg:col-span-2">
          {way.base_branch && <li>Starts every card from {way.base_branch}, in a copy of its own.</li>}
          {!way.base_branch && <li>Gives every card a folder of its own beside the project.</li>}
          {way.prepare.length > 0 && (
            <li className="flex flex-col gap-1">
              <span>Runs these once in each copy before work starts:</span>
              {way.prepare.map((c) => (
                <Command key={c} text={c} />
              ))}
            </li>
          )}
        </Facts>
        {way.reach.length > 0 && (
          <Facts title="May reach" className="lg:col-span-2">
            {way.reach.map((line) => (
              <li key={line}>{line}</li>
            ))}
          </Facts>
        )}
      </div>
    </div>
  );
}

function Facts({ title, className, children }: { title: string; className?: string; children: ReactNode }) {
  return (
    <Tray className={cn("flex flex-col", className)}>
      <TrayHeader>
        <h2>{title}</h2>
      </TrayHeader>
      <Card className="flex-1 px-4 py-3">
        <ul className="flex flex-col gap-2.5 text-sm">{children}</ul>
      </Card>
    </Tray>
  );
}

const Command = ({ text }: { text: string }) => <code className="block w-fit max-w-full break-all rounded-md bg-muted px-2 py-1 font-mono text-xs">{text}</code>;

function Routes({ routes, lead, className }: { routes: string[]; lead?: string; className?: string }) {
  if (routes.length === 0) return null;
  return (
    <div className={className}>
      {lead && <p className="text-sm font-medium">{lead}</p>}
      <ul className="flex flex-col gap-0.5 text-sm text-muted-foreground">
        {routes.map((r) => (
          <li key={r}>{r}</li>
        ))}
      </ul>
    </div>
  );
}

function PhaseRow({
  number,
  phase: p,
  routes,
  commands,
  secrets,
  folder,
  onChanged,
  onSecrets,
  change,
  changed,
  onEdit,
  menu,
}: {
  number: number;
  phase: PhaseSummary;
  routes: string[];
  commands?: PhaseCommands;
  secrets: SecretStatus[];
  folder?: string;
  onChanged?: () => void;
  onSecrets: () => void;
  change?: "New" | "Changed";
  /** What differs from before, in words, for a changed step of a draft. */
  changed?: string[];
  onEdit?: () => void;
  menu?: { first: boolean; last: boolean; move: (how: StepMove) => void; copy: () => void };
}) {
  const [open, setOpen] = useState(false);
  const stop = stopsForYou(p);
  // What still needs you stays in sight; in a draft every command does, since using it allows them.
  const commandsWait = !!commands && (!folder || commands.commands.some((c) => !c.approved));
  const secretsWait = !!folder && secrets.some((s) => !s.stored);
  const failing = p.step === "checks";
  const skills = p.skills ?? [];
  const more = !!(p.done_when || p.checklist || failing || (commands && !commandsWait) || (folder && secrets.length && !secretsWait));
  const commandList = commands && <PhaseCommandList commands={commands} folder={folder} onChanged={onChanged} />;
  const secretList = folder && secrets.length > 0 && (
    <div className="flex flex-col gap-1.5">
      <p className="max-w-[68ch] text-xs text-muted-foreground">
        Secrets these commands use. They stay in your keychain and go only to the allowed command, never to an agent.
      </p>
      <SecretFields folder={folder} secrets={secrets} onChange={onSecrets} />
    </div>
  );
  return (
    <li data-step={p.name} className="flex gap-3 px-4 py-3">
      <span className="w-5 shrink-0 pt-0.5 font-mono text-xs tabular-nums text-muted-foreground">{number}</span>
      <div className="flex min-w-0 flex-1 flex-col gap-1.5">
        <div className="flex flex-wrap items-baseline gap-x-3 gap-y-1">
          <h3 className="text-sm font-medium">{p.name}</h3>
          {change && <Badge variant="secondary">{change}</Badge>}
          {p.changed.length > 0 && <span className="text-xs text-muted-foreground">Differs: {p.changed.join(", ")}</span>}
          {stop && (
            <span className="ml-auto inline-flex items-center gap-1.5 rounded-md border bg-muted px-2 py-0.5 text-sm font-medium">
              <Hand className="size-3.5" aria-hidden /> {stop}
            </span>
          )}
        </div>
        <p className="max-w-[68ch] whitespace-pre-line text-sm">{phaseSentence(p, number === 1)}</p>
        {changed && changed.length > 0 && <p className="text-sm text-muted-foreground">Changed: {changed.join(", ")}.</p>}
        {p.question && (
          <p className="flex max-w-[68ch] gap-1.5 text-sm">
            <MessageCircleQuestion className="mt-0.5 size-4 shrink-0 text-muted-foreground" aria-hidden />
            <span>
              Asks you: {p.question.ask}
              {p.question.when && <span className="text-muted-foreground"> (when {p.question.when})</span>}
            </span>
          </p>
        )}
        {p.step === "agent" && (
          <div className="flex flex-wrap items-center gap-1.5 text-sm text-muted-foreground">
            Skills
            {skills.length === 0 && <span>none</span>}
            {skills.map((k) => (
              <Badge key={k} variant="outline" className="font-mono">{k}</Badge>
            ))}
          </div>
        )}
        <Routes routes={routes} />
        {(p.problems ?? []).map((x) => (
          <p key={x} className="flex flex-wrap items-center gap-x-3 gap-y-1 whitespace-pre-line text-sm text-status-danger-fg">
            <span>{x.charAt(0).toUpperCase() + x.slice(1)}</span>
            {onEdit && (
              <Button size="sm" variant="outline" className="h-7" onClick={onEdit}>
                Fix in this step
              </Button>
            )}
          </p>
        ))}
        {commandsWait && commandList}
        {secretsWait && secretList}
        {(more || onEdit) && (
          <div className="-ml-2 flex flex-wrap items-center gap-1">
            {more && (
              <Button size="sm" variant="ghost" className="h-7 px-2 text-muted-foreground" aria-expanded={open} aria-label={`Details of ${p.name}`} onClick={() => setOpen(!open)}>
                {open ? <ChevronDown aria-hidden /> : <ChevronRight aria-hidden />} Details
              </Button>
            )}
            {onEdit && (
              <Button size="sm" variant="ghost" className="h-7 px-2 text-muted-foreground" aria-label={`Edit ${p.name}`} onClick={onEdit}>
                <Pencil aria-hidden /> Edit
              </Button>
            )}
            {onEdit && menu && (
              <DropdownMenu>
                <DropdownMenuTrigger asChild>
                  <IconButton label="More" accessibleName={`More for ${p.name}`} dense className="text-muted-foreground">
                    <MoreHorizontal />
                  </IconButton>
                </DropdownMenuTrigger>
                <DropdownMenuContent align="start">
                  <DropdownMenuItem disabled={menu.first} onSelect={() => menu.move("up")}>
                    <ArrowUp /> Move up
                  </DropdownMenuItem>
                  <DropdownMenuItem disabled={menu.last} onSelect={() => menu.move("down")}>
                    <ArrowDown /> Move down
                  </DropdownMenuItem>
                  <DropdownMenuItem onSelect={menu.copy}>
                    <Copy /> Duplicate
                  </DropdownMenuItem>
                  <DropdownMenuSeparator />
                  <DropdownMenuItem onSelect={() => menu.move("remove")}>
                    <Trash2 /> Remove
                  </DropdownMenuItem>
                </DropdownMenuContent>
              </DropdownMenu>
            )}
          </div>
        )}
        {open && more && (
          <div className="flex flex-col gap-1.5">
            {p.done_when && (
              <p className="max-w-[68ch] text-sm text-muted-foreground">
                <span className="font-medium text-foreground">Finished when</span> {p.done_when}
              </p>
            )}
            {p.checklist && <p className="max-w-[68ch] whitespace-pre-line text-sm text-muted-foreground">{p.checklist}</p>}
            {failing && (
              <p className="flex items-center gap-1.5 text-sm text-muted-foreground">
                {p.on_fail && <ArrowUpLeft className="size-3.5 shrink-0" aria-hidden />}
                {p.on_fail
                  ? `If it fails, the card goes back to ${p.on_fail.back_to}${p.on_fail.retries != null ? `, at most ${p.on_fail.retries} ${p.on_fail.retries === 1 ? "time" : "times"}` : ""}.`
                  : "If it fails, the card stops and asks you."}
              </p>
            )}
            {!commandsWait && commandList}
            {!secretsWait && secretList}
          </div>
        )}
      </div>
    </li>
  );
}

/** The commands a phase runs by itself. None runs before a person has allowed exactly this text. */
function PhaseCommandList({ commands: p, folder, onChanged }: { commands: PhaseCommands; folder?: string; onChanged?: () => void }) {
  const [error, setError] = useState<string | null>(null);
  const waiting = p.commands.some((c) => !c.approved);
  const allow = () =>
    engine.approveCommands(folder!, p.blueprint, p.phase, p.commands.map((c) => c.command)).then(
      () => {
        setError(null);
        onChanged?.();
      },
      (e) => setError(message(e)),
    );
  return (
    <div className="flex flex-col gap-1.5">
      {p.commands.map((c) => (
        <div key={c.command} className="flex flex-wrap items-center gap-2">
          <Command text={c.command} />
          {folder &&
            (c.approved ? (
              <Badge variant="secondary" className="gap-1">
                <Check className="size-3" aria-hidden /> Allowed
              </Badge>
            ) : (
              <Badge variant="outline">Not allowed yet</Badge>
            ))}
        </div>
      ))}
      {folder && waiting && (
        <div className="flex flex-wrap items-center gap-2">
          <Button size="sm" variant="outline" onClick={() => void allow()}>
            Allow {p.commands.length === 1 ? "this command" : "these commands"}
          </Button>
          <span className="text-xs text-muted-foreground">Until then the board does not run {p.commands.length === 1 ? "it" : "them"}. A changed command asks again.</span>
        </div>
      )}
      {error && <p role="alert" className="whitespace-pre-line text-sm text-status-danger-fg">{error}</p>}
    </div>
  );
}
