import { Activity, PanelLeftClose, PanelLeftOpen, Search } from "lucide-react";
import { LogoMark } from "@/components/LogoMark";
import { Badge } from "@/components/ui/badge";
import { Button } from "@/components/ui/button";
import { IconButton } from "@/components/ui/icon-button";
import { Kbd } from "@/components/ui/kbd";
import { Tooltip, TooltipContent, TooltipTrigger } from "@/components/ui/tooltip";
import { clockOf } from "@/lib/age";
import { useBoard } from "@/lib/board";
import { useOrchestrator } from "@/lib/orchestrator";
import { repoName, useRepoFolder, useRepoSlug } from "@/lib/repoFolder";
import { openSettings } from "@/lib/route";
import { useUi } from "@/lib/ui";
import { useWindowButtons } from "@/lib/windowButtons";
import { cn } from "@/lib/utils";

/** What the Orchestrator is doing, in two or three words, on every page. */
function OrchestratorChip() {
  const { status } = useOrchestrator();
  const { kanban, review } = useBoard();
  const until = kanban?.usage.pause?.until;
  const { orchestratorOpen, toggleOrchestrator } = useUi();
  if (!status) return null;
  const asked = review?.questions?.length ?? 0;
  const state = status.status.state;
  const [dot, text] = asked
    ? ["bg-status-warning", asked === 1 ? "1 question for you" : `${asked} questions for you`]
    : !status.enabled
    ? ["bg-muted-foreground/50", "Orchestrator off"]
    : state === "working"
      ? ["bg-status-info", "Orchestrator working"]
      : state === "paused"
        ? ["bg-status-warning", until ? `Paused until ${clockOf(until)}` : "Paused"]
        : state === "stopped"
          ? ["bg-status-danger", "Orchestrator stopped"]
          : ["bg-status-success", "Orchestrator waiting"];
  return (
    <Tooltip>
      <TooltipTrigger asChild>
        <Button
          variant="ghost"
          size="sm"
          className={cn("h-7 gap-2 px-2 text-xs font-medium text-muted-foreground", asked > 0 && "border border-status-warning-border bg-status-warning-muted text-status-warning-fg", orchestratorOpen && "bg-accent")}
          aria-expanded={orchestratorOpen}
          onClick={toggleOrchestrator}
        >
          <span className={cn("size-2 rounded-full", dot)} aria-hidden />
          {text}
        </Button>
      </TooltipTrigger>
      <TooltipContent className="max-w-64 whitespace-normal">{(status.enabled && status.status.reason) || "Open the Orchestrator"}</TooltipContent>
    </Tooltip>
  );
}

/**
 * The window's own title bar, in place of the native one. On a Mac the real window buttons sit on its
 * left end (`titleBarStyle` in tauri.conf.json). Anything that is not a control drags the window.
 */
export function TitleBar() {
  const { sidebarCollapsed: collapsed, toggleSidebar, setPaletteOpen, activityOpen, toggleActivity } = useUi();
  const folder = useRepoFolder();
  const slug = useRepoSlug();
  const buttons = useWindowButtons();
  const project = slug.split("/").pop() || (folder ? repoName(folder) : "");
  return (
    <>
      <header
        data-tauri-drag-region="deep"
        className={cn("grid h-[var(--titlebar)] shrink-0 select-none grid-cols-[1fr_13rem_1fr] min-[1100px]:grid-cols-[1fr_24rem_1fr] items-center gap-3 pr-3", buttons ? "pl-[5.5rem]" : "pl-3")}
      >
        <div className="flex min-w-0 items-center gap-1">
          <IconButton dense label={collapsed ? "Expand sidebar" : "Collapse sidebar"} onClick={toggleSidebar}>
            {collapsed ? <PanelLeftOpen /> : <PanelLeftClose />}
          </IconButton>
          <span className="flex shrink-0 items-center gap-1.5 pl-1 text-sm font-semibold">
            <LogoMark className="size-4" />
            Factory
          </span>
          <Badge variant="outline" className="ml-1 shrink-0 px-2 font-medium text-muted-foreground">
            Beta
          </Badge>
          <span aria-hidden className="pl-1 text-muted-foreground/50">
            /
          </span>
          <Button variant="ghost" size="sm" className="h-7 min-w-0 px-1.5 text-sm font-medium text-muted-foreground" title={folder || undefined} onClick={() => openSettings("project")}>
            <span className="truncate">{project || "Connect a project"}</span>
          </Button>
        </div>
        <Button variant="outline" onClick={() => setPaletteOpen(true)} className="h-7 w-full justify-start gap-2 px-2.5 text-xs font-normal text-muted-foreground">
          <Search aria-hidden className="!size-3.5" />
          <span className="flex-1 truncate text-left">Say what needs doing, search or jump to</span>
          <Kbd>⌘K</Kbd>
        </Button>
        <div className="flex min-w-0 items-center justify-end gap-1">
          <IconButton dense label={activityOpen ? "Hide run activity" : "Show run activity"} shortcut="a" variant={activityOpen ? "secondary" : "ghost"} aria-pressed={activityOpen} onClick={toggleActivity}>
            <Activity />
          </IconButton>
          <OrchestratorChip />
        </div>
      </header>
      {/* Over an open dialog's dimming, so the window still moves. Dragging it does not close the dialog. */}
      <div
        aria-hidden
        data-tauri-drag-region
        className="pointer-events-auto fixed inset-x-0 top-0 z-[70] hidden h-[var(--titlebar)] [body[data-scroll-locked]_&]:block"
        onPointerDown={(e) => {
          if (!document.querySelector('[role="menu"],[role="listbox"]')) e.stopPropagation();
        }}
      />
    </>
  );
}
