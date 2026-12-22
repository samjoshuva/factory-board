import { useCallback, useEffect, useState, type ReactNode } from "react";
import { ArrowDown, ArrowUp, Check, Copy, Hand, MoreHorizontal, Pencil, Plus, Trash2, TriangleAlert } from "lucide-react";
import { Badge } from "@/components/ui/badge";
import { Button } from "@/components/ui/button";
import { Card, Tray, TrayHeader } from "@/components/ui/card";
import { DropdownMenu, DropdownMenuContent, DropdownMenuItem, DropdownMenuSeparator, DropdownMenuTrigger } from "@/components/ui/dropdown-menu";
import { IconButton } from "@/components/ui/icon-button";
import { SegmentedControl } from "@/components/ui/segmented";
import { ChecksEditor, StepEditor } from "@/components/StepEditor";
import { pickSentence } from "@/components/AgentFields";
import { StepReshape } from "@/components/StepReshape";
import { SecretFields } from "@/components/SecretFields";
import { engine, type StepMove, type BlueprintSummary, type PhaseCommands, type SecretStatus, type Step, type StepSummary, type WayOfWorking } from "@/lib/engine";
import { message } from "@/lib/message";
import { cn } from "@/lib/utils";
import type { WayChanges } from "@/lib/wayChanges";
import { CHECKS_SENTENCE, REVIEW_SENTENCE, conditionsOf, deliverSentence, stepSentence, stopFor } from "@/lib/steps";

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
 * from what an agent says about them. With `folder`, commands can be allowed and the secrets they
 * use entered; with `editable` as well, the steps are changed in the list.
 */
export function WaySummary({
  way,
  picked,
  folder,
  onChanged,
  changes,
  editable,
}: {
  way: WayOfWorking;
  picked: string | null;
  folder?: string;
  onChanged?: () => void;
  /** What a draft does differently from what the project does now. */
  changes?: WayChanges | null;
  editable?: boolean;
}) {
  const shown = pickBlueprint(way, picked);
  const [secrets, setSecrets] = useState<SecretStatus[]>([]);
  /** The step being edited, or where one is being added. */
  const [editing, setEditing] = useState<Editing | null>(null);
  /** A step being moved or taken out, shown as a change first. */
  const [reshape, setReshape] = useState<{ step: string; how: StepMove } | null>(null);
  const readSecrets = useCallback(() => {
    if (folder) void engine.secrets(folder).then(setSecrets, () => setSecrets([]));
  }, [folder]);
  useEffect(readSecrets, [readSecrets, way]);
  const [checking, setChecking] = useState(false);
  useEffect(() => {
    setEditing(null);
    setChecking(false);
  }, [shown?.name]);

  if (!shown) return null;
  const edit = editable && folder ? folder : null;
  const judged = shown.deliver === "pull request" || shown.steps.some((s) => s.step.check?.length);
  const commands = way.commands.find((c) => c.blueprint === shown.name);
  const editor = (e: Editing, plan: boolean) => (
    <StepEditor
      key={`${e.original ?? "new"}-${e.after ?? "start"}`}
      folder={edit!}
      blueprint={shown.name}
      original={e.original}
      after={e.after}
      initial={e.initial}
      plan={plan}
      onClose={() => setEditing(null)}
      onSaved={() => onChanged?.()}
    />
  );
  return (
    <div className="flex flex-col gap-4">
      <Tray>
        <TrayHeader>
          <h2>What happens to a card</h2>
          {shown.labels.length > 0 && <span className="normal-case tracking-normal">Cards labelled {shown.labels.join(", ")}</span>}
        </TrayHeader>
        <Card>
          {changes && changes.removed.length > 0 && <p className="border-b px-4 py-3 text-sm">Removed: {changes.removed.join(", ")}</p>}
          <ol className="divide-y">
            {shown.steps.map((s, i) => {
              const name = s.step.name;
              return (
                <li key={name} data-step={name} className="divide-y">
                  <div className="flex gap-3 px-4 py-3">
                    <span className="w-5 shrink-0 pt-0.5 font-mono text-xs tabular-nums text-muted-foreground">{i + 1}</span>
                    {edit && editing?.original === name ? (
                      editor(editing, s.plan)
                    ) : (
                      <StepRow
                        summary={s}
                        change={changes?.steps[`${shown.name} / ${name}`]}
                        changed={changes?.what[`${shown.name} / ${name}`]}
                        onEdit={edit ? () => setEditing({ original: name, after: null, initial: s.step }) : undefined}
                        menu={
                          edit
                            ? {
                                first: i === 0,
                                last: i === shown.steps.length - 1,
                                move: (how) => setReshape({ step: name, how }),
                                add: () => setEditing({ original: null, after: name, initial: { name: "" } }),
                                copy: () => setEditing({ original: null, after: name, initial: { ...s.step, name: `${name} copy` } }),
                              }
                            : undefined
                        }
                      />
                    )}
                  </div>
                  {edit && editing?.original === null && editing.after === name && <div className="flex gap-3 bg-muted px-4 py-3"><span className="w-5 shrink-0" />{editor(editing, false)}</div>}
                  {s.checks_follow && (
                    <Added name="Checks" text={CHECKS_SENTENCE} change={changes?.steps[`${shown.name} / Checks`]}>
                      {checking && edit ? (
                        <ChecksEditor folder={edit} blueprint={shown.name} initial={shown.checker ?? null} onClose={() => setChecking(false)} onSaved={() => onChanged?.()} />
                      ) : (
                        <div className="flex flex-wrap items-center gap-x-3 gap-y-1">
                          {pickSentence(shown.checker) && <p className="text-sm text-muted-foreground">{pickSentence(shown.checker)}</p>}
                          {edit && (
                            <Button size="sm" variant="ghost" className="-ml-2 h-7 px-2 text-muted-foreground" onClick={() => setChecking(true)}>
                              <Pencil aria-hidden /> Provider and model
                            </Button>
                          )}
                        </div>
                      )}
                    </Added>
                  )}
                </li>
              );
            })}
            <li className="divide-y">
              <Added name="Review" text={REVIEW_SENTENCE} />
              <Added name="Done" text={deliverSentence(shown.deliver)} change={changes?.steps[`${shown.name} / Delivery`]}>
                {commands && <CommandList commands={commands} folder={folder} onChanged={onChanged} />}
                {folder && commands && secrets.some((x) => x.used_by.includes(`${shown.name} / Delivery`)) && (
                  <div className="flex flex-col gap-1.5">
                    <p className="max-w-[68ch] text-xs text-muted-foreground">Secrets these commands use. They stay in your system's password store and go only to the allowed command, never to an agent.</p>
                    <SecretFields folder={folder} secrets={secrets.filter((x) => x.used_by.includes(`${shown.name} / Delivery`))} onChange={readSecrets} />
                  </div>
                )}
              </Added>
            </li>
          </ol>
          {edit && (
            <div className="border-t px-4 py-2">
              <Button size="sm" variant="ghost" className="-ml-2 text-muted-foreground" onClick={() => setEditing({ original: null, after: shown.steps[shown.steps.length - 1]?.step.name ?? null, initial: { name: "" } })}>
                <Plus aria-hidden /> Add a step
              </Button>
              <p className="pb-1 text-xs text-muted-foreground">To change how work is delivered, edit the File view.</p>
            </div>
          )}
        </Card>
      </Tray>
      {edit && reshape && <StepReshape folder={edit} blueprint={shown.name} step={reshape.step} how={reshape.how} onClose={() => setReshape(null)} onSaved={() => onChanged?.()} />}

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
          {way.checks.length === 0 && judged && <li>The checks above pass. The project has no commands of its own to run.</li>}
        </Facts>
        <Facts title="Without asking you">
          {way.alone.map((line) => (
            <li key={line}>{line}</li>
          ))}
          {way.alone.length === 0 && <li>Nothing beyond the steps above.</li>}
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

type Editing = { original: string | null; after: string | null; initial: Step };

/** A place the board adds by itself: shown where it happens, never edited. */
function Added({ name, text, change, children }: { name: string; text: string; change?: "New" | "Changed"; children?: ReactNode }) {
  return (
    <div className="flex gap-3 bg-muted px-4 py-3">
      <span className="w-5 shrink-0" />
      <div className="flex min-w-0 flex-1 flex-col gap-1.5">
        <div className="flex flex-wrap items-baseline gap-x-3">
          <h3 className="text-sm font-medium">{name}</h3>
          {change && <Badge variant="secondary">{change}</Badge>}
        </div>
        <p className="max-w-[68ch] text-sm text-muted-foreground">{text}</p>
        {children}
      </div>
    </div>
  );
}

function StepRow({
  summary,
  change,
  changed,
  onEdit,
  menu,
}: {
  summary: StepSummary;
  change?: "New" | "Changed";
  /** What differs from before, in words, for a changed step of a draft. */
  changed?: string[];
  onEdit?: () => void;
  menu?: { first: boolean; last: boolean; move: (how: StepMove) => void; add: () => void; copy: () => void };
}) {
  const s = summary.step;
  const stop = stopFor(s, summary.plan);
  const uses = [...(s.skills ?? []), ...(s.tools ?? [])];
  return (
    <div className="flex min-w-0 flex-1 flex-col gap-1.5">
      <div className="flex flex-wrap items-center gap-x-3 gap-y-1">
        <h3 className="text-sm font-medium">{s.name}</h3>
        {change && <Badge variant="secondary">{change}</Badge>}
        {s.who === "you" && <Badge variant="outline">You do this</Badge>}
        <div className="ml-auto flex items-center gap-1">
          {stop && (
            <span className="inline-flex items-center gap-1.5 rounded-md border bg-muted px-2 py-0.5 text-sm font-medium">
              <Hand className="size-3.5" aria-hidden /> {stop}
            </span>
          )}
          {onEdit && (
            <IconButton label="Edit" accessibleName={`Edit ${s.name}`} dense className="text-muted-foreground" onClick={onEdit}>
              <Pencil />
            </IconButton>
          )}
          {menu && (
            <DropdownMenu>
              <DropdownMenuTrigger asChild>
                <IconButton label="More" accessibleName={`More for ${s.name}`} dense className="text-muted-foreground">
                  <MoreHorizontal />
                </IconButton>
              </DropdownMenuTrigger>
              <DropdownMenuContent align="end">
                <DropdownMenuItem disabled={menu.first} onSelect={() => menu.move("up")}>
                  <ArrowUp /> Move up
                </DropdownMenuItem>
                <DropdownMenuItem disabled={menu.last} onSelect={() => menu.move("down")}>
                  <ArrowDown /> Move down
                </DropdownMenuItem>
                <DropdownMenuItem onSelect={menu.add}>
                  <Plus /> Add a step after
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
      </div>
      <p className="max-w-[68ch] whitespace-pre-line text-sm">{stepSentence(s, summary.plan)}</p>
      {conditionsOf(s).map((c) => (
        <p key={c} className="max-w-[68ch] text-sm text-muted-foreground">{c}</p>
      ))}
      {pickSentence(s) && <p className="text-sm text-muted-foreground">{pickSentence(s)}</p>}
      {changed && changed.length > 0 && <p className="text-sm text-muted-foreground">Changed: {changed.join(", ")}.</p>}
      {!!s.check?.length && (
        <div className="text-sm">
          <p className="text-muted-foreground">Checked before it goes on:</p>
          <ul className="list-disc pl-5">
            {s.check.map((c) => (
              <li key={c} className="max-w-[65ch]">{c}</li>
            ))}
          </ul>
        </div>
      )}
      {uses.length > 0 && (
        <div className="flex flex-wrap items-center gap-1.5 text-sm text-muted-foreground">
          Uses
          {uses.map((k) => (
            <Badge key={k} variant="outline" className="font-mono">{k}</Badge>
          ))}
        </div>
      )}
      {summary.problems.map((x) => (
        <p key={x} className="flex flex-wrap items-center gap-x-3 gap-y-1 whitespace-pre-line text-sm text-status-danger-fg">
          <span>{x.charAt(0).toUpperCase() + x.slice(1)}</span>
          {onEdit && (
            <Button size="sm" variant="outline" className="h-7" onClick={onEdit}>
              Fix in this step
            </Button>
          )}
        </p>
      ))}
    </div>
  );
}

/** The commands a delivery runs. None runs before a person has allowed exactly this text. */
function CommandList({ commands: p, folder, onChanged }: { commands: PhaseCommands; folder?: string; onChanged?: () => void }) {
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
