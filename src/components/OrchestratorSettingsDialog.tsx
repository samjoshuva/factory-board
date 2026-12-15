import { useCallback, useEffect, useState, type ReactNode } from "react";
import { toast } from "sonner";
import { EffortPicker, ModelPicker } from "@/components/AgentPickers";
import { Button } from "@/components/ui/button";
import { Dialog, DialogContent, DialogDescription, DialogHeader, DialogTitle, DialogTrigger } from "@/components/ui/dialog";
import { Input } from "@/components/ui/input";
import { Label } from "@/components/ui/label";
import { Select, SelectContent, SelectItem, SelectTrigger, SelectValue } from "@/components/ui/select";
import { Download, Loader2 } from "lucide-react";
import { browser, onBrowserStatus, orchestrator, type AgentChoice, type BrowserInfo, type OrchestratorState } from "@/lib/engine";

const message = (e: unknown) => (e instanceof Error ? e.message : String(e));

const agentState = (a: AgentChoice) => (!a.installed ? "Not installed" : !a.signed_in ? "Not signed in" : "Installed and signed in");

/** The browser the board takes screenshots with: whether it is there, and the one-time download. */
function BrowserSection() {
  const [info, setInfo] = useState<BrowserInfo | null>(null);

  useEffect(() => {
    let live = true;
    browser.status().then((s) => live && setInfo(s), () => {});
    const off = onBrowserStatus((s) => live && setInfo(s));
    return () => {
      live = false;
      off();
    };
  }, []);

  const install = async () => {
    try {
      setInfo(await browser.install());
    } catch (e) {
      toast.error("Could not start the download", { description: message(e) });
    }
  };

  const state = !info ? "Checking" : info.installing ? "Downloading" : info.installed ? `Installed ${info.version ?? ""}`.trim() : "Not installed";
  return (
    <div className="flex flex-col gap-2 border-t pt-4">
      <Label>Screenshot browser</Label>
      <div className="flex items-center justify-between gap-2">
        <p aria-live="polite" className="font-mono text-xs uppercase tracking-widest text-muted-foreground">
          {state}
        </p>
        {info && !info.installed && (
          <Button size="sm" variant="outline" disabled={info.installing} onClick={() => void install()}>
            {info.installing ? <Loader2 className="animate-spin" /> : <Download />}
            Install
          </Button>
        )}
      </div>
      {info?.error && <p className="text-sm text-destructive">{info.error}</p>}
      <p className="text-sm text-muted-foreground">
        Proof screenshots are taken by a headless Chrome for Testing that the board downloads once (about 150 MB) into its own data folder. It opens only localhost pages that a project's recipe names.
        {info?.installed && info.path ? ` Kept at ${info.path}.` : ""}
      </p>
    </div>
  );
}

/** App-level settings for the Orchestrator: which agent it runs on, which model and how hard it thinks. Workers are not affected. */
export function OrchestratorSettingsDialog({ children }: { children: ReactNode }) {
  const [open, setOpen] = useState(false);
  const [state, setState] = useState<OrchestratorState | null>(null);
  const [agents, setAgents] = useState<AgentChoice[]>([]);
  const [typed, setTyped] = useState("");
  const [limitText, setLimitText] = useState("");

  const agentId = state?.settings.agent ?? "";
  const chosen = state?.settings.models[agentId] ?? "";
  const agent = agents.find((a) => a.id === agentId);

  const load = useCallback(async () => {
    try {
      const [s, a] = await Promise.all([orchestrator.status(), orchestrator.agents()]);
      setState(s);
      setAgents(a);
      setTyped(s.settings.models[s.settings.agent] ?? "");
      setLimitText(s.settings.daily_limit_usd?.toString() ?? "");
    } catch (e) {
      toast.error("Could not read the Orchestrator settings", { description: message(e) });
    }
  }, []);

  useEffect(() => {
    if (open) void load();
  }, [open, load]);

  const change = async (act: () => Promise<OrchestratorState>, failed: string) => {
    try {
      const s = await act();
      setState(s);
      setTyped(s.settings.models[s.settings.agent] ?? "");
      setLimitText(s.settings.daily_limit_usd?.toString() ?? "");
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

  return (
    <Dialog open={open} onOpenChange={setOpen}>
      <DialogTrigger asChild>{children}</DialogTrigger>
      <DialogContent className="max-h-[85vh] overflow-y-auto">
        <DialogHeader>
          <DialogTitle>Orchestrator settings</DialogTitle>
          <DialogDescription>
            These apply to the Orchestrator only, from its next wake. Workers use the ones in Project settings, under Agent and model.
          </DialogDescription>
        </DialogHeader>
        <div className="flex flex-col gap-4">
          <div className="flex flex-col gap-2">
            <Label htmlFor="orchestrator-agent">Agent</Label>
            <Select value={agentId} onValueChange={(id) => void change(() => orchestrator.setAgent(id), "Could not set the agent")}>
              <SelectTrigger id="orchestrator-agent">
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
            <ModelPicker key={`${open}-${agentId}`} id="orchestrator-model" agent={agent} value={chosen} onChange={(m) => void setModel(m)}>
              <form
                className="flex gap-2"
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
            <p id="orchestrator-model-help" className="text-sm text-muted-foreground">
              Default uses the agent's own default. The choice is kept for each agent.
            </p>
          </div>
          {(!agent || agent.efforts.length > 0) && (
            <div className="flex flex-col gap-2">
              <Label htmlFor="orchestrator-effort">Effort</Label>
              <EffortPicker id="orchestrator-effort" agent={agent} value={state?.settings.effort ?? null} onChange={(e) => void change(() => orchestrator.setEffort(e), "Could not set the effort")} />
              <p id="orchestrator-effort-help" className="text-sm text-muted-foreground">
                How hard it thinks before it acts. Higher is slower and uses more of your limit.
              </p>
            </div>
          )}
          <div className="flex flex-col gap-2">
            <Label htmlFor="orchestrator-limit">Daily spend limit (dollars)</Label>
            <form
              className="flex gap-2"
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
            <p className="text-sm text-muted-foreground">
              Counts the Orchestrator's own runs only, not the Workers'. When it is reached the Orchestrator stops and says so, and it runs again the next day (UTC) without you resetting anything.
            </p>
          </div>
          <BrowserSection />
        </div>
      </DialogContent>
    </Dialog>
  );
}
