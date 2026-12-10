import { useEffect, useState } from "react";
import { TriangleAlert } from "lucide-react";
import { Input } from "@/components/ui/input";
import { Label } from "@/components/ui/label";
import { Select, SelectContent, SelectItem, SelectTrigger, SelectValue } from "@/components/ui/select";
import { SegmentedControl } from "@/components/ui/segmented";
import { Skeleton } from "@/components/ui/skeleton";
import { Switch } from "@/components/ui/switch";
import { Textarea } from "@/components/ui/textarea";
import { STEP_LABEL } from "@/components/WorkflowPhases";
import { engine, type PhaseChange, type PhaseSummary, type WorkflowOutline } from "@/lib/engine";

const NONE = "__none";

/** A text box that changes the file when the person leaves it, not on every key. */
function TextField({ label, value, onCommit, multiline }: { label: string; value: string; onCommit: (v: string) => void; multiline?: boolean }) {
  const [draft, setDraft] = useState(value);
  useEffect(() => setDraft(value), [value]);
  const props = {
    "aria-label": label,
    value: draft,
    onChange: (e: { target: { value: string } }) => setDraft(e.target.value),
    onBlur: () => draft !== value && onCommit(draft),
  };
  return multiline ? <Textarea rows={3} {...props} /> : <Input {...props} />;
}

function Field({ label, children }: { label: string; children: React.ReactNode }) {
  return (
    <div className="flex flex-col gap-1">
      <Label className="font-mono text-xs uppercase tracking-wide text-muted-foreground">{label}</Label>
      {children}
    </div>
  );
}

/**
 * Edit a Workflow's phases with fields. The text is the one file: each change asks the engine to
 * change that text, and the list is read back from it. A phase shows only the settings its Step
 * type uses (the engine says which), and its problems sit beside it.
 */
export function PhaseEditor({ text, onChange }: { text: string; onChange: (text: string) => void }) {
  const [outline, setOutline] = useState<WorkflowOutline | null>(null);
  const [picked, setPicked] = useState<string | null>(null);
  const [refusal, setRefusal] = useState<string | null>(null);

  useEffect(() => {
    let stale = false;
    engine.workflowOutlineOf(text).then((o) => !stale && setOutline(o), () => {});
    return () => {
      stale = true;
    };
  }, [text]);

  if (!outline) return <Skeleton className="h-[50vh] w-full" />;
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

  return (
    <div className="flex h-[50vh] flex-col gap-3 overflow-y-auto">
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
      {shown && (
        <ol className="flex flex-col gap-2">
          {shown.phases.map((p, i) => (
            <PhaseRow key={i} index={i} phase={p} earlier={shown.phases.slice(0, i)} onChange={(c) => void change(i, c)} />
          ))}
        </ol>
      )}
    </div>
  );
}

function PhaseRow({ index, phase: p, earlier, onChange }: { index: number; phase: PhaseSummary; earlier: PhaseSummary[]; onChange: (c: PhaseChange) => void }) {
  const offers = (f: NonNullable<PhaseSummary["editable"]>[number]) => p.editable?.includes(f) ?? false;
  const problems = p.problems ?? [];
  return (
    <li className={`flex flex-col gap-3 rounded-md border bg-card px-3 py-3 ${problems.length ? "border-status-danger-border" : ""}`}>
      <div className="flex items-baseline gap-3">
        <span className="w-5 shrink-0 font-mono text-xs text-muted-foreground">{index + 1}</span>
        <span className="font-mono text-xs uppercase tracking-wide text-muted-foreground">{STEP_LABEL[p.step]}</span>
      </div>
      {offers("name") && (
        <Field label="Name">
          <TextField label={`Name of phase ${index + 1}`} value={p.name} onCommit={(v) => onChange({ field: "name", value: v })} />
        </Field>
      )}
      {offers("skill") && (
        <Field label="Skill">
          <TextField label={`Skill of ${p.name}`} value={p.skill ?? ""} onCommit={(v) => onChange({ field: "skill", value: v || null })} />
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
