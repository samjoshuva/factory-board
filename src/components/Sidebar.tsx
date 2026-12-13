import {
  CircleHelp,
  Ellipsis,
  ChartColumnBig,
  Columns3,
  Inbox,
  Layers,
  Monitor,
  Moon,
  PanelLeftClose,
  PanelLeftOpen,
 
  BookOpenText,
  Repeat2,
  Search,
  FileCog,
  Workflow,
  Sun,
  type LucideIcon,
} from "lucide-react";
import { LogoMark } from "@/components/LogoMark";
import { Button } from "@/components/ui/button";
import { IconButton } from "@/components/ui/icon-button";
import { Kbd } from "@/components/ui/kbd";
import { SegmentedControl } from "@/components/ui/segmented";
import { Tooltip, TooltipContent, TooltipTrigger } from "@/components/ui/tooltip";
import { RepoCard } from "@/components/RepoCard";
import { useBoard } from "@/lib/board";
import { usePref } from "@/lib/prefs";
import { isDemo } from "@/lib/engine";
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

/** The three pages a day's work needs. */
const MAIN: NavItem[] = [
  { view: "review", label: "Morning review", icon: Inbox, shortcut: "g r" },
  { view: "kanban", label: "Kanban", icon: Columns3, shortcut: "g k" },
  { view: "workflows", label: "How you work", icon: Workflow, shortcut: "g w" },
];

/** Looked at now and then, so they wait behind "More". */
const MORE: NavItem[] = [
  { view: "activity", label: "Activity", icon: ChartColumnBig, shortcut: "g a" },
  { view: "specs", label: "Specs", icon: Layers, shortcut: "g s" },
  { view: "retro", label: "Retro", icon: Repeat2, shortcut: "g t" },
  { view: "skills", label: "Skills", icon: BookOpenText, shortcut: "g l" },
  { view: "project", label: "Project settings", icon: FileCog, shortcut: "g p" },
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
  // Specs come from parent issues: a project with none has no use for the page.
  const hasSpecs = (useBoard().specs?.length ?? 0) > 0;
  const { view } = useRoute();
  const { review, specs } = useBoard();
  const { sidebarCollapsed: collapsed, toggleSidebar, setPaletteOpen, setSheetOpen } = useUi();
  const theme = useTheme();
  const [more, setMore] = usePref<"open" | "closed">("sidebar.more", "closed", ["open", "closed"]);
  // The page you are on is never hidden.
  const showMore = more === "open" || MORE.some((item) => item.view === view);
  const need = review?.needs_you.length ?? 0;
  const counts: Partial<Record<View, number>> = { specs: specs?.length };

  const ThemeIcon = theme.choice === "light" ? Sun : theme.choice === "dark" ? Moon : Monitor;
  const nextThemeLabel = theme.choice === "light" ? "Switch to dark theme" : theme.choice === "dark" ? "Switch to system theme" : "Switch to light theme";

  return (
    <nav
      aria-label="Main"
      className={cn("flex shrink-0 flex-col gap-3 overflow-y-auto bg-canvas px-3 py-3", collapsed ? "w-[3.75rem] items-center" : "w-60")}
    >
      <div className={cn("flex items-center gap-2", collapsed ? "flex-col" : "px-1")}>
        <span className="flex size-8 shrink-0 items-center justify-center rounded-md bg-primary text-primary-foreground">
          <LogoMark />
        </span>
        {!collapsed && <span className="flex-1 truncate text-sm font-semibold">Factory</span>}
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
        {[MAIN, ...(showMore ? [MORE] : [])].map((items, i) => (
          <div key={i} className={cn("flex flex-col gap-1", collapsed && "items-center")}>
            {items.filter((item) => item.view !== "specs" || hasSpecs).map((item) => {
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
                <Tooltip key={item.label}>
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
        {collapsed ? (
          <IconButton label={showMore ? "Fewer pages" : "More pages"} tooltipSide="right" aria-expanded={showMore} onClick={() => setMore(showMore ? "closed" : "open")}>
            <Ellipsis />
          </IconButton>
        ) : (
          <Button variant="ghost" size="sm" className="justify-start px-2 text-muted-foreground" aria-expanded={showMore} onClick={() => setMore(showMore ? "closed" : "open")}>
            <Ellipsis aria-hidden /> {showMore ? "Less" : "More"}
          </Button>
        )}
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
        <RepoCard collapsed={collapsed} />
        {collapsed ? (
          <IconButton label="Help" shortcut="?" tooltipSide="right" onClick={() => setSheetOpen(true)}>
            <CircleHelp />
          </IconButton>
        ) : (
          <Button variant="ghost" size="sm" className="justify-start px-2 text-muted-foreground" onClick={() => setSheetOpen(true)}>
            <CircleHelp aria-hidden /> Help
          </Button>
        )}
        {collapsed ? (
          <>
            <IconButton label={nextThemeLabel} tooltipSide="right" onClick={theme.next}>
              <ThemeIcon />
            </IconButton>
          </>
        ) : (
          <>
            <div className="flex items-center justify-between gap-2">
              <span className="font-mono text-xs uppercase tracking-widest text-muted-foreground">Theme</span>
              <SegmentedControl<ThemeChoice> label="Theme" value={theme.choice} onChange={theme.setChoice} options={THEME_OPTIONS} />
            </div>
          </>
        )}
      </div>
    </nav>
  );
}
