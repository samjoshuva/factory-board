import { cardRef } from "@/lib/engine";
import { useState } from "react";
import { Clock } from "lucide-react";
import { Workflow,
  Activity,
  Bot,
  ChartColumnBig,
  Columns3,
  Download,
  Hammer,
  Inbox,
  Keyboard,
  Layers,
  Lightbulb,
  Palette,
  Play,
  Plus,
  RefreshCw,
  Repeat2,
  Rows3,
  type LucideIcon,
} from "lucide-react";
import {
  CommandDialog,
  CommandEmpty,
  CommandGroup,
  CommandInput,
  CommandItem,
  CommandList,
  CommandShortcut,
} from "@/components/ui/command";
import { CardNumber } from "@/components/card-bits";
import { KIND_META } from "@/components/card-bits";
import { SETTINGS_GROUPS } from "@/components/settings/SettingsView";
import { useActions } from "@/lib/actions";
import { useOrchestrator } from "@/lib/orchestrator";
import { phaseLabel, useBoard } from "@/lib/board";
import { useDensity } from "@/lib/prefs";
import { navigate, openCard, type View, openSettings, type SettingsSection } from "@/lib/route";
import { setImportPanelOpen, setSourcePanelOpen, sourceNames, syncNow, useSyncSnapshot } from "@/lib/syncStatus";
import { useTheme } from "@/lib/theme";
import { useUi } from "@/lib/ui";

const TITLE_LENGTH = 80;

const GO: { view: View; label: string; icon: LucideIcon; keys: string }[] = [
  { view: "review", label: "Morning review", icon: Inbox, keys: "g r" },
  { view: "kanban", label: "Board", icon: Columns3, keys: "g k" },
  { view: "specs", label: "Specs", icon: Layers, keys: "g s" },
  { view: "activity", label: "Activity", icon: ChartColumnBig, keys: "g a" },
  { view: "retro", label: "Retro", icon: Repeat2, keys: "g t" },
  { view: "blueprints", label: "How you work", icon: Workflow, keys: "g w" },
];

const KEYS: Partial<Record<SettingsSection, string>> = { project: "g ,", file: "g p", skills: "g l", orchestrator: "g o" };

/** Cmd+K: search cards by number or title, jump to views, run quick actions. */
export function CommandPalette() {
  const { paletteOpen, setPaletteOpen, setSheetOpen, setFeedbackOpen, toggleActivity } = useUi();
  const { cards, capture } = useBoard();
  const actions = useActions();
  const orchestrator = useOrchestrator();
  const theme = useTheme();
  const names = sourceNames(useSyncSnapshot());
  const [density, setDensity] = useDensity();
  const [query, setQuery] = useState("");

  const done = (fn: () => void) => () => {
    setPaletteOpen(false);
    setQuery("");
    // Let the dialog release focus before the action moves it.
    setTimeout(fn, 0);
  };
  const q = query.trim();

  // Say what needs doing: the card is made, and unless it is saved for later, work on it starts.
  // A line longer than a title becomes the card's text, with its start as the title.
  const addWork = async (start: boolean) => {
    const title = q.length > TITLE_LENGTH ? `${q.slice(0, TITLE_LENGTH).trimEnd()}...` : q;
    const card = await capture(title);
    if (card === null) return;
    if (title !== q && !(await actions.setBody(card, q))) return;
    if (start) await actions.start(card);
  };
  // A sentence is work to do; one word or a number is a search, so cards stay first for those.
  const sentence = /\s/.test(q) && q.length > 5;
  const addGroup = q.length > 2 && (
    <CommandGroup heading="Add work">
      <CommandItem value={`start capture add ${q}`} onSelect={done(() => void addWork(true))}>
        <Lightbulb aria-hidden />
        <span className="truncate">Start on: {q}</span>
        <CommandShortcut>Enter</CommandShortcut>
      </CommandItem>
      <CommandItem value={`save for later inbox ${q}`} onSelect={done(() => void addWork(false))}>
        <Clock aria-hidden />
        <span className="truncate">Save for later: {q}</span>
      </CommandItem>
    </CommandGroup>
  );
  // With nothing typed, show the newest cards only; typing searches all of them.
  const list = q ? cards : [...cards].sort((a, b) => b.id - a.id).slice(0, 6);

  return (
    <CommandDialog
      open={paletteOpen}
      onOpenChange={(open) => {
        setPaletteOpen(open);
        if (!open) setQuery("");
      }}
      title="Command palette"
      description="Say what needs doing, search cards by number or title, jump to a view, or run an action."
    >
      <CommandInput placeholder="Say what needs doing, or search cards and commands" value={query} onValueChange={setQuery} />
      <CommandList>
        <CommandEmpty>No card or command matches. Try a card number such as 12, or a sentence to add work.</CommandEmpty>
        {sentence && addGroup}
        <CommandGroup heading="Cards">
          {list.map((c) => {
            const Icon = KIND_META[c.kind].icon;
            return (
              <CommandItem key={c.id} value={`${cardRef(c.id)} ${c.title} ${c.kind} ${c.status}`} onSelect={done(() => openCard(c.id))}>
                <Icon aria-hidden />
                <CardNumber id={c.id} />
                <span className="min-w-0 flex-1 truncate">{c.title}</span>
                <span className="font-mono text-xs text-muted-foreground">{phaseLabel(c)}</span>
              </CommandItem>
            );
          })}
        </CommandGroup>
        <CommandGroup heading="Go to">
          {GO.map((g) => (
            <CommandItem key={g.view} value={`go to ${g.label}${g.view === "blueprints" ? " blueprint.toml phases" : ""}`} onSelect={done(() => navigate(g.view))}>
              <g.icon aria-hidden />
              {g.label}
              <CommandShortcut>{g.keys}</CommandShortcut>
            </CommandItem>
          ))}
        </CommandGroup>
        <CommandGroup heading="Settings">
          {SETTINGS_GROUPS.flatMap((g) => g.items).map((item) => (
            <CommandItem key={item.id} value={`settings ${item.label} ${item.words}`} onSelect={done(() => openSettings(item.id))}>
              <item.icon aria-hidden />
              {item.label}
              {KEYS[item.id] && <CommandShortcut>{KEYS[item.id]}</CommandShortcut>}
            </CommandItem>
          ))}
        </CommandGroup>
        {!sentence && addGroup}
        <CommandGroup heading="Actions">
          <CommandItem value="toggle orchestrator on off" onSelect={done(() => orchestrator.set(!(orchestrator.status?.enabled ?? false)))}>
            <Bot aria-hidden />
            Toggle the Orchestrator (now {orchestrator.status?.enabled ? "on" : "off"})
          </CommandItem>
          <CommandItem value="new factory create another factory board" onSelect={done(() => navigate("new-factory"))}>
            <Plus aria-hidden />
            New factory
          </CommandItem>
          <CommandItem value="show activity spend runs" onSelect={done(() => navigate("activity"))}>
            <ChartColumnBig aria-hidden />
            Show activity
            <CommandShortcut>g a</CommandShortcut>
          </CommandItem>
          <CommandItem value="run builder" onSelect={done(() => void actions.runBuilder())}>
            <Hammer aria-hidden />
            Run builder
          </CommandItem>
          <CommandItem value="run retro now" onSelect={done(() => void actions.runRetro())}>
            <Play aria-hidden />
            Run retro now
          </CommandItem>
          <CommandItem value="where work comes from source dpaperwork tasks github issues connect" onSelect={done(() => setSourcePanelOpen(true))}>
            Where work comes from
          </CommandItem>
          <CommandItem value="choose which github issues tasks to import take filter labels" onSelect={done(() => setImportPanelOpen(true))}>
            <Download aria-hidden />
            Choose which {names.many} to take
          </CommandItem>
          <CommandItem value="sync now github pull" onSelect={done(() => void syncNow())}>
            <RefreshCw aria-hidden />
            Sync now
          </CommandItem>
          <CommandItem value="toggle theme light dark system" onSelect={done(theme.next)}>
            <Palette aria-hidden />
            Toggle theme (now {theme.choice})
          </CommandItem>
          <CommandItem value="toggle density compact comfortable" onSelect={done(() => setDensity(density === "compact" ? "comfortable" : "compact"))}>
            <Rows3 aria-hidden />
            Switch to {density === "compact" ? "comfortable" : "compact"} density
          </CommandItem>
          <CommandItem value="toggle run activity panel" onSelect={done(toggleActivity)}>
            <Activity aria-hidden />
            Toggle run activity
            <CommandShortcut>a</CommandShortcut>
          </CommandItem>
          <CommandItem value="send feedback report a bug suggest an idea" onSelect={done(() => setFeedbackOpen(true))}>
            Send feedback
          </CommandItem>
          <CommandItem value="keyboard shortcuts help" onSelect={done(() => setSheetOpen(true))}>
            <Keyboard aria-hidden />
            Show keyboard shortcuts
            <CommandShortcut>?</CommandShortcut>
          </CommandItem>
        </CommandGroup>
      </CommandList>
    </CommandDialog>
  );
}
