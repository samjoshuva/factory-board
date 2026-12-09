import { useCallback, useEffect, useState } from "react";
import { Plus } from "lucide-react";
import { Button } from "@/components/ui/button";
import { Input } from "@/components/ui/input";
import { cn } from "@/lib/utils";
import { engine, type Card, type MorningReview as Review } from "@/lib/engine";

const GROUPS: { key: keyof Review; label: string; empty: string }[] = [
  { key: "needs_you", label: "Needs you", empty: "Nothing is waiting on you." },
  { key: "failed", label: "Failed", empty: "Nothing has failed." },
  { key: "inbox_ideas", label: "Inbox ideas", empty: "No ideas in the inbox." },
  { key: "ready", label: "Ready", empty: "Nothing is ready to build." },
  { key: "running", label: "Running", empty: "Nothing is running." },
];

export function MorningReview() {
  const [review, setReview] = useState<Review | null>(null);
  const [selected, setSelected] = useState<number | null>(null);
  const [title, setTitle] = useState("");
  const [error, setError] = useState<string | null>(null);

  const load = useCallback(async () => {
    try {
      setReview(await engine.morningReview());
      setError(null);
    } catch (e) {
      setError(`Could not load the board: ${String(e)}. Restart the app and try again.`);
    }
  }, []);

  useEffect(() => {
    void load();
  }, [load]);

  const capture = async (e: React.FormEvent) => {
    e.preventDefault();
    if (!title.trim()) return;
    try {
      await engine.captureIdea(title);
      setTitle("");
      await load();
    } catch (err) {
      setError(`Could not capture the idea: ${String(err)}. Your text is still in the box; try again.`);
    }
  };

  const all: Card[] = review ? GROUPS.flatMap((g) => review[g.key]) : [];
  const current = all.find((c) => c.id === selected) ?? null;

  return (
    <div className="flex flex-1 overflow-hidden">
      <aside className="flex w-96 shrink-0 flex-col border-r" aria-label="Queue">
        <form onSubmit={capture} className="flex gap-2 border-b p-3">
          <Input
            aria-label="Capture an idea"
            placeholder="Capture an idea in one line"
            value={title}
            onChange={(e) => setTitle(e.target.value)}
          />
          <Button type="submit" size="icon" aria-label="Add idea" disabled={!title.trim()}>
            <Plus />
          </Button>
        </form>
        {error && (
          <p role="alert" className="border-b bg-status-danger-muted px-3 py-2 text-sm text-status-danger-fg">
            {error}
          </p>
        )}
        <div className="flex-1 overflow-y-auto">
          {GROUPS.map((g) => {
            const cards = review?.[g.key] ?? [];
            return (
              <section key={g.key} className="border-b px-3 py-3" aria-label={g.label}>
                <h2 className="mb-2 flex items-center justify-between font-mono text-xs uppercase tracking-wider text-muted-foreground">
                  <span>{g.label}</span>
                  <span>{cards.length}</span>
                </h2>
                {cards.length === 0 ? (
                  <p className="text-sm text-muted-foreground">{review ? g.empty : "Loading..."}</p>
                ) : (
                  <ul className="flex flex-col gap-1">
                    {cards.map((c) => (
                      <li key={c.id}>
                        <button
                          type="button"
                          onClick={() => setSelected(c.id)}
                          className={cn(
                            "flex w-full items-baseline gap-2 rounded-md px-2 py-1.5 text-left text-sm hover:bg-accent",
                            c.id === selected && "bg-accent text-accent-foreground",
                          )}
                        >
                          <span className="font-mono text-xs text-muted-foreground">#{c.id}</span>
                          <span className="truncate">{c.title}</span>
                        </button>
                      </li>
                    ))}
                  </ul>
                )}
              </section>
            );
          })}
        </div>
      </aside>
      <section className="flex flex-1 items-center justify-center p-6" aria-label="Decision">
        {current ? (
          <div className="w-full max-w-lg">
            <p className="font-mono text-xs uppercase tracking-wider text-muted-foreground">
              #{current.id} · {current.phase} · {current.status.replace("_", " ")}
            </p>
            <h2 className="mt-2 text-lg font-semibold">{current.title}</h2>
            <p className="mt-2 text-sm text-muted-foreground">
              Decisions for this card arrive with planning. For now it waits in {current.phase}.
            </p>
          </div>
        ) : (
          <p className="text-sm text-muted-foreground">Select a card in the queue to see its decision.</p>
        )}
      </section>
    </div>
  );
}
