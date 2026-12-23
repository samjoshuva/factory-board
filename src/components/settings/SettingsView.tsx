import { BookOpenText, Bot, FileCog, KeyRound, Laptop, ListChecks, Palette, Plug, type LucideIcon } from "lucide-react";
import { Button } from "@/components/ui/button";
import { showGettingStarted } from "@/components/GettingStarted";
import { ProjectSettingsView } from "@/components/ProjectSettingsView";
import { SkillsView } from "@/components/SkillsView";
import { Appearance } from "@/components/settings/Appearance";
import { OrchestratorSettings } from "@/components/settings/OrchestratorSettings";
import { ProjectConnection } from "@/components/settings/ProjectConnection";
import { Secrets } from "@/components/settings/Secrets";
import { ThisComputer } from "@/components/settings/ThisComputer";
import { navigate, openSettings, useRoute, type SettingsSection } from "@/lib/route";
import { cn } from "@/lib/utils";

interface Item {
  id: SettingsSection;
  label: string;
  icon: LucideIcon;
  /** Extra words the command palette finds this section by. */
  words: string;
}

/** Every setting lives in one of these, grouped by what it applies to. */
export const SETTINGS_GROUPS: { label: string; items: Item[] }[] = [
  {
    label: "Project",
    items: [
      { id: "project", label: "Project and GitHub", icon: Plug, words: "connect folder repo sign in sync import issues labels dpaperwork tasks source where work comes from" },
      { id: "file", label: "Codebase file", icon: FileCog, words: "project.toml factory.toml checks limits agent model gates worktree services proof sandbox docker e2b daytona cloud where work runs" },
      { id: "skills", label: "Skills", icon: BookOpenText, words: "SKILL.md" },
      { id: "secrets", label: "Secrets", icon: KeyRound, words: "keychain password store token delivery" },
    ],
  },
  {
    label: "Board",
    items: [{ id: "orchestrator", label: "Orchestrator", icon: Bot, words: "agent model spend limit instructions" }],
  },
  {
    label: "This computer",
    items: [
      { id: "computer", label: "Claude Code and browser", icon: Laptop, words: "install signed in screenshot chrome update version upgrade check" },
      { id: "appearance", label: "Appearance", icon: Palette, words: "theme light dark density" },
    ],
  },
];

const PAGES: Record<SettingsSection, () => React.JSX.Element> = {
  project: ProjectConnection,
  file: ProjectSettingsView,
  skills: SkillsView,
  secrets: Secrets,
  orchestrator: OrchestratorSettings,
  computer: ThisComputer,
  appearance: Appearance,
};

export function SettingsView() {
  const section = useRoute().section ?? "project";
  const Page = PAGES[section];
  return (
    <div className="flex min-h-0 flex-1 flex-col md:flex-row">
      <nav aria-label="Settings" className="flex shrink-0 gap-4 overflow-auto border-b p-3 md:w-56 md:flex-col md:border-b-0 md:border-r">
        <h1 className="hidden px-2 text-sm font-semibold md:block">Settings</h1>
        {SETTINGS_GROUPS.map((group) => (
          <div key={group.label} className="flex shrink-0 gap-1 md:flex-col">
            <p className="hidden px-2 py-1 font-mono text-xs uppercase tracking-widest text-muted-foreground md:block">{group.label}</p>
            {group.items.map((item) => {
              const active = item.id === section;
              const Icon = item.icon;
              return (
                <a
                  key={item.id}
                  href={`#/settings/${item.id}`}
                  aria-current={active ? "page" : undefined}
                  onClick={(e) => {
                    if (e.metaKey || e.ctrlKey) return;
                    e.preventDefault();
                    openSettings(item.id);
                  }}
                  className={cn(
                    "flex h-8 shrink-0 items-center gap-2 whitespace-nowrap rounded-md px-2 text-sm font-medium transition-colors focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring",
                    active ? "bg-accent text-foreground" : "text-muted-foreground hover:bg-accent hover:text-foreground",
                  )}
                >
                  <Icon className="size-4 shrink-0" aria-hidden />
                  {item.label}
                </a>
              );
            })}
          </div>
        ))}
        <Button
          variant="ghost"
          size="sm"
          className="shrink-0 justify-start px-2 text-muted-foreground md:mt-auto"
          onClick={() => {
            showGettingStarted();
            navigate("review");
          }}
        >
          <ListChecks aria-hidden /> Getting started
        </Button>
      </nav>
      <div className="flex min-h-0 min-w-0 flex-1 flex-col">
        <Page />
      </div>
    </div>
  );
}
