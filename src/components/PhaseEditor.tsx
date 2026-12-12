import { useEffect, useState, type ReactNode } from "react";
import { ArrowDown, ArrowUp, GripVertical, Plus, Trash2, TriangleAlert } from "lucide-react";
import { Button } from "@/components/ui/button";
import { Checkbox } from "@/components/ui/checkbox";
import { IconButton } from "@/components/ui/icon-button";
import { Input } from "@/components/ui/input";
import { Label } from "@/components/ui/label";
import { Select, SelectContent, SelectItem, SelectTrigger, SelectValue } from "@/components/ui/select";
import { SegmentedControl } from "@/components/ui/segmented";
import { Skeleton } from "@/components/ui/skeleton";
import { Switch } from "@/components/ui/switch";
import { Textarea } from "@/components/ui/textarea";
import { STEP_LABEL } from "@/components/WorkflowPhases";
import { TemplatePicker } from "@/components/TemplatePicker";
import { cn } from "@/lib/utils";
import { engine, type PhaseChange, type PhasePath, type PhaseQuestion, type PhaseSummary, type ShapeChange, type Skill, type StepType, type WorkflowOutline } from "@/lib/engine";

const NONE = "__none";

/** A text box that changes the file when the person leaves it, not on every key. */
function TextField({ label, value, onCommit, multiline, placeholder }: { label: string; value: string; onCommit: (v: string) => void; multiline?: boolean; placeholder?: string }) {
  const [draft, setDraft] = useState(value);
  useEffect(() => setDraft(value), [value]);
  const props = {
    "aria-label": label,
    placeholder,
    value: draft,
    onChange: (e: { target: { value: string } }) => setDraft(e.target.value),
    onBlur: () => draft !== value && onCommit(draft),
  };
  return multiline ? <Textarea rows={3} {...props} /> : <Input {...props} />;
}

function Field({ label, children }: { label: string; children: React.ReactNode }) {
  return (
    <div className="flex flex-col gap-1">
      <Label className="font-mono text-xs uppercase tracking-widest text-muted-foreground">{label}</Label>
      {children}
    </div>
  );
}

/**
 * Edit a Workflow's phases with fields. The text is the one file: each change asks the engine to
 * change that text, and the list is read back from it. A phase shows only the settings its Step
 * type uses (the engine says which), and its problems sit beside it.
 */
export function PhaseEditor({
  text,
  onChange,
  folder,
  toolbar,
}: {
  text: string;
  onChange: (text: string) => void;
  folder?: string | null;
  /** Extra actions for the shown Workflow (Share, Import), given its name. */
  toolbar?: (workflow: string | null) => ReactNode;
}) {
  const [outline, setOutline] = useState<WorkflowOutline | null>(null);
  const [skills, setSkills] = useState<Skill[]>([]);
  const [picked, setPicked] = useState<string | null>(null);
  const [refusal, setRefusal] = useState<string | null>(null);
  const [dragging, setDragging] = useState<number | null>(null);
  const [over, setOver] = useState<number | null>(null);
  const [said, setSaid] = useState("");

  useEffect(() => {
    let stale = false;
    engine.workflowOutlineOf(text, folder).then((o) => !stale && setOutline(o), () => {});
    return () => {
      stale = true;
    };
  }, [text, folder]);
  useEffect(() => {
    if (!folder) return;
    let stale = false;
    engine.skills(folder).then((s) => !stale && setSkills(s), () => {});
    return () => {
      stale = true;
    };
  }, [folder]);

  if (!outline) return <Skeleton className="h-72 w-full" />;
  const shown = outline.workflows.find((w) => w.name === picked) ?? outline.workflows.find((w) => w.is_default) ?? outline.workflows[0];

  const change = async (index: number, c: PhaseChange) => {
    if (!shown) return;
    setRefusal(null);
    try {
      onChange(await engine.editWorkflowText(text, shown.name, index, c));
    } catch (e) {
      setRefusal(e instanceof Error ? e.message : String(e));
    }
  };

  const reshape = async (c: ShapeChange, announce: string) => {
    if (!shown) return;
    setRefusal(null);
    try {
      onChange(await engine.editWorkflowShape(text, shown.name, c));
      setSaid(announce);
    } catch (e) {
      setRefusal(e instanceof Error ? e.message : String(e));
    }
  };
  /** Copy the installed skill in when the Project lacks it (the person pressed the button, so they accept), then swap `skill` for `skills` in the text. Nothing is saved to the file here. */
  const moveOver = async (index: number) => {
    if (!shown || !folder) return;
    setRefusal(null);
    try {
      const legacy = shown.phases[index].legacy_skill;
      if (legacy?.state === "installed") await engine.copySkill(folder, legacy.name, legacy.source);
      onChange(await engine.moveSkillOverText(folder, text, shown.name, index));
      setSaid(`${shown.phases[index].name} now uses the Project skill. Save the Workflow to keep it.`);
      engine.skills(folder).then(setSkills, () => {});
    } catch (e) {
      setRefusal(e instanceof Error ? e.message : String(e));
    }
  };
  const move = (from: number, to: number) => {
    if (!shown || from === to || to < 0 || to >= shown.phases.length) return;
    void reshape({ change: "move", from, to }, `${shown.phases[from].name} is now phase ${to + 1} of ${shown.phases.length}.`);
  };
  const count = shown?.phases.length ?? 0;

  return (
    <div className="flex flex-col gap-3">
      {(outline.file_problems ?? outline.problems).length > 0 && (
        <div role="alert" className="flex gap-2 rounded-md border border-status-warning-border bg-status-warning-muted px-3 py-2 text-sm">
          <TriangleAlert className="mt-0.5 size-4 shrink-0" aria-hidden />
          <div className="min-w-0">
            <p className="font-medium">
              {outline.workflows.length === 0 ? "The file cannot be read as phases. Fix it in the text view." : "This Workflow cannot be saved yet"}
            </p>
            {(outline.file_problems ?? outline.problems).map((p) => (
              <p key={p} className="whitespace-pre-line text-muted-foreground">{p}</p>
            ))}
          </div>
        </div>
      )}
      {refusal && <p role="alert" className="text-sm text-status-danger-fg">{refusal}</p>}
      {outline.workflows.length > 1 && (
        <SegmentedControl
          className="w-fit"
          label="Workflow"
          value={shown?.name ?? ""}
          onChange={setPicked}
          options={outline.workflows.map((w) => ({ value: w.name, label: w.is_default ? `${w.name} (default)` : w.name }))}
        />
      )}
      {toolbar && <div className="flex flex-wrap items-center gap-2">{toolbar(shown?.name ?? null)}</div>}
      {shown && !shown.base && (
        <>
          <ol className="flex flex-col gap-2">
            {shown.phases.map((p, i) => (
              <PhaseRow
                key={i}
                index={i}
                count={count}
                phase={p}
                earlier={shown.phases.slice(0, i)}
                others={shown.phases.filter((_, j) => j !== i).map((x) => x.name)}
                onChange={(c) => void change(i, c)}
                onMove={(to) => move(i, to)}
                onRemove={() => void reshape({ change: "remove", phase: i }, `${p.name} removed.`)}
                skills={skills}
                onMoveOver={folder ? () => void moveOver(i) : undefined}
                dragging={dragging === i}
                dropHere={over === i && dragging !== null && dragging !== i}
                onDragStart={() => setDragging(i)}
                onDragOver={() => setOver(i)}
                onDrop={() => {
                  if (dragging !== null) move(dragging, i);
                  setDragging(null);
                  setOver(null);
                }}
                onDragEnd={() => {
                  setDragging(null);
                  setOver(null);
                }}
              />
            ))}
          </ol>
          <div className="flex items-center gap-2">
            <Plus className="size-4 text-muted-foreground" aria-hidden />
            <Select value="" onValueChange={(v) => void reshape({ change: "add", step: v as StepType, at: null }, `Added a ${STEP_LABEL[v as StepType]} phase.`)}>
              <SelectTrigger aria-label="Add a phase" className="h-9 w-56">
                <SelectValue placeholder="Add a phase" />
              </SelectTrigger>
              <SelectContent>
                {(Object.keys(STEP_LABEL) as StepType[]).map((s) => (
                  <SelectItem key={s} value={s}>{STEP_LABEL[s]}</SelectItem>
                ))}
              </SelectContent>
            </Select>
          </div>
        </>
      )}
      <TemplatePicker
        text={text}
        folder={folder}
        onAdded={(added) => {
          onChange(added.text);
          setPicked(added.workflow);
          setRefusal(null);
          setSaid(`Added the ${added.workflow} workflow.`);
        }}
      />
      {shown?.base && (
        <p className="text-sm text-muted-foreground">
          This Workflow takes its phases from {shown.base}. Edit {shown.base}, or change this one with an override in the text view.
        </p>
      )}
      <p aria-live="polite" className="sr-only">{said}</p>
    </div>
  );
}

/** The Project's skills as a list to tick; names the phase has that the Project lacks stay shown, so they can be unticked. */
function SkillsField({ phase: p, skills, onChange }: { phase: PhaseSummary; skills: Skill[]; onChange: (names: string[]) => void }) {
  const chosen = p.skills ?? [];
  const known = new Set(skills.map((s) => s.name));
  const missing = chosen.filter((n) => !known.has(n));
  const toggle = (name: string, on: boolean) => onChange(on ? [...chosen, name] : chosen.filter((n) => n !== name));
  return (
    <Field label="Skills">
      {skills.length === 0 && missing.length === 0 ? (
        <p className="text-sm text-muted-foreground">This Project has no skills yet. Write one on the Skills page, then pick it here.</p>
      ) : (
        <ul className="flex flex-col gap-1" aria-label={`Skills of ${p.name}`}>
          {[...skills.map((s) => s.name), ...missing].map((name) => {
            const id = `skill-${p.name}-${name}`.replace(/\s+/g, "-");
            const absent = missing.includes(name);
            return (
              <li key={name} className="flex items-center gap-2">
                <Checkbox id={id} checked={chosen.includes(name)} onCheckedChange={(v) => toggle(name, v === true)} />
                <Label htmlFor={id} className={cn("font-mono text-sm", absent && "text-status-danger-fg")}>
                  {name}
                </Label>
                {absent && <span className="text-xs text-status-danger-fg">not in this Project</span>}
              </li>
            );
          })}
        </ul>
      )}
    </Field>
  );
}

/** The places a path can end: the other phases, Done, and a name the file has that is neither. */
function DestinationItems({ others, current }: { others: string[]; current?: string | null }) {
  const names = [...others, "Done"];
  return (
    <>
      {names.map((n) => (
        <SelectItem key={n} value={n}>{n}</SelectItem>
      ))}
      {current && !names.includes(current) && <SelectItem value={current}>{current} (not a phase)</SelectItem>}
    </>
  );
}

/** One of an approval's two ways on. */
function RouteSelect({ label, value, unset, others, onChange }: { label: string; value?: string | null; unset: string; others: string[]; onChange: (to: string | null) => void }) {
  return (
    <Select value={value ?? NONE} onValueChange={(v) => onChange(v === NONE ? null : v)}>
      <SelectTrigger aria-label={label} className="h-9">
        <SelectValue />
      </SelectTrigger>
      <SelectContent>
        <SelectItem value={NONE}>{unset}</SelectItem>
        <DestinationItems others={others} current={value} />
      </SelectContent>
    </Select>
  );
}

/** Where a card may go from a phase: tried in the order shown, each with its condition in words. */
function Destinations({ phase: p, others, onChange }: { phase: PhaseSummary; others: string[]; onChange: (paths: PhasePath[]) => void }) {
  const paths = p.paths ?? [];
  const taken = new Set(paths.map((x) => x.to));
  const left = [...others, "Done"].filter((n) => !taken.has(n));
  const replace = (at: number, path: PhasePath) => onChange(paths.map((x, i) => (i === at ? path : x)));
  const swap = (at: number, to: number) => onChange(paths.map((x, i) => (i === at ? paths[to] : i === to ? paths[at] : x)));
  return (
    <Field label={p.step === "checks" ? "After a pass" : "Goes to"}>
      {paths.length === 0 ? (
        <p className="text-sm text-muted-foreground">The next phase. Add destinations to offer another Path or skip a phase.</p>
      ) : (
        <ol className="flex flex-col gap-2" aria-label={`Destinations of ${p.name}, in the order they are tried`}>
          {paths.map((path, i) => {
            const name = `destination ${i + 1} of ${p.name}`;
            return (
              <li key={`${i}-${path.to}`} className="flex flex-wrap items-center gap-2 rounded-md border bg-muted p-2">
                <span className="w-4 shrink-0 font-mono text-xs tabular-nums text-muted-foreground">{i + 1}</span>
                <Select value={path.to} onValueChange={(to) => replace(i, { ...path, to })}>
                  <SelectTrigger aria-label={`Phase of ${name}`} className="h-9 min-w-0 flex-1 bg-card sm:w-44 sm:flex-none">
                    <SelectValue />
                  </SelectTrigger>
                  <SelectContent>
                    <DestinationItems others={others.filter((n) => n === path.to || !taken.has(n))} current={path.to} />
                  </SelectContent>
                </Select>
                <span className="order-last w-full min-w-0 sm:order-none sm:w-auto sm:flex-1">
                  <ConditionField
                    label={`Condition of ${name}`}
                    value={path.when ?? ""}
                    last={i === paths.length - 1}
                    onCommit={(when) => replace(i, { to: path.to, when: when.trim() || null })}
                  />
                </span>
                <span className="ml-auto flex items-center">
                  <IconButton dense label="Try earlier" accessibleName={`Try ${name} earlier`} disabled={i === 0} onClick={() => swap(i, i - 1)}>
                    <ArrowUp className="size-4" />
                  </IconButton>
                  <IconButton dense label="Try later" accessibleName={`Try ${name} later`} disabled={i === paths.length - 1} onClick={() => swap(i, i + 1)}>
                    <ArrowDown className="size-4" />
                  </IconButton>
                  <IconButton dense label="Remove" accessibleName={`Remove ${name}`} onClick={() => onChange(paths.filter((_, j) => j !== i))}>
                    <Trash2 className="size-4" />
                  </IconButton>
                </span>
              </li>
            );
          })}
        </ol>
      )}
      {left.length > 0 && (
        <Select value="" onValueChange={(to) => onChange([...paths, { to }])}>
          <SelectTrigger aria-label={`Add a destination to ${p.name}`} className="h-9 w-56">
            <SelectValue placeholder="Add a destination" />
          </SelectTrigger>
          <SelectContent>
            {left.map((n) => (
              <SelectItem key={n} value={n}>{n}</SelectItem>
            ))}
          </SelectContent>
        </Select>
      )}
    </Field>
  );
}

/** The question a phase stops with when its work is done, and when it does. */
function QuestionField({ phase: p, onChange }: { phase: PhaseSummary; onChange: (question: PhaseQuestion | null) => void }) {
  const ask = p.question?.ask ?? "";
  const when = p.question?.when ?? "";
  return (
    <Field label="Question for you">
      <TextField multiline label={`Question of ${p.name}`} value={ask} onCommit={(v) => onChange(v.trim() ? { ask: v, when: when || null } : null)} />
      {p.question && <TextField label={`When ${p.name} asks`} value={when} placeholder="Only when (leave empty to always ask)" onCommit={(v) => onChange({ ask, when: v.trim() || null })} />}
      <p className="text-xs text-muted-foreground">Asked when the phase's work is done. The card stays until you answer. It is not an approval and replaces none.</p>
    </Field>
  );
}

function ConditionField({ label, value, last, onCommit }: { label: string; value: string; last: boolean; onCommit: (v: string) => void }) {
  const [draft, setDraft] = useState(value);
  useEffect(() => setDraft(value), [value]);
  return (
    <Input
      aria-label={label}
      className="bg-card"
      placeholder={last ? "Condition (leave empty for otherwise)" : "Condition, in plain words"}
      value={draft}
      onChange={(e) => setDraft(e.target.value)}
      onBlur={() => draft !== value && onCommit(draft)}
    />
  );
}

function PhaseRow({
  index,
  count,
  phase: p,
  earlier,
  others,
  onChange,
  onMove,
  onRemove,
  skills,
  onMoveOver,
  dragging,
  dropHere,
  onDragStart,
  onDragOver,
  onDrop,
  onDragEnd,
}: {
  index: number;
  count: number;
  phase: PhaseSummary;
  earlier: PhaseSummary[];
  /** The names of the Workflow's other phases, offered as destinations. */
  others: string[];
  onChange: (c: PhaseChange) => void;
  onMove: (to: number) => void;
  onRemove: () => void;
  /** The Project's skills, offered as a list. */
  skills: Skill[];
  /** Move the older `skill` over to the Project's skills (copying an installed one in first). Absent without a Project. */
  onMoveOver?: () => void;
  dragging: boolean;
  dropHere: boolean;
  onDragStart: () => void;
  onDragOver: () => void;
  onDrop: () => void;
  onDragEnd: () => void;
}) {
  const offers = (f: NonNullable<PhaseSummary["editable"]>[number]) => p.editable?.includes(f) ?? false;
  const problems = p.problems ?? [];
  return (
    <li
      onDragOver={(e) => {
        e.preventDefault();
        onDragOver();
      }}
      onDrop={(e) => {
        e.preventDefault();
        onDrop();
      }}
      className={`flex flex-col gap-3 rounded-md border bg-card px-3 py-3 ${problems.length ? "border-status-danger-border" : ""} ${dragging ? "opacity-50" : ""} ${dropHere ? "border-primary" : ""}`}
    >
      <div className="flex items-center gap-2">
        <span
          draggable
          onDragStart={(e) => {
            e.dataTransfer.effectAllowed = "move";
            onDragStart();
          }}
          onDragEnd={onDragEnd}
          className="cursor-grab text-muted-foreground active:cursor-grabbing"
          aria-hidden
        >
          <GripVertical className="size-4" />
        </span>
        <span className="w-5 shrink-0 font-mono text-xs text-muted-foreground">{index + 1}</span>
        <span className="font-mono text-xs uppercase tracking-widest text-muted-foreground">{STEP_LABEL[p.step]}</span>
        <span className="ml-auto flex items-center">
          <IconButton dense label="Move up" accessibleName={`Move ${p.name} up`} disabled={index === 0} onClick={() => onMove(index - 1)}>
            <ArrowUp className="size-4" />
          </IconButton>
          <IconButton dense label="Move down" accessibleName={`Move ${p.name} down`} disabled={index === count - 1} onClick={() => onMove(index + 1)}>
            <ArrowDown className="size-4" />
          </IconButton>
          <IconButton dense label="Remove" accessibleName={`Remove ${p.name}`} onClick={onRemove}>
            <Trash2 className="size-4" />
          </IconButton>
        </span>
      </div>
      {offers("name") && (
        <Field label="Name">
          <TextField label={`Name of phase ${index + 1}`} value={p.name} onCommit={(v) => onChange({ field: "name", value: v })} />
        </Field>
      )}
      {offers("skills") && <SkillsField phase={p} skills={skills} onChange={(names) => onChange({ field: "skills", value: names })} />}
      {offers("skill") && p.skill && (
        <Field label="Older skill setting">
          <TextField label={`Older skill setting of ${p.name}`} value={p.skill} onCommit={(v) => onChange({ field: "skill", value: v || null })} />
          <p className="text-xs text-muted-foreground">A slash command the run starts with. It still runs as before until you move it over.</p>
          {p.legacy_skill && (
            <div
              role={p.legacy_skill.state === "not_found" ? "alert" : "status"}
              className={cn(
                "flex flex-col gap-2 rounded-md border px-3 py-2 text-sm",
                p.legacy_skill.state === "not_found"
                  ? "border-status-warning-border bg-status-warning-muted text-status-warning-fg"
                  : "border bg-muted text-foreground",
              )}
            >
              <p className="flex gap-2">
                {p.legacy_skill.state === "not_found" && <TriangleAlert className="mt-0.5 size-4 shrink-0" aria-hidden />}
                <span>{p.legacy_skill.message}</span>
              </p>
              {p.legacy_skill.state !== "not_found" && onMoveOver && (
                <Button size="sm" variant="outline" className="w-fit" onClick={onMoveOver}>
                  {p.legacy_skill.state === "installed" ? "Copy in and move over" : "Move over"}
                </Button>
              )}
            </div>
          )}
        </Field>
      )}
      {offers("goal") && (
        <Field label="Goal">
          <TextField multiline label={`Goal of ${p.name}`} value={p.goal ?? ""} onCommit={(v) => onChange({ field: "goal", value: v || null })} />
          <p className="text-xs text-muted-foreground">What this phase is for. The run is given it with the card, and the Orchestrator judges the result against it.</p>
        </Field>
      )}
      {offers("done_when") && (
        <Field label="Done when">
          <TextField multiline label={`Done when of ${p.name}`} value={p.done_when ?? ""} onCommit={(v) => onChange({ field: "done_when", value: v || null })} />
          <p className="text-xs text-muted-foreground">How to tell it is done. The Orchestrator uses it to send work back with what fell short. It is not a Check and approves nothing.</p>
        </Field>
      )}
      {offers("prompt") && (
        <Field label="Instructions">
          <TextField multiline label={`Instructions of ${p.name}`} value={p.prompt ?? ""} onCommit={(v) => onChange({ field: "prompt", value: v || null })} />
        </Field>
      )}
      {offers("file") && (
        <Field label="File that ends the wait">
          <TextField label={`File that ends ${p.name}`} value={p.file ?? ""} onCommit={(v) => onChange({ field: "file", value: v || null })} />
        </Field>
      )}
      {offers("wait") && (
        <div className="flex items-center gap-2">
          <Switch id={`wait-${index}`} checked={p.waits} onCheckedChange={(v) => onChange({ field: "wait", value: v })} aria-label={`${p.name} waits for a person`} />
          <Label htmlFor={`wait-${index}`} className="text-sm">Wait for a person before the card moves on</Label>
        </div>
      )}
      {offers("review") && (
        <div className="flex flex-col gap-1">
          <div className="flex items-center gap-2">
            <Switch id={`review-${index}`} checked={p.review} onCheckedChange={(v) => onChange({ field: "review", value: v })} aria-label={`${p.name} runs the reviewer`} />
            <Label htmlFor={`review-${index}`} className="text-sm">Run the reviewer after the checks pass</Label>
          </div>
          <p className="text-xs text-muted-foreground">A fresh read-only agent reads the diff and tests and reports what is wrong with the change. It runs nothing. It costs an agent run.</p>
        </div>
      )}
      {offers("question") && <QuestionField phase={p} onChange={(question) => onChange({ field: "question", value: question })} />}
      {offers("paths") && <Destinations phase={p} others={others} onChange={(paths) => onChange({ field: "paths", value: paths })} />}
      {offers("approved") && (
        <Field label="When approved">
          <RouteSelect label={`Where ${p.name} leads when approved`} value={p.approved} unset="The next phase" others={others} onChange={(value) => onChange({ field: "approved", value })} />
        </Field>
      )}
      {offers("changes") && (
        <Field label="When changes are requested">
          <RouteSelect label={`Where ${p.name} leads when changes are requested`} value={p.changes} unset="The nearest agent phase before" others={others} onChange={(value) => onChange({ field: "changes", value })} />
        </Field>
      )}
      {offers("return_to") && (
        <Field label="On failure">
          <Select value={p.on_fail?.back_to ?? NONE} onValueChange={(v) => onChange({ field: "return_to", value: v === NONE ? null : v })}>
            <SelectTrigger aria-label={`Where ${p.name} goes back to on failure`} className="h-9">
              <SelectValue />
            </SelectTrigger>
            <SelectContent>
              <SelectItem value={NONE}>Stop and ask</SelectItem>
              {earlier.map((e) => (
                <SelectItem key={e.name} value={e.name}>Go back to {e.name}</SelectItem>
              ))}
            </SelectContent>
          </Select>
        </Field>
      )}
      {offers("retries") && p.on_fail && (
        <Field label="Retry limit">
          <Input
            key={p.on_fail.retries ?? "default"}
            aria-label={`Retry limit of ${p.name}`}
            type="number"
            min={1}
            max={10}
            className="w-28"
            placeholder="Default"
            defaultValue={p.on_fail.retries ?? ""}
            onBlur={(e) => {
              const n = e.target.value === "" ? null : Number(e.target.value);
              if (n !== (p.on_fail?.retries ?? null)) onChange({ field: "retries", value: n });
            }}
          />
        </Field>
      )}
      {problems.length > 0 && (
        <div role="alert" className="flex gap-2 text-sm text-status-danger-fg">
          <TriangleAlert className="mt-0.5 size-4 shrink-0" aria-hidden />
          <div>
            {problems.map((x) => (
              <p key={x} className="whitespace-pre-line">{x}</p>
            ))}
          </div>
        </div>
      )}
    </li>
  );
}
