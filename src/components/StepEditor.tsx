import { useEffect, useRef, useState } from "react";
import { toast } from "sonner";
import { Button } from "@/components/ui/button";
import { Checkbox } from "@/components/ui/checkbox";
import { Input } from "@/components/ui/input";
import { Label } from "@/components/ui/label";
import { SegmentedControl } from "@/components/ui/segmented";
import { AgentFields } from "@/components/AgentFields";
import { DiffLines } from "@/components/DiffLines";
import { Field, StepSkills } from "@/components/StepSkills";
import { engine, type AgentPick, type Step, type StepChange } from "@/lib/engine";
import { lineDiff } from "@/lib/lineDiff";
import { message } from "@/lib/message";

/** A step as the fields hold it: lists as text, one line each. */
const toFields = (s: Step) => ({
  name: s.name,
  who: s.who ?? "agent",
  work: s.do ?? "",
  skills: s.skills ?? [],
  check: (s.check ?? []).join("\n"),
  approve: !!s.approve,
  when: s.when ?? "",
  end_when: s.end_when ?? "",
  tools: (s.tools ?? []).join("\n"),
  provider: s.provider ?? "",
  model: s.model ?? "",
});

const lines = (text: string) => text.split("\n").map((l) => l.trim()).filter(Boolean);

/** A person's step holds only what a person's step can; the engine refuses the rest. */
function toStep(f: ReturnType<typeof toFields>): Step {
  const out: Step = { name: f.name.trim() };
  if (f.work.trim()) out.do = f.work.trim();
  if (f.when.trim()) out.when = f.when.trim();
  if (f.who === "you") return { ...out, who: "you" };
  if (f.skills.length) out.skills = f.skills;
  if (lines(f.check).length) out.check = lines(f.check);
  if (f.approve) out.approve = true;
  if (f.end_when.trim() && !f.approve) out.end_when = f.end_when.trim();
  if (lines(f.tools).length) out.tools = lines(f.tools);
  if (f.provider) out.provider = f.provider;
  if (f.model) out.model = f.model;
  return out;
}

/**
 * One step, edited where it sits in the list. What it writes is shown as a change to blueprint.toml
 * first, and the engine edits only the lines concerned. `original` is null for a new step, which
 * goes after `after`.
 */
export function StepEditor({
  folder,
  blueprint,
  original,
  after,
  initial,
  plan,
  onClose,
  onSaved,
}: {
  folder: string;
  blueprint: string;
  original: string | null;
  after: string | null;
  initial: Step;
  /** The step drafts a plan you approve, which nothing else checks. */
  plan: boolean;
  onClose: () => void;
  onSaved: () => void;
}) {
  const [f, setF] = useState(() => toFields(initial));
  const [change, setChange] = useState<StepChange | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);
  const [more, setMore] = useState(() => !!initial.tools?.length);
  const name = useRef<HTMLInputElement>(null);
  useEffect(() => name.current?.focus(), []);

  const put = (patch: Partial<typeof f>) => setF((now) => ({ ...now, ...patch }));
  const you = f.who === "you";
  const unchanged = original !== null && JSON.stringify(toStep(f)) === JSON.stringify(toStep(toFields(initial)));
  const why = !f.name.trim() ? "Give the step a name to review the change." : unchanged ? "Nothing is different yet." : null;

  const run = async (action: () => Promise<void>) => {
    setBusy(true);
    setError(null);
    try {
      await action();
    } catch (x) {
      setError(message(x));
    } finally {
      setBusy(false);
    }
  };
  const review = () => run(async () => setChange(await engine.stepChange(folder, { blueprint, original, after, step: toStep(f) })));
  const save = () =>
    run(async () => {
      if (!change) return;
      await engine.saveBlueprint(folder, change.after, change.before);
      toast.success(`${original === null ? "Added" : "Saved"} ${f.name.trim()}`, { description: "Cards that start from now use it. Cards already under way keep their version." });
      onSaved();
      onClose();
    });

  return (
    <form
      aria-label={original === null ? "New step" : `Edit ${original}`}
      className="flex min-w-0 flex-1 flex-col gap-4"
      onSubmit={(e) => {
        e.preventDefault();
        if (change) void save();
        else if (!why) void review();
      }}
      onKeyDown={(e) => e.key === "Escape" && unchanged && onClose()}
    >
      {change ? (
        <div className="flex min-w-0 flex-col gap-2">
          <p className="text-sm text-muted-foreground">
            {change.before === null ? "This project has no blueprint.toml yet, so this writes the whole file." : "This is what changes in blueprint.toml. Nothing is written until you say so."}
          </p>
          <DiffLines lines={lineDiff(change.before ?? "", change.after).lines} className="max-h-80" />
        </div>
      ) : (
        <>
          <div className="flex flex-wrap items-end gap-3">
            <div className="flex min-w-0 flex-1 basis-56 flex-col gap-1.5">
              <Label htmlFor="step-name">Name</Label>
              <Input ref={name} id="step-name" value={f.name} onChange={(x) => put({ name: x.target.value })} placeholder="For example: Build" />
            </div>
            <SegmentedControl
              label="Who does it"
              value={f.who}
              onChange={(who) => put({ who })}
              options={[
                { value: "agent", label: "Claude Code" },
                { value: "you", label: "You" },
              ]}
            />
          </div>
          <Field id="step-do" label="What to do" value={f.work} onChange={(work) => put({ work })} placeholder={you ? "Read the terms and reply on the card." : "Build the approved plan in small tested steps."} />
          {!you && (
            <>
              <AgentFields id="step" provider={f.provider} model={f.model} onChange={put} />
              <StepSkills folder={folder} step={f.name.trim() || "this step"} chosen={f.skills} onChange={(skills) => put({ skills })} />
              {!plan && <Field id="step-check" label="Check that, one per line (optional)" hint="A second agent, which can only read, checks each line. Work that falls short goes back." value={f.check} onChange={(check) => put({ check })} small />}
              <label className="flex items-start gap-2 text-sm">
                <Checkbox className="mt-0.5" checked={f.approve} onCheckedChange={(v) => put({ approve: v === true })} />
                <span>Stop for my approval before the card moves on</span>
              </label>
            </>
          )}
          <div className="flex flex-col gap-1.5">
            <Label htmlFor="step-when">Only when (optional)</Label>
            <Input id="step-when" value={f.when} onChange={(x) => put({ when: x.target.value })} placeholder="In words. Empty means every card goes through it." />
          </div>
          {!you && !f.approve && (
            <div className="flex flex-col gap-1.5">
              <Label htmlFor="step-end">End the card here when (optional)</Label>
              <Input id="step-end" value={f.end_when} onChange={(x) => put({ end_when: x.target.value })} placeholder="For example: nothing needs to change" />
            </div>
          )}
          {!you &&
            (more ? (
              <Field id="step-tools" label="Connected tools it may use (optional)" hint="Tools from outside the project, such as a browser or a tracker. One name per line." value={f.tools} onChange={(tools) => put({ tools })} mono small />
            ) : (
              <Button type="button" variant="ghost" size="sm" className="-ml-2 w-fit text-muted-foreground" onClick={() => setMore(true)}>
                Connected tools
              </Button>
            ))}
        </>
      )}
      {error && <p role="alert" className="whitespace-pre-line text-sm text-status-danger-fg">{error}</p>}
      <div className="flex flex-wrap items-center gap-2">
        {change ? (
          <>
            <Button type="submit" size="sm" disabled={busy}>{busy ? "Writing" : "Write the file"}</Button>
            <Button type="button" size="sm" variant="outline" disabled={busy} onClick={() => setChange(null)}>Back</Button>
          </>
        ) : (
          <>
            <Button type="submit" size="sm" disabled={busy || !!why}>{busy ? "Reading the change" : "Review the change"}</Button>
            <Button type="button" size="sm" variant="outline" onClick={onClose}>Cancel</Button>
            {why && <span className="text-sm text-muted-foreground">{why}</span>}
          </>
        )}
      </div>
    </form>
  );
}

/** The agent and model of the board's checks, changed where Checks sits in the list. */
export function ChecksEditor({ folder, blueprint, initial, onClose, onSaved }: { folder: string; blueprint: string; initial: AgentPick | null; onClose: () => void; onSaved: () => void }) {
  const [pick, setPick] = useState({ provider: initial?.provider ?? "", model: initial?.model ?? "" });
  const [change, setChange] = useState<StepChange | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);
  const unchanged = pick.provider === (initial?.provider ?? "") && pick.model === (initial?.model ?? "");

  const run = async (action: () => Promise<void>) => {
    setBusy(true);
    setError(null);
    try {
      await action();
    } catch (x) {
      setError(message(x));
    } finally {
      setBusy(false);
    }
  };
  const review = () => run(async () => setChange(await engine.checksChange(folder, blueprint, pick)));
  const save = () =>
    run(async () => {
      if (!change) return;
      await engine.saveBlueprint(folder, change.after, change.before);
      toast.success("Saved Checks", { description: "Cards that start from now use it. Cards already under way keep their version." });
      onSaved();
      onClose();
    });

  return (
    <div role="group" aria-label="Edit Checks" className="mt-2 flex min-w-0 flex-col gap-3">
      {change ? <DiffLines lines={lineDiff(change.before ?? "", change.after).lines} className="max-h-80" /> : <AgentFields id="checks" provider={pick.provider} model={pick.model} onChange={setPick} />}
      {error && <p role="alert" className="whitespace-pre-line text-sm text-status-danger-fg">{error}</p>}
      <div className="flex flex-wrap items-center gap-2">
        <Button size="sm" disabled={busy || (!change && unchanged)} onClick={() => void (change ? save() : review())}>
          {change ? "Write the file" : "Review the change"}
        </Button>
        <Button size="sm" variant="outline" disabled={busy} onClick={() => (change ? setChange(null) : onClose())}>
          {change ? "Back" : "Cancel"}
        </Button>
      </div>
    </div>
  );
}
