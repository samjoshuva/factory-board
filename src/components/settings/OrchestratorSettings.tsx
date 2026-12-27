import { useCallback, useEffect, useState } from "react";
import { ArrowRight, NotebookPen } from "lucide-react";
import { toast } from "sonner";
import { Button } from "@/components/ui/button";
import { Input } from "@/components/ui/input";
import { Label } from "@/components/ui/label";
import { Select, SelectContent, SelectItem, SelectTrigger, SelectValue } from "@/components/ui/select";
import { Switch } from "@/components/ui/switch";
import { EffortPicker, ModelPicker } from "@/components/AgentPickers";
import { OrchestratorInstructionsDialog } from "@/components/OrchestratorInstructionsDialog";
import { openProjectFileAt } from "@/components/ProjectSettingsView";
import { SettingsGroup, SettingsSection } from "@/components/settings/SettingsSection";
import { orchestrator, type AgentChoice, type OrchestratorState } from "@/lib/engine";
import { message } from "@/lib/message";
import { useOrchestrator } from "@/lib/orchestrator";

export const agentState = (a: AgentChoice) => (!a.installed ? "Not installed" : !a.signed_in ? "Not signed in" : "Installed and signed in");

/** The Orchestrator: whether it is on, which agent, model and effort it runs on, what it may spend, and its instructions. Workers are not affected. */
export function OrchestratorSettings() {
  const live = useOrchestrator();
  const [state, setState] = useState<OrchestratorState | null>(null);
  const [agents, setAgents] = useState<AgentChoice[]>([]);
  const [typed, setTyped] = useState("");
  const [limitText, setLimitText] = useState("");

  const agentId = state?.settings.agent ?? "";
  const chosen = state?.settings.models[agentId] ?? "";
  const agent = agents.find((a) => a.id === agentId);

  const show = (s: OrchestratorState) => {
    setState(s);
    setTyped(s.settings.models[s.settings.agent] ?? "");
    setLimitText(s.settings.daily_limit_usd?.toString() ?? "");
  };

  const load = useCallback(async () => {
    try {
      const [s, a] = await Promise.all([orchestrator.status(), orchestrator.agents()]);
      show(s);
      setAgents(a);
    } catch (e) {
      toast.error("Could not read the Orchestrator settings", { description: message(e) });
    }
  }, []);

  useEffect(() => {
    void load();
  }, [load]);

  const change = async (act: () => Promise<OrchestratorState>, failed: string) => {
    try {
      show(await act());
    } catch (e) {
      toast.error(failed, { description: message(e) });
    }
  };

  const setModel = (model: string) => change(() => orchestrator.setModel(agentId, model), "Could not set the model");

  const savedLimit = state?.settings.daily_limit_usd?.toString() ?? "";
  const saveLimit = () => {
    const text = limitText.trim();
    const usd = text === "" ? null : Number(text);
    if (usd !== null && !(usd > 0)) {
      toast.error("Could not set the limit", { description: "Type an amount in dollars more than zero, or clear it for no limit." });
      return;
    }
    void change(() => orchestrator.setLimit(usd), "Could not set the limit");
  };

  const on = live.status?.enabled ?? false;

  return (
    <SettingsSection
      title="Orchestrator"
      intro="An agent that directs the board: it drafts plans, starts a Worker on each ready card, runs the Checks and sends failures back. It never approves, merges or completes your tasks. Each look is a paid model run. These settings apply to the Orchestrator only, from its next wake; Workers use the ones in Project settings, under Agent and model."
    >
      <SettingsGroup title="Switch" id="orch-switch">
        <label className="flex w-fit cursor-pointer items-center gap-3 text-sm">
          <Switch checked={on} disabled={live.status === null || live.busy} onCheckedChange={live.set} aria-label="Orchestrator" />
          <span className="font-medium">{on ? "On" : "Off"}</span>
        </label>
        <p className="max-w-[65ch] text-sm text-muted-foreground">Off until you turn it on. The same switch is in the Orchestrator panel, opened from the title bar.</p>
      </SettingsGroup>

      <SettingsGroup title="Agent and model" id="orch-agent">
        <div className="flex flex-col gap-2">
          <Label htmlFor="orchestrator-agent">Agent</Label>
          <Select value={agentId} onValueChange={(id) => void change(() => orchestrator.setAgent(id), "Could not set the agent")}>
            <SelectTrigger id="orchestrator-agent" className="max-w-sm">
              <SelectValue placeholder="Choose an agent" />
            </SelectTrigger>
            <SelectContent>
              {agents.map((a) => (
                <SelectItem key={a.id} value={a.id}>
                  {a.name}
                </SelectItem>
              ))}
            </SelectContent>
          </Select>
          {agent && (
            <p aria-live="polite" className="font-mono text-xs uppercase tracking-widest text-muted-foreground">
              {agentState(agent)}
            </p>
          )}
        </div>
        <div className="flex flex-col gap-2">
          <Label htmlFor="orchestrator-model">Model</Label>
          <ModelPicker id="orchestrator-model" agent={agent} value={chosen} onChange={(m) => void setModel(m)}>
            <form
              className="flex max-w-sm gap-2"
              onSubmit={(e) => {
                e.preventDefault();
                void setModel(typed);
              }}
            >
              <Input aria-label="Model name" value={typed} placeholder="The name as the agent spells it" onChange={(e) => setTyped(e.target.value)} autoComplete="off" spellCheck={false} />
              <Button type="submit" variant="outline" disabled={typed.trim() === "" || typed.trim() === chosen}>
                Save
              </Button>
            </form>
          </ModelPicker>
          <p className="max-w-[65ch] text-sm text-muted-foreground">Default uses the agent&rsquo;s own default. The choice is kept for each agent.</p>
        </div>
        {(!agent || agent.efforts.length > 0) && (
          <div className="flex flex-col gap-2">
            <Label htmlFor="orchestrator-effort">Effort</Label>
            <EffortPicker id="orchestrator-effort" agent={agent} value={state?.settings.effort ?? null} onChange={(e) => void change(() => orchestrator.setEffort(e), "Could not set the effort")} />
            <p className="max-w-[65ch] text-sm text-muted-foreground">How hard it thinks before it acts. Higher is slower and uses more of your limit.</p>
          </div>
        )}
      </SettingsGroup>

      <SettingsGroup title="Spending" id="orch-limit">
        <div className="flex flex-col gap-2">
          <Label htmlFor="orchestrator-limit">Daily spend limit (dollars)</Label>
          <form
            className="flex max-w-sm gap-2"
            onSubmit={(e) => {
              e.preventDefault();
              saveLimit();
            }}
          >
            <Input id="orchestrator-limit" inputMode="decimal" value={limitText} placeholder="No limit" onChange={(e) => setLimitText(e.target.value)} autoComplete="off" />
            <Button type="submit" variant="outline" disabled={limitText.trim() === savedLimit}>
              Save
            </Button>
          </form>
          <p className="max-w-[65ch] text-sm text-muted-foreground">
            Counts the Orchestrator&rsquo;s own runs only, not the Workers&rsquo;. When it is reached the Orchestrator stops and says so, and it runs again the next day (UTC) without you resetting anything. Workers are capped by the limits in the project file.
          </p>
        </div>
      </SettingsGroup>

      <SettingsGroup title="How it works in this Project" id="orch-project">
        <p className="max-w-[65ch] text-sm text-muted-foreground">
          Instructions say how to run each kind of work; they guide the Orchestrator and never widen what it may do. How far it goes on its own, such as opening a draft pull request, is set in the project file.
        </p>
        <div className="flex flex-wrap gap-2">
          <OrchestratorInstructionsDialog>
            <Button variant="outline">
              <NotebookPen aria-hidden /> Instructions
            </Button>
          </OrchestratorInstructionsDialog>
          <Button variant="ghost" onClick={() => openProjectFileAt("autopilot")}>
            What it may do on its own <ArrowRight aria-hidden />
          </Button>
        </div>
      </SettingsGroup>
    </SettingsSection>
  );
}
