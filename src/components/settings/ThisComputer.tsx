import { useEffect, useState } from "react";
import { Download, Loader2 } from "lucide-react";
import { toast } from "sonner";
import { Button } from "@/components/ui/button";
import { agentState } from "@/components/settings/OrchestratorSettings";
import { SettingsGroup, SettingsSection } from "@/components/settings/SettingsSection";
import { browser, onBrowserStatus, orchestrator, updater, type AgentChoice, type BrowserInfo } from "@/lib/engine";
import { message } from "@/lib/message";
import { checkForUpdate, useUpdate } from "@/lib/update";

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

/** This app's version, and the newer one on the website. */
function AppVersion() {
  const info = useUpdate();
  const [busy, setBusy] = useState<"checking" | "installing" | null>(null);

  const check = async () => {
    setBusy("checking");
    try {
      if (!(await checkForUpdate()).available) toast.success("Factory is up to date");
    } catch (e) {
      toast.error("Could not check for updates", { description: message(e) });
    }
    setBusy(null);
  };

  const install = async () => {
    setBusy("installing");
    try {
      await updater.install();
    } catch (e) {
      toast.error("Could not install the update", { description: message(e) });
      setBusy(null);
    }
  };

  return (
    <SettingsGroup title="Factory" id="computer-version">
      <div className="flex flex-wrap items-center gap-3">
        <p aria-live="polite" className="font-mono text-xs uppercase tracking-widest text-muted-foreground">
          {info ? `Version ${info.current}` : "Version unknown"}
          {info?.available ? `, ${info.available} is out` : ""}
        </p>
        {info?.available ? (
          <Button size="sm" disabled={busy !== null} onClick={() => void install()}>
            {busy === "installing" ? <Loader2 className="animate-spin motion-reduce:animate-none" /> : <Download />}
            {busy === "installing" ? "Downloading" : "Install and restart"}
          </Button>
        ) : (
          <Button size="sm" variant="outline" disabled={busy !== null} onClick={() => void check()}>
            {busy === "checking" && <Loader2 className="animate-spin motion-reduce:animate-none" />}
            Check for updates
          </Button>
        )}
      </div>
      {info?.available && info.notes && <p className="max-w-[65ch] whitespace-pre-line text-sm">{info.notes}</p>}
      <p className="max-w-[65ch] text-sm text-muted-foreground">
        Factory looks at its website for a newer build and installs it only when you press the button. Your board stays. It waits while a card is running, and macOS may ask for folder access again afterwards.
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
    <SettingsSection title="Claude Code and browser" intro="What has to be on this computer. The board installs no agent and never signs in for you.">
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
      <AppVersion />
    </SettingsSection>
  );
}
