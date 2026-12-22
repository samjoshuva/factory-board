import { useEffect, useRef, useState, type ReactNode } from "react";
import { Select, SelectContent, SelectItem, SelectTrigger, SelectValue } from "@/components/ui/select";
import type { AgentChoice, Effort } from "@/lib/engine";

/** A select cannot hold an empty value, so these stand in. No model or effort is called this. */
const DEFAULT = "(default)";
const OTHER = "(other)";

export const EFFORT_LABEL: Record<Effort, string> = { low: "Low", medium: "Medium", high: "High", xhigh: "Extra high", max: "Max" };

export const modelName = (name: string) => name.charAt(0).toUpperCase() + name.slice(1);

/** The agent's models by name, its own default, or any other name typed in `children`. */
export function ModelPicker({ id, agent, value, onChange, children }: { id: string; agent: AgentChoice | undefined; value: string; onChange: (model: string) => void; children: ReactNode }) {
  const [typing, setTyping] = useState(false);
  // While a name is being typed the box stays, also when it is cleared or matches a listed one.
  const inside = useRef(false);
  useEffect(() => {
    if (!inside.current) setTyping(false);
  }, [value]);
  const models = agent?.models ?? [];
  const other = typing || (value !== "" && !models.includes(value));
  return (
    <div className="flex flex-col gap-2">
      <Select
        value={other ? OTHER : value || DEFAULT}
        onValueChange={(next) => {
          setTyping(next === OTHER);
          if (next !== OTHER) onChange(next === DEFAULT ? "" : next);
        }}
      >
        <SelectTrigger id={id} aria-describedby={`${id}-help`}>
          <SelectValue />
        </SelectTrigger>
        <SelectContent>
          <SelectItem value={DEFAULT}>Default</SelectItem>
          {models.map((m) => (
            <SelectItem key={m} value={m}>
              {modelName(m)}
            </SelectItem>
          ))}
          <SelectItem value={OTHER}>Another model</SelectItem>
        </SelectContent>
      </Select>
      {other && (
        <div
          onFocus={() => {
            inside.current = true;
            setTyping(true);
          }}
          onBlur={() => {
            inside.current = false;
          }}
        >
          {children}
        </div>
      )}
    </div>
  );
}

/** How hard the agent thinks, or its own default. */
export function EffortPicker({ id, agent, value, onChange }: { id: string; agent: AgentChoice | undefined; value: Effort | null; onChange: (effort: Effort | null) => void }) {
  // A saved level shows even before the agent's own list has been read.
  const efforts = agent?.efforts ?? (value ? [value] : []);
  return (
    <Select value={value ?? DEFAULT} onValueChange={(next) => onChange(next === DEFAULT ? null : (next as Effort))}>
      <SelectTrigger id={id} aria-describedby={`${id}-help`}>
        <SelectValue />
      </SelectTrigger>
      <SelectContent>
        <SelectItem value={DEFAULT}>Default</SelectItem>
        {efforts.map((e) => (
          <SelectItem key={e} value={e}>
            {EFFORT_LABEL[e]}
          </SelectItem>
        ))}
      </SelectContent>
    </Select>
  );
}
