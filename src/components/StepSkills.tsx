import { useEffect, useState } from "react";
import { Plus } from "lucide-react";
import { Button } from "@/components/ui/button";
import { Checkbox } from "@/components/ui/checkbox";
import { Input } from "@/components/ui/input";
import { Label } from "@/components/ui/label";
import { Select, SelectContent, SelectItem, SelectTrigger, SelectValue } from "@/components/ui/select";
import { Textarea } from "@/components/ui/textarea";
import { engine, type InstalledSkill, type Skill } from "@/lib/engine";
import { message } from "@/lib/message";

export function Field({ id, label, value, onChange, placeholder, mono, small, hint }: { id: string; label: string; value: string; onChange: (v: string) => void; placeholder?: string; mono?: boolean; small?: boolean; hint?: string }) {
  return (
    <div className="flex flex-col gap-1.5">
      <Label htmlFor={id}>{label}</Label>
      {hint && <p id={`${id}-hint`} className="text-sm text-muted-foreground">{hint}</p>}
      <Textarea id={id} aria-describedby={hint ? `${id}-hint` : undefined} rows={small ? 2 : 3} className={mono ? "font-mono md:text-xs" : undefined} value={value} placeholder={placeholder} onChange={(x) => onChange(x.target.value)} />
    </div>
  );
}

/** A skill's problem without the developer's advice: the person is sent to the Skills page for that. */
const plainProblem = (p: string) => {
  const said = p.split(" Fix:")[0].trim().replace(/\.$/, "");
  return said.charAt(0).toLowerCase() + said.slice(1);
};

const slug = (s: string) => s.toLowerCase().replace(/[^a-z0-9_-]+/g, "-").replace(/^-+|-+$/g, "").slice(0, 64);

/** The skills this step runs by: pick the project's, copy in an installed one, or write a new one. */
export function StepSkills({ folder, step, chosen, onChange }: { folder: string; step: string; chosen: string[]; onChange: (s: string[]) => void }) {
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
