import { useEffect, useMemo, useState } from "react";
import { Check, Loader2 } from "lucide-react";
import { toast } from "sonner";
import { Button } from "@/components/ui/button";
import { Dialog, DialogContent, DialogDescription, DialogFooter, DialogHeader, DialogTitle } from "@/components/ui/dialog";
import { Input } from "@/components/ui/input";
import { Label } from "@/components/ui/label";
import { RadioGroup, RadioGroupItem } from "@/components/ui/radio-group";
import { Switch } from "@/components/ui/switch";
import { repoSync, type ImportFilter, type RepoLabel } from "@/lib/engine";
import { sourceNames, syncNow, toastResult, useImportPanel, useSyncSnapshot } from "@/lib/syncStatus";
import { cn } from "@/lib/utils";

type Mode = "inbox" | "labels" | "all_open" | "assigned";

const modeOf = (f: ImportFilter): Mode => (typeof f.mode === "string" ? f.mode : "labels");

/** Which of the repo's issues become cards. Opens from the sync popover, the palette and the empty-board hint. */
export function ImportFilterPanel() {
  const [open, setOpen] = useImportPanel();
  const snap = useSyncSnapshot();
  const tasks = snap?.source.kind === "dpaperwork";
  const names = sourceNames(snap);
  const [mode, setMode] = useState<Mode>("inbox");
  const [picked, setPicked] = useState<string[]>([]);
  const [includeClosed, setIncludeClosed] = useState(false);
  const [search, setSearch] = useState("");
  const [labels, setLabels] = useState<RepoLabel[] | null>(null);
  const [preview, setPreview] = useState<number | null>(null);
  const [saving, setSaving] = useState(false);

  // Start from what is saved each time the panel opens.
  useEffect(() => {
    if (!open || !snap) return;
    setMode(modeOf(snap.filter));
    setPicked(typeof snap.filter.mode === "object" ? snap.filter.mode.labels : []);
    setIncludeClosed(snap.filter.include_closed);
    setSearch("");
    setLabels(null);
    void repoSync.labels().then(setLabels, () => setLabels([]));
    // Only when it opens: a pass finishing underneath must not reset the draft.
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [open]);

  const draft: ImportFilter = useMemo(
    () => ({ mode: mode === "labels" ? { labels: picked } : mode, include_closed: includeClosed }),
    [mode, picked, includeClosed],
  );

  useEffect(() => {
    if (!open) return;
    if (mode === "labels" && picked.length === 0) {
      setPreview(0);
      return;
    }
    let live = true;
    setPreview(null);
    const t = setTimeout(() => void repoSync.preview(draft).then((n) => live && setPreview(n), () => live && setPreview(null)), 150);
    return () => {
      live = false;
      clearTimeout(t);
    };
  }, [open, draft, mode, picked.length]);

  const listed = [...(labels ?? []), ...picked.filter((p) => labels && !labels.some((l) => l.name === p)).map((name) => ({ name, count: 0 }))];
  const shown = listed.filter((l) => l.name.toLowerCase().includes(search.trim().toLowerCase()));
  const needsLabel = mode === "labels" && picked.length === 0;
  const toggle = (name: string) => setPicked((p) => (p.includes(name) ? p.filter((x) => x !== name) : [...p, name]));

  const save = async () => {
    setSaving(true);
    try {
      await repoSync.setFilter(draft);
      setOpen(false);
      const s = await syncNow({ quiet: true });
      if (s) toastResult(s);
    } catch (e) {
      toast.error("The import choice was not saved", { description: `${e instanceof Error ? e.message : String(e)} Try Save again.` });
    } finally {
      setSaving(false);
    }
  };

  const previewText =
    needsLabel ? "Pick at least one label." : preview === null ? null : preview === 0 ? `No new ${names.many} would be imported.` : `About ${preview} ${preview === 1 ? names.one : names.many} will be imported.`;

  return (
    <Dialog open={open} onOpenChange={setOpen}>
      <DialogContent className="max-w-md">
        <DialogHeader>
          <DialogTitle>Choose which {names.many} to take</DialogTitle>
          <DialogDescription>
            {tasks
              ? "A Task with acceptance criteria or a checklist comes in as a Ticket, the rest as Ideas. Tasks assigned to Automation are never taken."
              : "Imported issues become Ideas in Inbox and keep their GitHub number."}{" "}
            Cards already on the board are never removed or duplicated.
          </DialogDescription>
        </DialogHeader>

        <RadioGroup value={mode} onValueChange={(v) => setMode(v as Mode)} aria-label={`Which ${names.many} to take`} className="gap-3">
          {!tasks && (
            <div className="flex items-start gap-3">
              <RadioGroupItem value="inbox" id="imp-inbox" />
              <Label htmlFor="imp-inbox" className="flex flex-col gap-0.5 font-normal">
                <span className="font-medium">Only issues labelled inbox (default)</span>
                <span className="text-xs text-muted-foreground">The label is removed from each issue once it is imported.</span>
              </Label>
            </div>
          )}
          <div className="flex items-start gap-3">
            <RadioGroupItem value="labels" id="imp-labels" />
            <Label htmlFor="imp-labels" className="flex flex-col gap-0.5 font-normal">
              <span className="font-medium">{tasks ? "Tasks with these labels (factory by default)" : "Issues with these labels"}</span>
              <span className="text-xs text-muted-foreground">{tasks ? "Set the label on a Task in dpaperwork." : "Nothing is changed on GitHub."}</span>
            </Label>
          </div>
          {mode === "labels" && (
            <div className="ml-7 flex flex-col gap-2 rounded-md border bg-muted p-2">
              <Input
                type="search"
                value={search}
                onChange={(e) => setSearch(e.target.value)}
                placeholder="Search labels"
                aria-label="Search labels"
                className="h-8"
              />
              {labels === null ? (
                <p role="status" className="flex items-center gap-2 px-1 py-2 text-xs text-muted-foreground">
                  <Loader2 className="size-3.5 animate-spin motion-reduce:animate-none" aria-hidden /> Loading labels
                </p>
              ) : listed.length === 0 ? (
                <p className="px-1 py-2 text-xs text-muted-foreground">No labels yet. They appear after the first sync.</p>
              ) : (
                <ul role="group" aria-label="Labels" className="flex max-h-44 flex-col gap-0.5 overflow-y-auto">
                  {shown.length === 0 && <li className="px-1 py-2 text-xs text-muted-foreground">No label matches.</li>}
                  {shown.map((l) => {
                    const on = picked.includes(l.name);
                    return (
                      <li key={l.name}>
                        <Button
                          variant="ghost"
                          role="checkbox"
                          aria-checked={on}
                          onClick={() => toggle(l.name)}
                          className={cn("h-8 w-full justify-start gap-2 px-2 font-normal", on && "bg-card shadow-card")}
                        >
                          <span className={cn("flex size-4 shrink-0 items-center justify-center rounded border [&_svg]:size-3", on ? "border-primary bg-primary text-primary-foreground" : "border-input bg-background")} aria-hidden>
                            {on && <Check className="size-3" />}
                          </span>
                          <span className="flex-1 truncate text-left">{l.name}</span>
                          <span className="font-mono text-xs tabular-nums text-muted-foreground">{l.count}</span>
                        </Button>
                      </li>
                    );
                  })}
                </ul>
              )}
            </div>
          )}
          {tasks && (
            <div className="flex items-start gap-3">
              <RadioGroupItem value="assigned" id="imp-mine" />
              <Label htmlFor="imp-mine" className="flex flex-col gap-0.5 font-normal">
                <span className="font-medium">Tasks assigned to me</span>
                <span className="text-xs text-muted-foreground">To the person the token belongs to.</span>
              </Label>
            </div>
          )}
          <div className="flex items-start gap-3">
            <RadioGroupItem value="all_open" id="imp-all" />
            <Label htmlFor="imp-all" className="flex flex-col gap-0.5 font-normal">
              <span className="font-medium">All open {names.many}</span>
              <span className="text-xs text-muted-foreground">{tasks ? "Except those assigned to Automation." : "Nothing is changed on GitHub."}</span>
            </Label>
          </div>
        </RadioGroup>

        <div className="flex items-center justify-between gap-3 border-t pt-3">
          <Label htmlFor="imp-closed" className="flex flex-col gap-0.5 font-normal">
            <span className="font-medium">Include {tasks ? "done Tasks" : "closed issues"}</span>
            <span className="text-xs text-muted-foreground">They arrive as Done.</span>
          </Label>
          <Switch id="imp-closed" checked={includeClosed} onCheckedChange={setIncludeClosed} />
        </div>

        <p aria-live="polite" className="min-h-5 text-sm text-muted-foreground">
          {previewText}
        </p>

        <DialogFooter>
          <Button variant="ghost" onClick={() => setOpen(false)}>
            Cancel
          </Button>
          <Button onClick={() => void save()} disabled={saving || needsLabel}>
            {saving && <Loader2 className="animate-spin motion-reduce:animate-none" />}
            Save and sync
          </Button>
        </DialogFooter>
      </DialogContent>
    </Dialog>
  );
}
