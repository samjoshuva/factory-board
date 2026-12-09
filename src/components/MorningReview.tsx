import { useCallback, useEffect, useState } from "react";
import { ArrowDown, ArrowUp, Hammer, Plus } from "lucide-react";
import { Button } from "@/components/ui/button";
import { Input } from "@/components/ui/input";
import { Label } from "@/components/ui/label";
import { Textarea } from "@/components/ui/textarea";
import { CardPage } from "@/components/CardPage";
import { REPO_KEY } from "@/components/PlanPanel";
import { cn } from "@/lib/utils";
import { engine, type Card, type MorningReview as Review, type SpecProgress } from "@/lib/engine";

const GROUPS: { key: keyof Review; label: string; empty: string }[] = [
  { key: "needs_you", label: "Needs you", empty: "Nothing is waiting on you." },
  { key: "failed", label: "Failed", empty: "Nothing has failed." },
  { key: "inbox_ideas", label: "Inbox ideas", empty: "No ideas in the inbox." },
  { key: "ready", label: "Ready", empty: "Nothing is ready to build." },
  { key: "in_review", label: "In review", empty: "Nothing is waiting for review." },
  { key: "running", label: "Running", empty: "Nothing is running." },
];

export function MorningReview() {
  const [review, setReview] = useState<Review | null>(null);
  const [selected, setSelected] = useState<number | null>(null);
  const [specs, setSpecs] = useState<SpecProgress[]>([]);
  const [criteria, setCriteria] = useState("");
  const [title, setTitle] = useState("");
  const [error, setError] = useState<string | null>(null);
  const [repo, setRepo] = useState(() => localStorage.getItem(REPO_KEY) ?? "");

  const load = useCallback(async () => {
    try {
      setReview(await engine.morningReview());
      setSpecs(await engine.specs());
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

  const reorder = async (id: number, direction: "up" | "down") => {
    try {
      await engine.moveInReady(id, direction);
      await load();
    } catch (err) {
      setError(`Could not reorder #${id}: ${String(err)}. The order is unchanged.`);
    }
  };

  const runBuilder = async () => {
    if (!repo.trim()) {
      setError("Enter the local folder of this repo first, so the builder knows where to build.");
      return;
    }
    try {
      localStorage.setItem(REPO_KEY, repo.trim());
      const started = await engine.runBuilder(repo.trim());
      setError(
        started.length === 0
          ? "The builder started nothing: no Ready card is free (blocked, or the concurrency limit is reached)."
          : null,
      );
      await load();
    } catch (err) {
      setError(`Could not start the builder: ${String(err)}. Check the folder and try again.`);
    }
  };

  const promote = async (e: React.FormEvent) => {
    e.preventDefault();
    if (!current) return;
    const lines = criteria.split("\n").map((l) => l.trim()).filter(Boolean);
    try {
      await engine.promoteToTicket(current.id, lines);
      setCriteria("");
      await load();
    } catch (err) {
      setError(`Could not promote the idea: ${String(err)}. Your criteria are still in the box.`);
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
                {g.key === "ready" && (
                  <div className="mb-2 flex gap-2">
                    <Input
                      aria-label="Local folder of the repo"
                      placeholder="/path/to/the/repo"
                      value={repo}
                      onChange={(e) => setRepo(e.target.value)}
                    />
                    <Button type="button" size="sm" variant="secondary" onClick={() => void runBuilder()}>
                      <Hammer /> Build
                    </Button>
                  </div>
                )}
                {cards.length === 0 ? (
                  <p className="text-sm text-muted-foreground">{review ? g.empty : "Loading..."}</p>
                ) : (
                  <ul className="flex flex-col gap-1">
                    {cards.map((c, i) => (
                      <li key={c.id} className="flex items-center gap-1">
                        <button
                          type="button"
                          onClick={() => setSelected(c.id)}
                          className={cn(
                            "flex min-w-0 flex-1 items-baseline gap-2 rounded-md px-2 py-1.5 text-left text-sm hover:bg-accent",
                            c.id === selected && "bg-accent text-accent-foreground",
                          )}
                        >
                          <span className="font-mono text-xs text-muted-foreground">#{c.id}</span>
                          <span className="truncate">{c.title}</span>
                        </button>
                        {g.key === "ready" && (
                          <span className="flex shrink-0">
                            <Button
                              type="button"
                              variant="ghost"
                              size="icon"
                              aria-label={`Move #${c.id} up`}
                              disabled={i === 0}
                              onClick={() => void reorder(c.id, "up")}
                            >
                              <ArrowUp />
                            </Button>
                            <Button
                              type="button"
                              variant="ghost"
                              size="icon"
                              aria-label={`Move #${c.id} down`}
                              disabled={i === cards.length - 1}
                              onClick={() => void reorder(c.id, "down")}
                            >
                              <ArrowDown />
                            </Button>
                          </span>
                        )}
                      </li>
                    ))}
                  </ul>
                )}
              </section>
            );
          })}
          <section className="px-3 py-3" aria-label="Specs">
            <h2 className="mb-2 flex items-center justify-between font-mono text-xs uppercase tracking-wider text-muted-foreground">
              <span>Specs</span>
              <span>{specs.length}</span>
            </h2>
            {specs.length === 0 ? (
              <p className="text-sm text-muted-foreground">No spec has tickets yet.</p>
            ) : (
              <ul className="flex flex-col gap-3">
                {specs.map((s) => (
                  <li key={s.id}>
                    <div className="flex items-baseline justify-between gap-2 text-sm">
                      <span className="truncate">
                        <span className="font-mono text-xs text-muted-foreground">#{s.id}</span> {s.title}
                      </span>
                      <span className="shrink-0 font-mono text-xs text-muted-foreground">
                        {s.shipped} of {s.total} shipped
                      </span>
                    </div>
                    <div
                      role="progressbar"
                      aria-label={`${s.title} progress`}
                      aria-valuemin={0}
                      aria-valuemax={s.total}
                      aria-valuenow={s.shipped}
                      className="mt-1 h-1.5 overflow-hidden rounded-full bg-muted"
                    >
                      <div
                        className="h-full bg-primary"
                        style={{ width: `${s.total ? (s.shipped / s.total) * 100 : 0}%` }}
                      />
                    </div>
                  </li>
                ))}
              </ul>
            )}
          </section>
        </div>
      </aside>
      <section className="flex flex-1 justify-center overflow-y-auto p-6" aria-label="Decision">
        {current ? (
          <div className="w-full max-w-lg">
            <p className="font-mono text-xs uppercase tracking-wider text-muted-foreground">
              #{current.id} · {current.phase} · {current.status.replace("_", " ")}
            </p>
            <h2 className="mt-2 text-lg font-semibold">{current.title}</h2>
            {current.kind === "idea" ? (
              <form onSubmit={promote} className="mt-4 flex flex-col gap-2">
                <Label htmlFor="criteria">Acceptance criteria, one per line</Label>
                <Textarea
                  id="criteria"
                  placeholder={"The toggle switches the theme\nThe choice survives a restart"}
                  value={criteria}
                  onChange={(e) => setCriteria(e.target.value)}
                />
                <Button type="submit" className="self-start" disabled={!criteria.trim()}>
                  Promote to ticket
                </Button>
              </form>
            ) : null}
            <CardPage cardId={current.id} />
          </div>
        ) : (
          <p className="self-center text-sm text-muted-foreground">Select a card in the queue to see its decision.</p>
        )}
      </section>
    </div>
  );
}
