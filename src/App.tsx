import { useEffect } from "react";
import { ActivityView } from "@/components/ActivityView";
import { CardDialog } from "@/components/CardDialog";
import { CommandPalette } from "@/components/CommandPalette";
import { HowYouWorkView } from "@/components/HowYouWorkView";
import { SettingsView } from "@/components/settings/SettingsView";
import { Kanban } from "@/components/Kanban";
import { MorningReview } from "@/components/MorningReview";
import { RetroView } from "@/components/RetroView";
import { ImportFilterPanel } from "@/components/ImportFilterPanel";
import { OrchestratorPanel } from "@/components/OrchestratorPanel";
import { RunActivity } from "@/components/RunActivity";
import { ShortcutSheet } from "@/components/ShortcutSheet";
import { Sidebar } from "@/components/Sidebar";
import { TitleBar } from "@/components/TitleBar";
import { SyncBanner } from "@/components/SyncBanner";
import { UpdateNotice } from "@/components/UpdateNotice";
import { UsageBanner } from "@/components/UsageBanner";
import { SpecsView } from "@/components/SpecsView";
import { WorkflowProblem } from "@/components/WorkflowProblem";
import { Button } from "@/components/ui/button";
import { Toaster } from "@/components/ui/sonner";
import { AppTooltipProvider } from "@/components/ui/tooltip";
import { NeedsYouNotices } from "@/lib/needsYou";
import { BoardProvider } from "@/lib/board";
import { engine } from "@/lib/engine";
import { readRepoFolder } from "@/lib/repoFolder";
import { useRoute } from "@/lib/route";
import { useTheme } from "@/lib/theme";
import { UiProvider, useUi } from "@/lib/ui";

/** The clock: every ten minutes, ask the engine to start the fortnightly Retro if one is due. */
function useRetroClock() {
  useEffect(() => {
    const tick = () => {
      const repo = readRepoFolder();
      if (repo) void engine.runRetro(repo, true).catch(() => undefined);
    };
    tick();
    const timer = setInterval(tick, 10 * 60 * 1000);
    return () => clearInterval(timer);
  }, []);
}

function Shell() {
  const { view } = useRoute();
  const { activityOpen, orchestratorOpen } = useUi();
  const theme = useTheme();
  useRetroClock();
  // Pages swap at once: no transition wrapper around the view.
  return (
    <div className="flex h-screen flex-col bg-canvas text-foreground">
      {/* A button, not an anchor: the address holds the route. */}
      <Button
        variant="outline"
        className="sr-only focus:not-sr-only focus:absolute focus:left-24 focus:top-1 focus:z-50"
        onClick={() => document.getElementById("main")?.focus()}
      >
        Skip to content
      </Button>
      <TitleBar />
      <div className="flex min-h-0 flex-1">
        <Sidebar />
        <div className="flex min-w-0 flex-1 gap-2 pb-2 pr-2">
          <main id="main" tabIndex={-1} className="flex min-w-0 flex-1 flex-col overflow-hidden rounded-xl border bg-background shadow-card">
            <SyncBanner />
            <UsageBanner />
            <UpdateNotice />
            <WorkflowProblem />
            {view === "review" && <MorningReview />}
            {view === "kanban" && <Kanban />}
            {view === "specs" && <SpecsView />}
            {view === "activity" && <ActivityView />}
            {view === "retro" && <RetroView />}
            {view === "settings" && <SettingsView />}
            {view === "workflows" && <HowYouWorkView />}
          </main>
          {activityOpen && <RunActivity />}
          {orchestratorOpen && <OrchestratorPanel />}
        </div>
      </div>
      <CardDialog />
      <CommandPalette />
      <ShortcutSheet />
      <Toaster theme={theme.resolved} />
    </div>
  );
}

export function App() {
  return (
    <AppTooltipProvider>
      <BoardProvider>
        <UiProvider>
          <NeedsYouNotices />
          <Shell />
        </UiProvider>
      </BoardProvider>
    </AppTooltipProvider>
  );
}
