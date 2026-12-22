import { useEffect, useState } from "react";
import { ChevronDown } from "lucide-react";
import { EFFORT_LABEL, modelName } from "@/components/AgentPickers";
import { Button } from "@/components/ui/button";
import {
  DropdownMenu,
  DropdownMenuContent,
  DropdownMenuItem,
  DropdownMenuLabel,
  DropdownMenuRadioGroup,
  DropdownMenuRadioItem,
  DropdownMenuSeparator,
  DropdownMenuSub,
  DropdownMenuSubContent,
  DropdownMenuSubTrigger,
  DropdownMenuTrigger,
} from "@/components/ui/dropdown-menu";
import { orchestrator, type AgentChoice, type Effort, type OrchestratorSettings, type OrchestratorState } from "@/lib/engine";
import { openSettings } from "@/lib/route";

const DEFAULT = "(default)";
/** Agent and model in one value. Neither holds a space. */
const pick = (agent: string, model: string) => `${agent} ${model}`;

/** Which provider, model and effort answers, beside the message box. The same choice as in Settings, from the next turn. */
export function ChatModel({ settings, disabled, choose }: { settings: OrchestratorSettings; disabled: boolean; choose: (act: () => Promise<OrchestratorState>) => void }) {
  const [agents, setAgents] = useState<AgentChoice[]>([]);
  const load = () => void orchestrator.agents().then(setAgents, () => undefined);
  useEffect(load, []);

  const agent = agents.find((a) => a.id === settings.agent);
  const model = settings.models[settings.agent] ?? "";
  const name = `${agent?.name ?? modelName(settings.agent)}, ${model ? modelName(model) : "default model"}`;

  const set = (value: string) => {
    const [id, chosen] = value.split(" ");
    choose(async () => {
      if (id !== settings.agent) await orchestrator.setAgent(id);
      return orchestrator.setModel(id, chosen === DEFAULT ? "" : chosen);
    });
  };

  return (
    <DropdownMenu onOpenChange={(open) => open && load()}>
      <DropdownMenuTrigger asChild>
        <Button type="button" size="sm" variant="ghost" className="-ml-1 max-w-full px-2 text-xs font-normal" disabled={disabled} aria-label={`Provider and model: ${name}`}>
          <span className="truncate">{name}</span>
          <ChevronDown aria-hidden />
        </Button>
      </DropdownMenuTrigger>
      <DropdownMenuContent align="start" className="w-60">
        <DropdownMenuRadioGroup value={pick(settings.agent, model || DEFAULT)} onValueChange={set}>
          {agents.map((a) => {
            const ready = a.installed && a.signed_in;
            // A name typed in Settings is not in the provider's own list.
            const typed = settings.models[a.id];
            const models = typed && !a.models.includes(typed) ? [...a.models, typed] : a.models;
            return (
              <div key={a.id} role="group" aria-label={a.name}>
                <DropdownMenuLabel>
                  {a.name}
                  {!ready && <span className="font-normal text-muted-foreground">{a.installed ? ", not signed in" : ", not installed"}</span>}
                </DropdownMenuLabel>
                {[DEFAULT, ...models].map((m) => (
                  <DropdownMenuRadioItem key={m} value={pick(a.id, m)} disabled={!ready}>
                    {m === DEFAULT ? "Default model" : modelName(m)}
                  </DropdownMenuRadioItem>
                ))}
              </div>
            );
          })}
        </DropdownMenuRadioGroup>
        {agent && agent.efforts.length > 0 && (
          <>
            <DropdownMenuSeparator />
            <DropdownMenuSub>
              <DropdownMenuSubTrigger>Effort: {settings.effort ? EFFORT_LABEL[settings.effort] : "Default"}</DropdownMenuSubTrigger>
              <DropdownMenuSubContent>
                <DropdownMenuRadioGroup value={settings.effort ?? DEFAULT} onValueChange={(e) => choose(() => orchestrator.setEffort(e === DEFAULT ? null : (e as Effort)))}>
                  <DropdownMenuRadioItem value={DEFAULT}>Default</DropdownMenuRadioItem>
                  {agent.efforts.map((e) => (
                    <DropdownMenuRadioItem key={e} value={e}>
                      {EFFORT_LABEL[e]}
                    </DropdownMenuRadioItem>
                  ))}
                </DropdownMenuRadioGroup>
              </DropdownMenuSubContent>
            </DropdownMenuSub>
          </>
        )}
        <DropdownMenuSeparator />
        <DropdownMenuItem onSelect={() => openSettings("orchestrator")}>Another model or a spending limit</DropdownMenuItem>
      </DropdownMenuContent>
    </DropdownMenu>
  );
}
