import { useEffect, useState, type ReactNode } from "react";
import { Ban, Loader2 } from "lucide-react";
import { toast } from "sonner";
import { DpaperworkMark, GithubMark } from "@/components/BrandMarks";
import { DpaperworkSignIn, SourceTile } from "@/components/SourceGuide";
import { Button } from "@/components/ui/button";
import { Checkbox } from "@/components/ui/checkbox";
import { Dialog, DialogContent, DialogDescription, DialogFooter, DialogHeader, DialogTitle } from "@/components/ui/dialog";
import { Label } from "@/components/ui/label";
import { RadioGroup, RadioGroupItem } from "@/components/ui/radio-group";
import { Switch } from "@/components/ui/switch";
import { SourceKnowledgeSettings } from "@/components/SourceKnowledge";
import { source, type SourceAccount, type SourceChoice } from "@/lib/engine";
import { refreshSync, syncNow, toastResult, useSourcePanel, useSyncSnapshot } from "@/lib/syncStatus";
import { cn } from "@/lib/utils";

type Kind = SourceChoice["kind"];

const CHOICES: { value: Kind; name: string; about: string; mark: ReactNode }[] = [
  { value: "github", name: "GitHub issues", about: "Issues of the connected repo.", mark: <GithubMark aria-hidden /> },
  { value: "dpaperwork", name: "dpaperwork Tasks", about: "Tasks of your Projects. Answer and approve from there; results are written back.", mark: <DpaperworkMark aria-hidden /> },
  { value: "none", name: "Neither", about: "You add cards on the board.", mark: <Ban aria-hidden /> },
];

const message = (e: unknown) => (e instanceof Error ? e.message : String(e));

/** Where the Project's work comes from. Code still goes to the connected repo, whichever this is. */
export function SourcePanel() {
  const [open, setOpen] = useSourcePanel();
  const snap = useSyncSnapshot();
  const current = snap?.source;
  const [kind, setKind] = useState<Kind>("github");
  const [address, setAddress] = useState("");
  const [account, setAccount] = useState<SourceAccount | null>(null);
  const [picked, setPicked] = useState<string[]>([]);
  const [error, setError] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);
  const [changingAccount, setChangingAccount] = useState(false);

  useEffect(() => {
    if (!open) return;
    setKind(current?.kind ?? "github");
    setAddress("");
    setAccount(null);
    setError(null);
    setChangingAccount(false);
    // Only when it opens: a pass finishing underneath must not reset the draft.
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [open]);

  const connectedHere = current?.kind === "dpaperwork" && kind === "dpaperwork" && !account;
  const changed = current !== undefined && kind !== current.kind;
  const needsAccount = kind === "dpaperwork" && !connectedHere;

  const signedIn = (at: string, found: SourceAccount) => {
    setAddress(at);
    setAccount(found);
    setError(null);
    // What is connected already stays ticked.
    const now = current?.kind === "dpaperwork" ? [current.project_id, ...(current.more ?? []).map((p) => p.id)] : [];
    const kept = now.filter((id) => found.projects.some((p) => p.id === id));
    setPicked(kept.length ? kept : found.projects.slice(0, 1).map((p) => p.id));
  };

  const save = async () => {
    setBusy(true);
    setError(null);
    try {
      if (needsAccount) {
        // In the order they were ticked: the first takes the cards made on the board.
        const projects = picked.flatMap((id) => account?.projects.find((p) => p.id === id) ?? []);
        if (!projects.length) return;
        await source.connect(address, projects);
      } else if (changed) {
        await source.choose({ kind } as SourceChoice);
      }
      setOpen(false);
      await refreshSync();
      if (kind !== "none") {
        const s = await syncNow({ quiet: true });
        if (s) toastResult(s);
      }
    } catch (e) {
      setError(message(e));
    } finally {
      setBusy(false);
    }
  };

  const setWrites = async (status: boolean, results: boolean) => {
    try {
      await source.writes(status, results);
      await refreshSync();
    } catch (e) {
      toast.error("The choice was not saved", { description: message(e) });
    }
  };

  return (
    <Dialog open={open} onOpenChange={setOpen}>
      <DialogContent className="max-h-[85vh] max-w-md overflow-y-auto">
        <DialogHeader>
          <DialogTitle>Where work comes from</DialogTitle>
          <DialogDescription>Branches and pull requests stay with the connected repo, whichever you choose.</DialogDescription>
        </DialogHeader>

        <RadioGroup value={kind} onValueChange={(v) => setKind(v as Kind)} aria-label="Where work comes from" className="gap-2">
          {CHOICES.map((c) => (
            <Label
              key={c.value}
              htmlFor={`source-${c.value}`}
              className={cn("flex cursor-pointer items-center gap-3 rounded-lg border bg-card p-3 font-normal", kind === c.value && "border-primary")}
            >
              <RadioGroupItem value={c.value} id={`source-${c.value}`} />
              <SourceTile>{c.mark}</SourceTile>
              <span className="flex min-w-0 flex-col gap-0.5">
                <span className="font-medium">{c.name}</span>
                <span className="text-xs text-muted-foreground">{c.about}</span>
              </span>
            </Label>
          ))}
        </RadioGroup>

        {kind === "github" && snap && !snap.repo && (
          <p className="rounded-md border bg-muted p-3 text-sm text-muted-foreground">
            No repo is connected yet. Sign in with GitHub and connect one in Settings, under Project and GitHub.
          </p>
        )}

        {kind === "dpaperwork" && connectedHere && current?.kind === "dpaperwork" && (
          <div className="flex flex-col gap-3 rounded-md border bg-muted p-3">
            <p className="text-sm">
              Connected to <span className="font-medium">{[current.project_name, ...(current.more ?? []).map((p) => p.name)].join(", ")}</span>.
            </p>
            <div className="flex items-center justify-between gap-3">
              <Label htmlFor="source-status" className="font-normal">Write the Task's status as its card moves</Label>
              <Switch id="source-status" checked={snap?.status_writes ?? true} onCheckedChange={(on) => void setWrites(on, snap?.results ?? true)} />
            </div>
            <div className="flex items-center justify-between gap-3">
              <Label htmlFor="source-results" className="font-normal">Post the result on the Task when a card is done</Label>
              <Switch id="source-results" checked={snap?.results ?? true} onCheckedChange={(on) => void setWrites(snap?.status_writes ?? true, on)} />
            </div>
            {snap?.knowledge && <SourceKnowledgeSettings knowledge={snap.knowledge} />}
            <p className="border-t pt-3 text-xs text-muted-foreground">
              To bring work in, label a Task <span className="font-mono">factory</span>, or press Send to Factory on the Task in dpaperwork.
            </p>
            {!changingAccount && (
              <Button type="button" variant="ghost" size="sm" className="self-start" onClick={() => setChangingAccount(true)}>
                Change account or Project
              </Button>
            )}
          </div>
        )}

        {kind === "dpaperwork" && (!connectedHere || changingAccount) && (
          <div className="flex flex-col gap-3 rounded-md border bg-muted p-3">
            {!account && <DpaperworkSignIn onSignedIn={signedIn} />}
            {account && (
              <fieldset className="flex flex-col gap-2">
                <legend className="mb-1 text-sm">
                  Projects in {account.workspace}, as {account.you}
                </legend>
                {account.projects.length === 0 ? (
                  <p className="text-xs text-muted-foreground">This account opens no Project.</p>
                ) : (
                  <div className="flex max-h-40 flex-col gap-2 overflow-y-auto">
                    {account.projects.map((p) => (
                      <div key={p.id} className="flex items-center gap-2">
                        <Checkbox
                          id={`source-project-${p.id}`}
                          checked={picked.includes(p.id)}
                          onCheckedChange={(on) => setPicked((all) => (on === true ? [...all, p.id] : all.filter((id) => id !== p.id)))}
                        />
                        <Label htmlFor={`source-project-${p.id}`} className="font-normal">
                          {p.name}
                          {picked.length > 1 && picked[0] === p.id && <span className="text-muted-foreground"> (new cards go here)</span>}
                        </Label>
                      </div>
                    ))}
                  </div>
                )}
                <p className="text-xs text-muted-foreground">Tick the Projects to follow, then press Connect.</p>
              </fieldset>
            )}
          </div>
        )}

        {changed && (
          <p className="text-sm text-muted-foreground">
            Cards already on the board stay, with their work. They stop following where they came from, and finishing one changes nothing there.
            {current?.kind === "dpaperwork" && " The dpaperwork sign-in is removed from this computer."}
          </p>
        )}
        {error && (
          <div role="alert" className="rounded-md border border-status-danger-border bg-status-danger-muted px-2.5 py-2 text-xs text-status-danger-fg">
            {error}
          </div>
        )}

        <DialogFooter>
          <Button variant="ghost" onClick={() => setOpen(false)}>
            {changed || account ? "Cancel" : "Close"}
          </Button>
          <Button onClick={() => void save()} disabled={busy || (needsAccount ? !account || !picked.length : !changed)}>
            {needsAccount ? "Connect" : "Save"}
          </Button>
        </DialogFooter>
      </DialogContent>
    </Dialog>
  );
}
