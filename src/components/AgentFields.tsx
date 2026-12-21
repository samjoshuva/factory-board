import { useEffect, useState } from "react";
import { Input } from "@/components/ui/input";
import { Label } from "@/components/ui/label";
import { Select, SelectContent, SelectItem, SelectTrigger, SelectValue } from "@/components/ui/select";
import { ModelPicker } from "@/components/AgentPickers";
import { orchestrator, type AgentChoice } from "@/lib/engine";

const DEFAULT = "(default)";

/** Which agent does a piece of work, and on which model. Empty means the Codebase's own setting. */
export function AgentFields({ id, provider, model, onChange }: { id: string; provider: string; model: string; onChange: (pick: { provider: string; model: string }) => void }) {
  const [agents, setAgents] = useState<AgentChoice[]>([]);
  useEffect(() => void orchestrator.agents().then(setAgents, () => setAgents([])), []);
  // The models listed are the picked provider's; with none picked, those of the first one.
  const agent = agents.find((a) => a.id === provider) ?? agents[0];
  return (
    <div className="grid gap-4 sm:grid-cols-2">
      <div className="flex flex-col gap-1.5">
        <Label htmlFor={`${id}-provider`}>Provider</Label>
        <Select value={provider || DEFAULT} onValueChange={(v) => onChange({ provider: v === DEFAULT ? "" : v, model: "" })}>
          <SelectTrigger id={`${id}-provider`}>
            <SelectValue />
          </SelectTrigger>
          <SelectContent>
            <SelectItem value={DEFAULT}>Default</SelectItem>
            {agents.map((a) => (
              <SelectItem key={a.id} value={a.id}>
                {a.name}
                {!a.installed ? " (not installed)" : !a.signed_in ? " (not signed in)" : ""}
              </SelectItem>
            ))}
          </SelectContent>
        </Select>
      </div>
      <div className="flex flex-col gap-1.5">
        <Label htmlFor={`${id}-model`}>Model</Label>
        <ModelPicker id={`${id}-model`} agent={agent} value={model} onChange={(m) => onChange({ provider, model: m })}>
          <Input aria-label="Model name" value={model} onChange={(x) => onChange({ provider, model: x.target.value.trim() })} placeholder="The model's full name" />
        </ModelPicker>
        <p id={`${id}-model-help`} className="text-xs text-muted-foreground">Default is the model in the Codebase settings.</p>
      </div>
    </div>
  );
}

/** A pick in words, or null when everything is the default. */
export function pickSentence(pick: { provider?: string | null; model?: string | null } | null | undefined): string | null {
  const parts = [pick?.provider, pick?.model].filter(Boolean);
  return parts.length ? `Runs on ${parts.join(", ")}.` : null;
}
