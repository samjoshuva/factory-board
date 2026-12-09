import { useState } from "react";
import { Moon, Sun } from "lucide-react";
import { Button } from "@/components/ui/button";
import { Card, CardContent } from "@/components/ui/card";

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
          <h1 className="text-lg font-semibold">Factory Board</h1>
          <Button
            variant="ghost"
            size="icon"
            aria-label={dark ? "Switch to light theme" : "Switch to dark theme"}
            onClick={toggle}
          >
            {dark ? <Sun /> : <Moon />}
          </Button>
        </header>
        <section className="flex flex-1 items-center justify-center p-6" aria-label="Board">
          <Card className="w-full max-w-sm">
            <CardContent className="p-6 text-center">
              <p className="font-mono text-xs uppercase tracking-wider text-muted-foreground">
                Board
              </p>
              <p className="mt-2 text-base font-medium">No cards yet</p>
              <p className="mt-1 text-sm text-muted-foreground">
                Captured ideas and tickets will appear here.
              </p>
            </CardContent>
          </Card>
        </section>
      </main>
    </div>
  );
}
