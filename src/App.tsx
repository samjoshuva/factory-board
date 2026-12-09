import { useState } from "react";
import { Moon, Sun } from "lucide-react";
import { Button } from "@/components/ui/button";
import { ConnectRepo } from "@/components/ConnectRepo";
import { MorningReview } from "@/components/MorningReview";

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

export function App() {
  const { dark, toggle } = useTheme();
  return (
    <div className="flex h-screen flex-col p-2">
      <main className="flex flex-1 flex-col overflow-hidden rounded-lg border bg-background shadow-card">
        <header className="flex items-center justify-between border-b px-6 py-3">
          <h1 className="text-lg font-semibold">Morning review</h1>
          <ConnectRepo />
          <Button
            variant="ghost"
            size="icon"
            aria-label={dark ? "Switch to light theme" : "Switch to dark theme"}
            onClick={toggle}
          >
            {dark ? <Sun /> : <Moon />}
          </Button>
        </header>
        <MorningReview />
      </main>
    </div>
  );
}
