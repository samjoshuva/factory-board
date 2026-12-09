import { useEffect, useState } from "react";
import { Columns3, Inbox, Moon, Sun } from "lucide-react";
import { Button } from "@/components/ui/button";
import { ConnectRepo } from "@/components/ConnectRepo";
import { Kanban } from "@/components/Kanban";
import { MorningReview } from "@/components/MorningReview";
import { RunRetroButton } from "@/components/RetroPanel";
import { REPO_KEY } from "@/components/PlanPanel";
import { engine } from "@/lib/engine";

type View = "review" | "kanban";

const VIEWS: { key: View; label: string; icon: typeof Inbox }[] = [
  { key: "review", label: "Morning review", icon: Inbox },
  { key: "kanban", label: "Kanban", icon: Columns3 },
];

function useTheme() {
  const [dark, setDark] = useState(() => document.documentElement.classList.contains("dark"));
  const toggle = () => {
    const next = !dark;
    document.documentElement.classList.toggle("dark", next);
    localStorage.setItem("theme", next ? "dark" : "light");
    setDark(next);
  };
  return { dark, toggle };
}

/** The clock: every ten minutes, ask the engine to start the fortnightly Retro if one is due. */
function useRetroClock() {
  useEffect(() => {
    const tick = () => {
      const repo = (localStorage.getItem(REPO_KEY) ?? "").trim();
      if (repo) void engine.runRetro(repo, true).catch(() => undefined);
    };
    tick();
    const timer = setInterval(tick, 10 * 60 * 1000);
    return () => clearInterval(timer);
  }, []);
}

export function App() {
  const { dark, toggle } = useTheme();
  useRetroClock();
  const [view, setView] = useState<View>("review");
  return (
    <div className="flex h-screen flex-col p-2">
      <main className="flex flex-1 flex-col overflow-hidden rounded-lg border bg-background shadow-card">
        <header className="flex items-center justify-between gap-4 border-b px-6 py-3">
          <nav aria-label="Views" className="flex items-center gap-1">
            {VIEWS.map(({ key, label, icon: Icon }) => (
              <Button
                key={key}
                variant={view === key ? "secondary" : "ghost"}
                size="sm"
                aria-current={view === key ? "page" : undefined}
                onClick={() => setView(key)}
              >
                <Icon />
                {label}
              </Button>
            ))}
          </nav>
          <ConnectRepo />
          <RunRetroButton />
          <Button
            variant="ghost"
            size="icon"
            aria-label={dark ? "Switch to light theme" : "Switch to dark theme"}
            onClick={toggle}
          >
            {dark ? <Sun /> : <Moon />}
          </Button>
        </header>
        {view === "review" ? <MorningReview /> : <Kanban />}
      </main>
    </div>
  );
}
