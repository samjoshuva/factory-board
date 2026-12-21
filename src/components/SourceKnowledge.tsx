import { useState } from "react";
import { toast } from "sonner";
import { Button } from "@/components/ui/button";
import { Input } from "@/components/ui/input";
import { Label } from "@/components/ui/label";
import { Switch } from "@/components/ui/switch";
import { source, type CardKnowledge, type SourceKnowledge } from "@/lib/engine";
import { refreshSync } from "@/lib/syncStatus";

const message = (e: unknown) => (e instanceof Error ? e.message : String(e));
const count = (n: number, one: string, many = `${one}s`) => `${n} ${n === 1 ? one : many}`;

/** Whether agents are given what dpaperwork knows, and which of its Skills guide them. */
export function SourceKnowledgeSettings({ knowledge }: { knowledge: SourceKnowledge }) {
  const [busy, setBusy] = useState(false);
  const [reading, setReading] = useState<string | null>(null);

  const change = async (what: () => Promise<unknown>) => {
    setBusy(true);
    try {
      await what();
      await refreshSync();
    } catch (e) {
      toast.error("The choice was not saved", { description: message(e) });
    } finally {
      setBusy(false);
    }
  };

  return (
    <div className="flex flex-col gap-3 border-t pt-3">
      <div className="flex items-start justify-between gap-3">
        <Label htmlFor="source-context" className="flex flex-col gap-0.5 font-normal">
          <span>Give agents your dpaperwork context</span>
          <span className="text-xs text-muted-foreground">
            The client, agreed decisions and rules, terms, and what people wrote on the Task. It goes to the model doing the work.
          </span>
        </Label>
        <Switch id="source-context" checked={knowledge.context_on} disabled={busy} onCheckedChange={(on) => void change(() => source.setContext(on))} />
      </div>

      {knowledge.context_on && (
        <>
          {knowledge.projects.length === 0 ? (
            <p className="text-xs text-muted-foreground">Nothing read yet. It is read within a minute; an older dpaperwork offers none.</p>
          ) : (
            <ul className="flex flex-col gap-0.5 text-xs text-muted-foreground">
              {knowledge.projects.map((p) => (
                <li key={p.name}>
                  <span className="text-foreground">{p.name}</span>
                  {p.client && ` for ${p.client}`}: {count(p.facts, "decision or rule", "decisions and rules")}, {count(p.pages, "term")}
                </li>
              ))}
            </ul>
          )}
          {knowledge.skills.length > 0 && (
            <div className="flex flex-col gap-2">
              <p className="font-mono text-xs uppercase tracking-widest text-muted-foreground">Skills agents follow</p>
              <ul className="flex max-h-56 flex-col gap-2 overflow-y-auto">
                {knowledge.skills.map((s) => (
                  <li key={s.id} className="flex flex-col gap-1">
                    <div className="flex items-center justify-between gap-3">
                      <Label htmlFor={`skill-${s.id}`} className="font-normal">
                        {s.name}
                      </Label>
                      <div className="flex items-center gap-2">
                        <Button type="button" variant="ghost" size="sm" aria-expanded={reading === s.id} onClick={() => setReading(reading === s.id ? null : s.id)}>
                          {reading === s.id ? "Hide" : "Read"}
                        </Button>
                        <Switch id={`skill-${s.id}`} checked={s.on} disabled={busy} onCheckedChange={(on) => void change(() => source.setSkill(s.id, on))} />
                      </div>
                    </div>
                    {s.changed && <p className="text-xs text-status-warning-fg">Changed since you turned it on. Read it, then turn it on again.</p>}
                    {reading === s.id && <pre className="max-h-40 overflow-y-auto whitespace-pre-wrap rounded-md border bg-background p-2 text-xs">{s.body}</pre>}
                  </li>
                ))}
              </ul>
            </div>
          )}
        </>
      )}
    </div>
  );
}

/** On a card: exactly what its agents were told that the card itself does not say. */
export function CardKnowledgeNote({ knowledge }: { knowledge: CardKnowledge }) {
  const parts = [
    knowledge.facts.length > 0 && count(knowledge.facts.length, "decision or rule", "decisions and rules"),
    knowledge.skills.length > 0 && count(knowledge.skills.length, "skill"),
    knowledge.notes > 0 && count(knowledge.notes, "note"),
  ].filter(Boolean);
  if (!parts.length) return null;
  return (
    <details className="rounded-md border bg-muted px-3 py-2 text-sm">
      <summary className="cursor-pointer text-muted-foreground">Agents are also given {parts.join(", ")} from dpaperwork</summary>
      <div className="mt-2 flex flex-col gap-2 text-xs">
        {knowledge.facts.length > 0 && (
          <ul className="list-disc pl-4">
            {knowledge.facts.map((f, i) => (
              <li key={i}>{f}</li>
            ))}
          </ul>
        )}
        {knowledge.skills.length > 0 && <p className="text-muted-foreground">Skills: {knowledge.skills.join(", ")}</p>}
      </div>
    </details>
  );
}

/** A correction worth keeping, sent for a person to accept in dpaperwork before it guides anyone. */
export function SuggestRule({ card }: { card: number }) {
  const [open, setOpen] = useState(false);
  const [rule, setRule] = useState("");
  const [busy, setBusy] = useState(false);

  if (!open) {
    return (
      <Button type="button" variant="ghost" size="sm" className="self-start" onClick={() => setOpen(true)}>
        Suggest a rule to dpaperwork
      </Button>
    );
  }
  return (
    <form
      className="flex flex-col gap-2"
      onSubmit={async (e) => {
        e.preventDefault();
        setBusy(true);
        try {
          await source.suggestRule(card, rule);
          toast.success("Sent to dpaperwork for review");
          setRule("");
          setOpen(false);
        } catch (err) {
          toast.error("The rule was not sent", { description: message(err) });
        } finally {
          setBusy(false);
        }
      }}
    >
      <Label htmlFor={`rule-${card}`}>What should be done this way next time?</Label>
      <Input id={`rule-${card}`} autoFocus value={rule} maxLength={480} onChange={(e) => setRule(e.target.value)} placeholder="Exports are CSV unless the client asks otherwise" />
      <div className="flex gap-2">
        <Button type="submit" size="sm" disabled={busy || !rule.trim()}>
          Suggest
        </Button>
        <Button type="button" variant="ghost" size="sm" onClick={() => setOpen(false)}>
          Cancel
        </Button>
      </div>
    </form>
  );
}
