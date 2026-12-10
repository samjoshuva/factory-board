import { FileCog,
  ChartColumnBig,
  Columns3,
  Factory,
  Inbox,
  Layers,
  Monitor,
  Moon,
  PanelLeftClose,
  PanelLeftOpen,
  Plug,
  Repeat2,
  Rows3,
  Search,
  StretchHorizontal,
  Sun,
  type LucideIcon,
} from "lucide-react";
import { Button } from "@/components/ui/button";
import { IconButton } from "@/components/ui/icon-button";
import { Kbd } from "@/components/ui/kbd";
import { SegmentedControl } from "@/components/ui/segmented";
import { Tooltip, TooltipContent, TooltipTrigger } from "@/components/ui/tooltip";
import { SyncRow } from "@/components/SyncRow";
import { useBoard } from "@/lib/board";
import { isDemo } from "@/lib/engine";
import { useGithubAuth } from "@/lib/useGithubAuth";
import { useDensity, type Density } from "@/lib/prefs";
import { repoName, useRepoFolder, useRepoSlug } from "@/lib/repoFolder";
import { navigate, useRoute, type View } from "@/lib/route";
import { useTheme, type ThemeChoice } from "@/lib/theme";
import { useUi } from "@/lib/ui";
import { cn } from "@/lib/utils";

interface NavItem {
  view: View;
  label: string;
  icon: LucideIcon;
  shortcut: string;
}

const GROUPS: { label: string; items: NavItem[] }[] = [
  { label: "Review", items: [{ view: "review", label: "Morning review", icon: Inbox, shortcut: "g r" }] },
  {
    label: "Board",
    items: [
      { view: "kanban", label: "Kanban", icon: Columns3, shortcut: "g k" },
      { view: "specs", label: "Specs", icon: Layers, shortcut: "g s" },
      { view: "activity", label: "Activity", icon: ChartColumnBig, shortcut: "g a" },
    ],
  },
  { label: "Improve", items: [{ view: "retro", label: "Retro", icon: Repeat2, shortcut: "g t" }] },
];

function NeedPill({ n, className }: { n: number; className?: string }) {
  if (n === 0) return null;
  return (
    <span
      aria-label={`${n} need you`}
      className={cn("inline-flex h-5 min-w-5 items-center justify-center rounded-full bg-destructive px-1.5 font-mono text-xs font-medium tabular-nums text-destructive-foreground", className)}
    >
      {n}
    </span>
  );
}

const THEME_OPTIONS = [
  { value: "light" as ThemeChoice, label: "Light", icon: <Sun className="size-3.5" />, iconOnly: true },
  { value: "dark" as ThemeChoice, label: "Dark", icon: <Moon className="size-3.5" />, iconOnly: true },
  { value: "system" as ThemeChoice, label: "System", icon: <Monitor className="size-3.5" />, iconOnly: true },
];

export function Sidebar() {
  const { view } = useRoute();
  const { review, specs } = useBoard();
  const { sidebarCollapsed: collapsed, toggleSidebar, setPaletteOpen, setConnectOpen, setConfigOpen } = useUi();
  const theme = useTheme();
  const [density, setDensity] = useDensity();
  const folder = useRepoFolder();
  const slug = useRepoSlug();
  const repoLabel = slug || (folder ? repoName(folder) : "");
  const auth = useGithubAuth();
  const need = review?.needs_you.length ?? 0;
  const counts: Partial<Record<View, number>> = { specs: specs?.length };

  const ThemeIcon = theme.choice === "light" ? Sun : theme.choice === "dark" ? Moon : Monitor;
  const nextThemeLabel = theme.choice === "light" ? "Switch to dark theme" : theme.choice === "dark" ? "Switch to system theme" : "Switch to light theme";

  return (
    <nav
      aria-label="Main"
      className={cn("flex shrink-0 flex-col gap-3 overflow-y-auto bg-canvas px-3 py-3", collapsed ? "w-[3.75rem] items-center" : "w-56")}
    >
      <div className={cn("flex items-center gap-2", collapsed ? "flex-col" : "px-1")}>
        <span className="flex size-8 shrink-0 items-center justify-center rounded-md bg-primary text-primary-foreground">
          <Factory className="size-4" aria-hidden />
        </span>
        {!collapsed && <span className="flex-1 truncate text-sm font-semibold">Factory Board</span>}
        <IconButton dense label={collapsed ? "Expand sidebar" : "Collapse sidebar"} onClick={toggleSidebar}>
          {collapsed ? <PanelLeftOpen /> : <PanelLeftClose />}
        </IconButton>
      </div>

      {collapsed ? (
        <IconButton label="Search" shortcut="⌘K" onClick={() => setPaletteOpen(true)} tooltipSide="right">
          <Search />
        </IconButton>
      ) : (
        <Button
          variant="outline"
          onClick={() => setPaletteOpen(true)}
          className="h-8 w-full justify-start gap-2 px-2.5 font-normal text-muted-foreground"
        >
          <Search aria-hidden />
          <span className="flex-1 text-left">Search or jump to</span>
          <Kbd>⌘K</Kbd>
        </Button>
      )}

      <div className={cn("flex flex-1 flex-col gap-4", collapsed && "items-center")}>
        {GROUPS.map((g) => (
          <div key={g.label} className={cn("flex flex-col gap-1", collapsed && "items-center")}>
            {!collapsed && (
              <h2 className="px-2 font-mono text-xs uppercase tracking-widest text-muted-foreground">{g.label}</h2>
            )}
            {g.items.map((item) => {
              const active = view === item.view;
              const count = item.view === "review" ? need : 0;
              const Icon = item.icon;
              const link = (
                <a
                  href={`#/${item.view}`}
                  aria-current={active ? "page" : undefined}
                  aria-label={collapsed ? `${item.label}${count ? `, ${count} need you` : ""}` : undefined}
                  onClick={(e) => {
                    if (e.metaKey || e.ctrlKey) return;
                    e.preventDefault();
                    navigate(item.view);
                  }}
                  className={cn(
                    "relative flex h-8 items-center gap-2 rounded-md text-sm font-medium transition-colors focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring",
                    collapsed ? "w-9 justify-center" : "px-2",
                    active ? "bg-card text-foreground shadow-card" : "text-muted-foreground hover:bg-accent hover:text-foreground",
                  )}
                >
                  <Icon className="size-4 shrink-0" aria-hidden />
                  {!collapsed && <span className="flex-1 truncate">{item.label}</span>}
                  {!collapsed && item.view === "review" && <NeedPill n={count} />}
                  {!collapsed && item.view === "specs" && counts.specs ? (
                    <span className="font-mono text-xs tabular-nums text-muted-foreground">{counts.specs}</span>
                  ) : null}
                  {collapsed && count > 0 && (
                    <span className="absolute -right-1 -top-1">
                      <NeedPill n={count} className="h-4 min-w-4 px-1 text-[0.625rem]" />
                    </span>
                  )}
                </a>
              );
              return (
                <Tooltip key={item.view}>
                  <TooltipTrigger asChild>{link}</TooltipTrigger>
                  <TooltipContent side="right">
                    {item.label}
                    <kbd className="ml-2 font-mono text-xs text-muted-foreground">{item.shortcut}</kbd>
                  </TooltipContent>
                </Tooltip>
              );
            })}
          </div>
        ))}
      </div>

      <div className={cn("flex flex-col gap-3", collapsed ? "items-center" : "px-1")}>
        {isDemo && (
          <span
            title="This is seeded sample data in your browser. Nothing is saved."
            className="inline-flex w-fit items-center rounded-full border border-dashed px-2 py-0.5 font-mono text-xs uppercase tracking-widest text-muted-foreground"
          >
            {collapsed ? "Demo" : "Demo data"}
          </span>
        )}
        {collapsed ? (
          <>
            <IconButton label={`${folder ? `Connected: ${repoLabel}` : "Connect a repo"}. ${auth.status?.summary ?? ""}`.trim()} tooltipSide="right" onClick={() => setConnectOpen(true)}>
              <span className="relative">
                <Plug />
                <span className={cn("absolute -right-0.5 -top-0.5 size-2 rounded-full", folder ? "bg-status-success" : "bg-muted-foreground")} aria-hidden />
              </span>
            </IconButton>
            {folder && (
              <IconButton label="Edit project file" tooltipSide="right" onClick={() => setConfigOpen(true)}>
                <FileCog />
              </IconButton>
            )}
            <SyncRow collapsed />
            <IconButton label={nextThemeLabel} tooltipSide="right" onClick={theme.next}>
              <ThemeIcon />
            </IconButton>
            <IconButton label={density === "compact" ? "Use comfortable density" : "Use compact density"} tooltipSide="right" onClick={() => setDensity(density === "compact" ? "comfortable" : "compact")}>
              {density === "compact" ? <Rows3 /> : <StretchHorizontal />}
            </IconButton>
          </>
        ) : (
          <>
            <Tooltip>
              <TooltipTrigger asChild>
            <Button variant="outline" onClick={() => setConnectOpen(true)} className="h-auto w-full justify-start gap-2 px-2.5 py-2 text-left">
              <Plug className="text-muted-foreground" aria-hidden />
              {folder ? (
                <span className="min-w-0 flex-1">
                  <span className="block truncate font-medium" title={folder}>{repoLabel}</span>
                  <span className="flex items-center gap-1.5 text-xs font-normal text-status-success-fg">
                    <span className="size-2 rounded-full bg-status-success" aria-hidden />
                    Connected
                  </span>
                </span>
              ) : (
                <span className="flex-1 font-medium">Connect a repo</span>
              )}
            </Button>
              </TooltipTrigger>
              <TooltipContent side="right">{auth.status?.summary ?? "GitHub sign-in status unknown"}</TooltipContent>
            </Tooltip>
            {folder && (
              <Button variant="ghost" size="sm" className="justify-start text-muted-foreground" onClick={() => setConfigOpen(true)}>
                <FileCog aria-hidden />
                Edit factory.toml
              </Button>
            )}
            <SyncRow collapsed={false} />
            <div className="flex items-center justify-between gap-2">
              <span className="font-mono text-xs uppercase tracking-widest text-muted-foreground">Theme</span>
              <SegmentedControl<ThemeChoice> label="Theme" value={theme.choice} onChange={theme.setChoice} options={THEME_OPTIONS} />
            </div>
            <div className="flex items-center justify-between gap-2">
              <span className="font-mono text-xs uppercase tracking-widest text-muted-foreground">Density</span>
              <SegmentedControl<Density>
                label="Density"
                value={density}
                onChange={setDensity}
                options={[
                  { value: "comfortable", label: "Comfortable", icon: <StretchHorizontal className="size-3.5" />, iconOnly: true },
                  { value: "compact", label: "Compact", icon: <Rows3 className="size-3.5" />, iconOnly: true },
                ]}
              />
            </div>
          </>
        )}
      </div>
    </nav>
  );
}
