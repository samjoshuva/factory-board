import { useEffect, useMemo, useRef, useState } from "react";
import { ChevronDown, ChevronRight, Plus } from "lucide-react";
import { toast } from "sonner";
import { Button } from "@/components/ui/button";
import { Checkbox } from "@/components/ui/checkbox";
import { Dialog, DialogContent, DialogDescription, DialogFooter, DialogHeader, DialogTitle } from "@/components/ui/dialog";
import { Input } from "@/components/ui/input";
import { Label } from "@/components/ui/label";
import { Select, SelectContent, SelectItem, SelectTrigger, SelectValue } from "@/components/ui/select";
import { Textarea } from "@/components/ui/textarea";
import { DiffLines } from "@/components/DiffLines";
import { engine, type InstalledSkill, type PhasePath, type PhaseSummary, type Skill, type StepChange, type StepEdit, type StepType, type WorkflowSummary } from "@/lib/engine";
import { lineDiff } from "@/lib/lineDiff";
import { message } from "@/lib/message";
import { STEP_LABEL } from "@/lib/steps";

const KINDS: StepType[] = ["agent", "checks", "approval", "task", "wait", "deliver"];
const KIND_HELP: Record<StepType, string> = {
  agent: "Claude Code does the work, by the skills you give it.",
  checks: "The board runs commands, a checklist or the project's checks.",
  approval: "You look at the work and approve it or ask for changes.",
  task: "Something only you can do.",
  wait: "The card waits for you, or for a file to appear.",
  deliver: "The finished work leaves the board, when you say so.",
};
const START = "__start__";
const STOP = "__stop__";
const lines = (text: string) => text.split("\n").map((l) => l.trim()).filter(Boolean);

function fromPhase(workflow: string, p: PhaseSummary): StepEdit {
  return {
    workflow,
    original: p.name,
    after: null,
    name: p.name,
    step: p.step,
    goal: p.goal ?? "",
    done_when: p.done_when ?? "",
    skills: p.skills ?? [],
    tools: p.tools ?? [],
    prompt: p.prompt ?? "",
    wait: p.waits,
    question: p.question ? { ask: p.question.ask, when: p.question.when ?? null } : null,
    paths: (p.paths ?? []).map((x) => ({ to: x.to, when: x.when ?? null })),
    project_checks: !!p.project_checks,
    judge_criteria: !!p.judge_criteria,
    review: p.review,
    checklist: p.checklist ?? "",
    back_to: p.on_fail?.back_to ?? null,
    retries: p.on_fail?.retries ?? null,
    commands: p.commands ?? [],
    file: p.file ?? "",
    pull_request: !!p.pull_request,
    save_to_folder: !!p.save_to_folder,
  };
}

const blank = (workflow: string, after: string | null): StepEdit => ({
  workflow, original: null, after, name: "", step: "agent", goal: "", done_when: "", skills: [], tools: [], prompt: "", wait: false, question: null, paths: [],
  project_checks: false, judge_criteria: false, review: false, checklist: "", back_to: null, retries: null, commands: [], file: "", pull_request: false, save_to_folder: false,
});

/**
 * A step of a Workflow as a form: add one, or change one. What it writes is shown as a change to
 * workflow.toml first, and the engine edits only the lines concerned. `step` is the one being
 * changed; null adds one after `after`.
 */
export function StepForm({
  folder,
  workflow,
  step,
  after,
  copyOf,
  open,
  onClose,
  onSaved,
}: {
  folder: string;
  workflow: WorkflowSummary;
  step: PhaseSummary | null;
  after: string | null;
  /** Adds a step that starts as a copy of this one. */
  copyOf?: PhaseSummary | null;
  open: boolean;
  onClose: () => void;
  onSaved: () => void;
}) {
  const start = (): StepEdit => {
    if (step) return fromPhase(workflow.name, step);
    if (copyOf) return { ...fromPhase(workflow.name, copyOf), original: null, after, name: `${copyOf.name} copy` };
    return blank(workflow.name, after);
  };
  const [e, setE] = useState<StepEdit>(start);
  const [dirty, setDirty] = useState(false);
  const [change, setChange] = useState<StepChange | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);
  const based = !!workflow.base;
  const adding = !step;
  const [more, setMore] = useState(false);
  const title = useRef<HTMLHeadingElement>(null);
  const seen = useRef(false);
  const original = useMemo(() => (step ? JSON.stringify(fromPhase(workflow.name, step)) : null), [step, workflow.name]);
  // Why "Review the change" is not offered yet, said where the person is looking.
  const why = !e.name.trim() ? "Give the step a name to review the change." : original !== null && JSON.stringify({ ...e, name: e.name.trim() }) === original ? "Nothing is different yet." : null;

  useEffect(() => {
    if (!open) return;
    const first = start();
    setE(first);
    setMore(!!(first.question || first.tools.length || first.paths.length));
    seen.current = false;
    setDirty(false);
    setChange(null);
    setError(null);
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [open, step, copyOf, workflow.name, after]);

  // Reading the change and coming back are new places: the keyboard follows to the title.
  useEffect(() => {
    if (change) seen.current = true;
    if (seen.current) title.current?.focus();
  }, [change]);

  const put = (patch: Partial<StepEdit>) => {
    setE((now) => ({ ...now, ...patch }));
    setDirty(true);
  };
  const others = workflow.phases.filter((p) => p.name !== e.original);

  const review = async () => {
    setBusy(true);
    setError(null);
    try {
      setChange(await engine.stepChange(folder, { ...e, name: e.name.trim() }));
    } catch (x) {
      setError(message(x));
    } finally {
      setBusy(false);
    }
  };
  const save = async () => {
    if (!change) return;
    setBusy(true);
    setError(null);
    try {
      await engine.saveWorkflow(folder, change.after, change.before);
      toast.success(`${adding ? "Added" : "Saved"} ${e.name.trim()}`, { description: "Cards that start from now use it. Cards already under way keep their version." });
      onSaved();
      onClose();
    } catch (x) {
      setError(message(x));
    } finally {
      setBusy(false);
    }
  };

  const diff = change ? lineDiff(change.before ?? "", change.after) : null;
  return (
    <Dialog open={open} onOpenChange={(o) => !o && !dirty && onClose()}>
      <DialogContent
        className="max-h-[88vh] max-w-2xl grid-rows-[auto_minmax(0,1fr)_auto] overflow-hidden"
        onEscapeKeyDown={(k) => dirty && k.preventDefault()}
        onInteractOutside={(k) => dirty && k.preventDefault()}
      >
        <DialogHeader>
          <DialogTitle ref={title} tabIndex={-1} className="outline-none">
            {change ? `Review the change to ${workflow.name}` : adding ? `Add a step to ${workflow.name}` : `${step.name}`}
          </DialogTitle>
          <DialogDescription>
            {change ? "This is what changes in workflow.toml. Nothing is written until you save." : adding ? "Say what the step is and what it does. You read the change before it is written." : "Change what this step does. You read the change before it is written."}
          </DialogDescription>
        </DialogHeader>
        <div className="-mx-6 flex min-h-0 flex-col gap-4 overflow-y-auto px-6 py-0.5">
        {change && diff ? (
          <div className="flex min-w-0 flex-col gap-2">
            {change.before === null && <p className="text-sm text-muted-foreground">This project has no workflow.toml yet, so this writes the whole file, with this step in it.</p>}
            <DiffLines lines={diff.lines} className="max-h-80" />
          </div>
        ) : (
          <div className="flex flex-col gap-4">
            <div className="flex flex-col gap-1.5">
              <Label htmlFor="step-name">Name</Label>
              <Input id="step-name" value={e.name} disabled={based && !adding} onChange={(x) => put({ name: x.target.value })} placeholder="For example: Building" />
            </div>
            {adding && (
              <div className="grid gap-4 sm:grid-cols-2">
                <div className="flex flex-col gap-1.5">
                  <Label htmlFor="step-kind">Kind of step</Label>
                  <Select value={e.step} onValueChange={(v) => put({ step: v as StepType })}>
                    <SelectTrigger id="step-kind"><SelectValue /></SelectTrigger>
                    <SelectContent>
                      {KINDS.map((k) => (
                        <SelectItem key={k} value={k}>{STEP_LABEL[k]}</SelectItem>
                      ))}
                    </SelectContent>
                  </Select>
                </div>
                <div className="flex flex-col gap-1.5">
                  <Label htmlFor="step-after">Comes after</Label>
                  <Select value={e.after ?? START} onValueChange={(v) => put({ after: v === START ? null : v })}>
                    <SelectTrigger id="step-after"><SelectValue /></SelectTrigger>
                    <SelectContent>
                      <SelectItem value={START}>The start</SelectItem>
                      {workflow.phases.map((p) => (
                        <SelectItem key={p.name} value={p.name}>{p.name}</SelectItem>
                      ))}
                    </SelectContent>
                  </Select>
                </div>
                <p className="text-sm text-muted-foreground sm:col-span-2">
                  {KIND_HELP[e.step]} {e.after ? `Cards reach it when ${e.after} is done, then go on to what came next.` : "Cards start here."}
                </p>
              </div>
            )}
            {e.step === "agent" && (
              <>
                <Field id="step-goal" label="What it is for" value={e.goal} onChange={(goal) => put({ goal })} placeholder="Build the approved plan in small tested steps." />
                <Field id="step-done" label="Finished when" value={e.done_when} onChange={(done_when) => put({ done_when })} placeholder="Every acceptance criterion is met and the checks pass." />
                <Skills folder={folder} step={e.name.trim() || "this step"} chosen={e.skills} onChange={(skills) => put({ skills })} />
              </>
            )}
            {(e.step === "task" || e.step === "wait" || e.step === "approval") && (
              <Field id="step-prompt" label={e.step === "approval" ? "What you are asked" : "What to do"} value={e.prompt} onChange={(prompt) => put({ prompt })} />
            )}
            {e.step === "wait" && (
              <div className="flex flex-col gap-1.5">
                <Label htmlFor="step-file">File that ends the wait (optional)</Label>
                <Input id="step-file" value={e.file} onChange={(x) => put({ file: x.target.value })} placeholder="statement.pdf" />
              </div>
            )}
            {e.step === "checks" && (
              <>
                <fieldset className="flex flex-col gap-2">
                  <legend className="mb-1 text-sm font-medium">What it checks</legend>
                  <Tick label="Run the project's own checks" on={e.project_checks} onChange={(project_checks) => put({ project_checks })} />
                  <Tick label="Judge whether the evidence shows each acceptance criterion" on={e.judge_criteria} onChange={(judge_criteria) => put({ judge_criteria })} />
                  <Tick label="Have a second agent review the change" on={e.review} onChange={(review) => put({ review })} />
                </fieldset>
                <Field id="step-checklist" label="Checklist (optional)" value={e.checklist} onChange={(checklist) => put({ checklist })} />
                <Field id="step-commands" label="Commands, one per line (optional)" value={e.commands.join("\n")} onChange={(t) => put({ commands: t.split("\n") })} mono />
                <div className="grid gap-4 sm:grid-cols-2">
                  <div className="flex flex-col gap-1.5">
                    <Label htmlFor="step-fail">If it fails</Label>
                    <Select value={e.back_to ?? STOP} onValueChange={(v) => put({ back_to: v === STOP ? null : v })}>
                      <SelectTrigger id="step-fail"><SelectValue /></SelectTrigger>
                      <SelectContent>
                        <SelectItem value={STOP}>Stop and ask me</SelectItem>
                        {others.map((p) => (
                          <SelectItem key={p.name} value={p.name}>Go back to {p.name}</SelectItem>
                        ))}
                      </SelectContent>
                    </Select>
                  </div>
                  {e.back_to && (
                    <div className="flex flex-col gap-1.5">
                      <Label htmlFor="step-retries">At most this many times</Label>
                      <Input id="step-retries" type="number" min={1} max={10} value={e.retries ?? ""} onChange={(x) => put({ retries: x.target.value ? Number(x.target.value) : null })} placeholder="The project's limit" />
                    </div>
                  )}
                </div>
              </>
            )}
            {e.step === "deliver" && (
              <>
                <fieldset className="flex flex-col gap-2">
                  <legend className="mb-1 text-sm font-medium">How it leaves the board</legend>
                  <Tick label="Open and merge a pull request" on={e.pull_request} onChange={(pull_request) => put({ pull_request })} />
                  <Tick label="Save the finished files to a folder you choose" on={e.save_to_folder} onChange={(save_to_folder) => put({ save_to_folder })} />
                </fieldset>
                <Field id="step-commands" label="Commands, one per line (optional)" value={e.commands.join("\n")} onChange={(t) => put({ commands: t.split("\n") })} mono />
              </>
            )}
            {e.step !== "approval" && e.step !== "deliver" && (
              <Tick label="Stop for my approval before the card moves on" on={e.wait} onChange={(wait) => put({ wait })} />
            )}
            {e.step !== "approval" && e.step !== "deliver" && (
              <div className="flex flex-col gap-4">
                <Button type="button" variant="ghost" size="sm" className="-ml-2 w-fit text-muted-foreground" aria-expanded={more} aria-controls="step-more" onClick={() => setMore(!more)}>
                  {more ? <ChevronDown aria-hidden /> : <ChevronRight aria-hidden />} More options
                  <span className="font-normal">{e.step === "agent" ? "questions, connected tools, where it goes next" : e.step === "checks" ? "questions, where it goes next" : "where it goes next"}</span>
                </Button>
                {more && (
                  <div id="step-more" className="flex flex-col gap-4">
                {(e.step === "agent" || e.step === "checks") && (
                  <fieldset className="flex flex-col gap-2">
                    <legend className="mb-1 text-sm font-medium">Ask me something when it is done (optional)</legend>
                    <p className="text-sm text-muted-foreground">Use it when the step needs your answer before it goes on, such as which option to take.</p>
                    <Input aria-label="The question" value={e.question?.ask ?? ""} onChange={(x) => put({ question: { ask: x.target.value, when: e.question?.when ?? null } })} placeholder="What should I be asked?" />
                    {e.question?.ask && (
                      <Input aria-label="Only when" value={e.question.when ?? ""} onChange={(x) => put({ question: { ask: e.question?.ask ?? "", when: x.target.value || null } })} placeholder="Only when... (in words; empty means always)" />
                    )}
                  </fieldset>
                )}
                {e.step === "agent" && (
                  <Field id="step-tools" label="Connected tools it may use (optional)" hint="Tools from outside the project, such as a browser or a tracker. One name per line. Leave it empty for none." value={e.tools.join("\n")} onChange={(t) => put({ tools: t.split("\n") })} mono small />
                )}
                <Paths paths={e.paths} targets={[...others.map((p) => p.name), "Done"]} onChange={(paths) => put({ paths })} />
                  </div>
                )}
              </div>
            )}
            {based && <p className="text-sm text-muted-foreground">This Workflow takes its steps from {workflow.base}, so this is saved as a change to that step in this Workflow only.</p>}
          </div>
        )}
        {error && <p role="alert" className="whitespace-pre-line text-sm text-status-danger-fg">{error}</p>}
        </div>
        <DialogFooter>
          {change ? (
            <>
              <Button variant="outline" disabled={busy} onClick={() => setChange(null)}>Back</Button>
              <Button disabled={busy} onClick={() => void save()}>{busy ? "Writing" : "Write the file"}</Button>
            </>
          ) : (
            <>
              {why && <p id="step-why" className="text-sm text-muted-foreground sm:mr-auto sm:self-center">{why}</p>}
              <Button variant="outline" onClick={onClose}>Cancel</Button>
              <Button disabled={busy || !!why} aria-describedby={why ? "step-why" : undefined} onClick={() => void review()}>
                {busy ? "Reading the change" : "Review the change"}
              </Button>
            </>
          )}
        </DialogFooter>
      </DialogContent>
    </Dialog>
  );
}

function Field({ id, label, value, onChange, placeholder, mono, small, hint }: { id: string; label: string; value: string; onChange: (v: string) => void; placeholder?: string; mono?: boolean; small?: boolean; hint?: string }) {
  return (
    <div className="flex flex-col gap-1.5">
      <Label htmlFor={id}>{label}</Label>
      {hint && <p id={`${id}-hint`} className="text-sm text-muted-foreground">{hint}</p>}
      <Textarea id={id} aria-describedby={hint ? `${id}-hint` : undefined} rows={small ? 2 : 3} className={mono ? "font-mono md:text-xs" : undefined} value={value} placeholder={placeholder} onChange={(x) => onChange(x.target.value)} />
    </div>
  );
}

function Tick({ label, on, onChange }: { label: string; on: boolean; onChange: (on: boolean) => void }) {
  return (
    <label className="flex items-start gap-2 text-sm">
      <Checkbox className="mt-0.5" checked={on} onCheckedChange={(v) => onChange(v === true)} />
      <span>{label}</span>
    </label>
  );
}

/** Where a card may go next, when that is not simply the next step. */
function Paths({ paths, targets, onChange }: { paths: PhasePath[]; targets: string[]; onChange: (p: PhasePath[]) => void }) {
  return (
    <fieldset className="flex flex-col gap-2">
      <legend className="mb-1 text-sm font-medium">Where it goes next (optional)</legend>
      <p className="text-sm text-muted-foreground">Use it when a card should sometimes skip ahead or go back. Without it the card goes to the next step. With several, the first that fits is taken; only the last may have no condition.</p>
      {paths.map((p, i) => (
        <div key={i} className="flex flex-wrap items-center gap-2">
          <Select value={p.to} onValueChange={(to) => onChange(paths.map((x, j) => (j === i ? { ...x, to } : x)))}>
            <SelectTrigger aria-label="Goes to" className="w-44"><SelectValue /></SelectTrigger>
            <SelectContent>
              {targets.map((t) => (
                <SelectItem key={t} value={t}>{t}</SelectItem>
              ))}
            </SelectContent>
          </Select>
          <Input aria-label="When" className="min-w-0 flex-1 basis-48" value={p.when ?? ""} placeholder="When... (empty means otherwise)" onChange={(x) => onChange(paths.map((q, j) => (j === i ? { ...q, when: x.target.value || null } : q)))} />
          <Button type="button" variant="ghost" size="sm" onClick={() => onChange(paths.filter((_, j) => j !== i))}>Remove</Button>
        </div>
      ))}
      <Button type="button" variant="outline" size="sm" className="w-fit" onClick={() => onChange([...paths, { to: targets[0] ?? "Done", when: null }])}>
        <Plus /> Add a destination
      </Button>
    </fieldset>
  );
}

/** A skill's problem without the developer's advice: the person is sent to the Skills page for that. */
const plainProblem = (p: string) => {
  const said = p.split(" Fix:")[0].trim().replace(/\.$/, "");
  return said.charAt(0).toLowerCase() + said.slice(1);
};

const slug = (s: string) => s.toLowerCase().replace(/[^a-z0-9_-]+/g, "-").replace(/^-+|-+$/g, "").slice(0, 64);

/** The skills this step runs by: pick the project's, copy in an installed one, or write a new one. */
function Skills({ folder, step, chosen, onChange }: { folder: string; step: string; chosen: string[]; onChange: (s: string[]) => void }) {
  const [all, setAll] = useState<Skill[] | null>(null);
  const [installed, setInstalled] = useState<InstalledSkill[]>([]);
  const [creating, setCreating] = useState(false);
  const [name, setName] = useState("");
  const [when, setWhen] = useState("");
  const [body, setBody] = useState("");
  const [error, setError] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);
  const read = () => {
    void engine.skills(folder).then(setAll, () => setAll([]));
    void engine.installedSkills(folder).then((s) => setInstalled(s.filter((x) => !x.in_project)), () => setInstalled([]));
  };
  useEffect(read, [folder]);
  const toggle = (n: string, on: boolean) => onChange(on ? [...new Set([...chosen, n])] : chosen.filter((x) => x !== n));
  const named = slug(name);
  const missing = chosen.filter((n) => all && !all.some((s) => s.name === n));

  const create = async () => {
    setBusy(true);
    setError(null);
    try {
      await engine.saveSkill(folder, named, `---\nname: ${named}\ndescription: ${when.trim()}\n---\n\n${body.trim()}\n`, null);
      onChange([...new Set([...chosen, named])]);
      setCreating(false);
      setName("");
      setWhen("");
      setBody("");
      read();
    } catch (x) {
      setError(message(x));
    } finally {
      setBusy(false);
    }
  };
  const copyIn = async (s: InstalledSkill) => {
    setError(null);
    try {
      await engine.copySkill(folder, s.name, null);
      onChange([...new Set([...chosen, s.name])]);
      read();
    } catch (x) {
      setError(message(x));
    }
  };

  return (
    <fieldset className="flex flex-col gap-2">
      <legend className="mb-1 text-sm font-medium">Skills it works by</legend>
      <p className="text-sm text-muted-foreground">The full text of each skill goes into every run of this step, with the instruction to follow it as written.</p>
      {all === null && <p className="text-sm text-muted-foreground" role="status">Reading the project's skills</p>}
      {all?.length === 0 && missing.length === 0 && <p className="text-sm text-muted-foreground">This project has no skills yet. Write the first one below.</p>}
      <ul className="flex flex-col gap-1.5">
        {[...(all ?? []), ...missing.map((n) => ({ name: n, description: "", problems: ["This project has no skill of that name."] }) as Skill)].map((s) => (
          <li key={s.name}>
            <label className="flex items-start gap-2 text-sm">
              <Checkbox className="mt-0.5" checked={chosen.includes(s.name)} disabled={s.problems.length > 0 && !chosen.includes(s.name)} onCheckedChange={(v) => toggle(s.name, v === true)} />
              <span className="min-w-0">
                <span className="font-mono text-xs font-medium">{s.name}</span>
                {s.description && <span className="block text-muted-foreground">{s.description}</span>}
                {s.problems.length > 0 && (
                  <span className={chosen.includes(s.name) ? "block text-status-danger-fg" : "block text-muted-foreground"}>
                    {chosen.includes(s.name) ? "Cannot be used yet" : "Not ready to use"}: {plainProblem(s.problems[0])}. Fix it under Settings, Skills.
                  </span>
                )}
              </span>
            </label>
          </li>
        ))}
      </ul>
      {installed.length > 0 && (
        <div className="flex flex-wrap items-center gap-2">
          <Select value="" onValueChange={(n) => { const s = installed.find((x) => x.name === n); if (s) void copyIn(s); }}>
            <SelectTrigger aria-label="Copy in an installed skill" className="w-64"><SelectValue placeholder="Copy in an installed skill" /></SelectTrigger>
            <SelectContent>
              {installed.map((s) => (
                <SelectItem key={`${s.source}/${s.name}`} value={s.name}>{s.name}</SelectItem>
              ))}
            </SelectContent>
          </Select>
          <span className="text-sm text-muted-foreground">Copies it into the project, then adds it here.</span>
        </div>
      )}
      {!creating ? (
        <Button type="button" variant="outline" size="sm" className="w-fit" onClick={() => setCreating(true)}>
          <Plus /> New skill for {step}
        </Button>
      ) : (
        <div className="flex flex-col gap-3 rounded-md border bg-muted p-3">
          <div className="flex flex-col gap-1.5">
            <Label htmlFor="skill-name">Skill name</Label>
            <Input id="skill-name" value={name} onChange={(x) => setName(x.target.value)} placeholder="review-diff" aria-describedby="skill-name-help" />
            <p id="skill-name-help" className={named && named !== name ? "text-sm" : "text-sm text-muted-foreground"}>
              {named ? `Saved as ${named}, in .claude/skills/${named}.` : "Lowercase letters, digits, - and _."}
            </p>
          </div>
          <Field id="skill-when" label="When an agent should use it" value={when} onChange={setWhen} small />
          <Field id="skill-body" label="Instructions" value={body} onChange={setBody} placeholder="Write the steps the agent should follow." />
          <p className="text-sm text-muted-foreground">The skill is written to the project when you create it, even if you cancel this step.</p>
          <div className="flex gap-2">
            <Button type="button" size="sm" disabled={busy || !named || !when.trim() || !body.trim()} onClick={() => void create()}>Create and add to {step}</Button>
            <Button type="button" size="sm" variant="ghost" onClick={() => setCreating(false)}>Cancel</Button>
          </div>
        </div>
      )}
      {error && <p role="alert" className="whitespace-pre-line text-sm text-status-danger-fg">{error}</p>}
    </fieldset>
  );
}
