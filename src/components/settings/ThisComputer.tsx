import { useEffect, useState } from "react";
import { Download, Loader2, RefreshCw } from "lucide-react";
import { toast } from "sonner";
import { Button } from "@/components/ui/button";
import { agentState } from "@/components/settings/OrchestratorSettings";
import { SettingsGroup, SettingsSection } from "@/components/settings/SettingsSection";
import { installLabel, runUpdate } from "@/components/UpdateNotice";
import { agoOf } from "@/lib/age";
import { browser, onBrowserStatus, orchestrator, updates, type AgentChoice, type BrowserInfo } from "@/lib/engine";
import { message } from "@/lib/message";
import { useUpdates } from "@/lib/useUpdates";

/** The browser the board takes screenshots with: whether it is there, and the one-time download. */
function ScreenshotBrowser() {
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
    <SettingsGroup title="Screenshot browser" id="computer-browser">
      <div className="flex flex-wrap items-center gap-3">
        <p aria-live="polite" className="font-mono text-xs uppercase tracking-widest text-muted-foreground">
          {state}
        </p>
        {info && !info.installed && (
          <Button size="sm" variant="outline" disabled={info.installing} onClick={() => void install()}>
            {info.installing ? <Loader2 className="animate-spin motion-reduce:animate-none" /> : <Download />}
            Install
          </Button>
        )}
      </div>
      {info?.error && <p className="text-sm text-status-danger-fg">{info.error}</p>}
      <p className="max-w-[65ch] text-sm text-muted-foreground">
        Proof screenshots are taken by a headless Chrome for Testing that the board downloads once (about 150 MB) into its own data folder. It opens only localhost pages that a project's recipe names.
        {info?.installed && info.path ? ` Kept at ${info.path}.` : ""}
      </p>
    </SettingsGroup>
  );
}

/** The app's own version, when it last looked for a newer one, and the button to look now. */
function AppUpdates() {
  const view = useUpdates();
  const checking = view?.phase === "checking";
  const busy = view != null && view.phase !== "idle";
  const available = view?.available;
  const state = !view
    ? "Checking"
    : view.phase === "waiting"
      ? `Version ${available?.version} is ready: restarts after the current work finishes`
      : view.phase === "downloading"
        ? `Downloading ${available?.version}`
        : view.phase === "restarting"
          ? "Restarting"
          : available
            ? `Version ${available.version} is out`
            : "Up to date";
  return (
    <SettingsGroup title="Factory updates" id="computer-updates">
      <div className="flex flex-wrap items-center gap-3">
        <p aria-live="polite" className="font-mono text-xs uppercase tracking-widest text-muted-foreground">
          {state}
        </p>
        <Button size="sm" variant="outline" disabled={!view || busy} onClick={() => void runUpdate(() => updates.check(), "Could not check")}>
          {checking ? <Loader2 className="animate-spin motion-reduce:animate-none" /> : <RefreshCw />}
          Check now
        </Button>
        {view && available && view.phase === "idle" && (
          <Button size="sm" onClick={() => void runUpdate(() => updates.install(), "Could not start the update")}>
            <Download />
            {installLabel(view)}
          </Button>
        )}
      </div>
      {view?.error && <p className="text-sm text-status-danger-fg">{view.error}</p>}
      <p className="max-w-[65ch] text-sm text-muted-foreground">
        {view ? `You have version ${view.current}. ` : ""}
        {view?.last_checked ? `Last checked ${agoOf(view.last_checked)}.` : "Not checked yet."} Factory looks at the public release at launch and about once a day, needs no GitHub sign-in, and never restarts while a build, a Proving run or the Orchestrator is working.
      </p>
    </SettingsGroup>
  );
}

/** What has to be on this computer: the agent that does the work, and the browser that proves it. */
export function ThisComputer() {
  const [agents, setAgents] = useState<AgentChoice[] | null>(null);
  useEffect(() => {
    let live = true;
    // Read again on return: signing in happens in a terminal.
    const read = () => void orchestrator.agents().then((a) => live && setAgents(a), () => live && setAgents([]));
    read();
    window.addEventListener("focus", read);
    return () => {
      live = false;
      window.removeEventListener("focus", read);
    };
  }, []);

  return (
    <SettingsSection title="Claude Code and browser" intro="What has to be on this computer, and the version of Factory itself. The board installs no agent and never signs in for you.">
      <SettingsGroup title="Agents" id="computer-agents">
        {!agents ? (
          <p role="status" className="text-sm text-muted-foreground">Checking</p>
        ) : (
          <ul className="flex flex-col gap-2">
            {agents.map((a) => (
              <li key={a.id} className="flex flex-wrap items-center gap-3 rounded-md border bg-card px-3 py-2.5 text-sm shadow-card">
                <span className={`size-2 shrink-0 rounded-full ${a.installed && a.signed_in ? "bg-status-success" : "bg-muted-foreground"}`} aria-hidden />
                <span className="flex-1 font-medium">{a.name}</span>
                <span className="font-mono text-xs uppercase tracking-widest text-muted-foreground">{agentState(a)}</span>
              </li>
            ))}
          </ul>
        )}
        <p className="max-w-[65ch] text-sm text-muted-foreground">
          To sign in to Claude Code, run <code className="font-mono text-xs">claude</code> in a terminal, then come back to this window.
        </p>
      </SettingsGroup>
      <ScreenshotBrowser />
      <AppUpdates />
    </SettingsSection>
  );
}
