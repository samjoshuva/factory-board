import { useEffect, useState } from "react";
import { Loader2 } from "lucide-react";
import { toast } from "sonner";
import { Button } from "@/components/ui/button";
import { Dialog, DialogContent, DialogDescription, DialogFooter, DialogHeader, DialogTitle } from "@/components/ui/dialog";
import { Input } from "@/components/ui/input";
import { Label } from "@/components/ui/label";
import { RadioGroup, RadioGroupItem } from "@/components/ui/radio-group";
import { Select, SelectContent, SelectItem, SelectTrigger, SelectValue } from "@/components/ui/select";
import { Switch } from "@/components/ui/switch";
import { source, type SourceAccount, type SourceChoice } from "@/lib/engine";
import { refreshSync, syncNow, toastResult, useSourcePanel, useSyncSnapshot } from "@/lib/syncStatus";

type Kind = SourceChoice["kind"];

const CHOICES: { value: Kind; name: string; about: string }[] = [
  { value: "github", name: "GitHub issues", about: "Issues of the connected repo." },
  { value: "dpaperwork", name: "dpaperwork Tasks", about: "Tasks of one Project. Their status and result are written back." },
  { value: "none", name: "Neither", about: "You add cards on the board." },
];

const message = (e: unknown) => (e instanceof Error ? e.message : String(e));

/** Where the Project's work comes from. Code still goes to the connected repo, whichever this is. */
export function SourcePanel() {
  const [open, setOpen] = useSourcePanel();
  const snap = useSyncSnapshot();
  const current = snap?.source;
  const [kind, setKind] = useState<Kind>("github");
  const [address, setAddress] = useState("");
  const [token, setToken] = useState("");
  const [account, setAccount] = useState<SourceAccount | null>(null);
  const [project, setProject] = useState("");
  const [error, setError] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);

  useEffect(() => {
    if (!open) return;
    setKind(current?.kind ?? "github");
    setAddress(current?.kind === "dpaperwork" ? current.address : "");
    setToken("");
    setAccount(null);
    setError(null);
    // Only when it opens: a pass finishing underneath must not reset the draft.
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [open]);

  const connectedHere = current?.kind === "dpaperwork" && kind === "dpaperwork" && !token;
  const changed = current !== undefined && kind !== current.kind;
  const needsAccount = kind === "dpaperwork" && !connectedHere;

  const find = async () => {
    setBusy(true);
    setError(null);
    try {
      const found = await source.projects(address, token);
      setAccount(found);
      setProject(found.projects[0]?.id ?? "");
    } catch (e) {
      setAccount(null);
      setError(message(e));
    } finally {
      setBusy(false);
    }
  };

  const save = async () => {
    setBusy(true);
    setError(null);
    try {
      if (needsAccount) {
        const picked = account?.projects.find((p) => p.id === project);
        if (!picked) return;
        await source.connect(address, token, picked);
      } else if (changed) {
        await source.choose({ kind } as SourceChoice);
      }
      setToken("");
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
      <DialogContent className="max-w-md">
        <DialogHeader>
          <DialogTitle>Where work comes from</DialogTitle>
          <DialogDescription>Branches and pull requests stay with the connected repo, whichever you choose.</DialogDescription>
        </DialogHeader>

        <RadioGroup value={kind} onValueChange={(v) => setKind(v as Kind)} aria-label="Where work comes from" className="gap-3">
          {CHOICES.map((c) => (
            <div key={c.value} className="flex items-start gap-3">
              <RadioGroupItem value={c.value} id={`source-${c.value}`} />
              <Label htmlFor={`source-${c.value}`} className="flex flex-col gap-0.5 font-normal">
                <span className="font-medium">{c.name}</span>
                <span className="text-xs text-muted-foreground">{c.about}</span>
              </Label>
            </div>
          ))}
        </RadioGroup>

        {kind === "dpaperwork" && connectedHere && current?.kind === "dpaperwork" && (
          <div className="flex flex-col gap-3 rounded-md border bg-muted p-3">
            <p className="text-sm">
              Connected to <span className="font-medium">{current.project_name}</span>.
            </p>
            <div className="flex items-center justify-between gap-3">
              <Label htmlFor="source-status" className="font-normal">Write the Task's status as its card moves</Label>
              <Switch id="source-status" checked={snap?.status_writes ?? true} onCheckedChange={(on) => void setWrites(on, snap?.results ?? true)} />
            </div>
            <div className="flex items-center justify-between gap-3">
              <Label htmlFor="source-results" className="font-normal">Post the result on the Task when a card is done</Label>
              <Switch id="source-results" checked={snap?.results ?? true} onCheckedChange={(on) => void setWrites(snap?.status_writes ?? true, on)} />
            </div>
          </div>
        )}

        {kind === "dpaperwork" && (
          <form
            className="flex flex-col gap-3 rounded-md border bg-muted p-3"
            onSubmit={(e) => {
              e.preventDefault();
              void find();
            }}
          >
            {connectedHere && <p className="text-xs text-muted-foreground">To use another Project or token, paste a token.</p>}
            <div className="flex flex-col gap-1">
              <Label htmlFor="source-address">Address</Label>
              <Input id="source-address" value={address} onChange={(e) => { setAddress(e.target.value); setAccount(null); }} placeholder="https://.../api/workspaces/.../mcp" autoComplete="off" />
            </div>
            <div className="flex flex-col gap-1">
              <Label htmlFor="source-token">Token</Label>
              <Input id="source-token" type="password" value={token} onChange={(e) => { setToken(e.target.value); setAccount(null); }} autoComplete="off" />
              <p className="text-xs text-muted-foreground">Both are on dpaperwork's Settings, MCP page. The token is kept in your keychain.</p>
            </div>
            <Button type="submit" size="sm" variant="outline" className="self-start" disabled={busy || !address.trim() || !token.trim()}>
              {busy && <Loader2 className="animate-spin motion-reduce:animate-none" />}
              Show Projects
            </Button>
            {account && (
              <div className="flex flex-col gap-1">
                <Label htmlFor="source-project">
                  Project in {account.workspace}, as {account.you}
                </Label>
                {account.projects.length === 0 ? (
                  <p className="text-xs text-muted-foreground">This token opens no Project.</p>
                ) : (
                  <Select value={project} onValueChange={setProject}>
                    <SelectTrigger id="source-project" className="h-8">
                      <SelectValue />
                    </SelectTrigger>
                    <SelectContent>
                      {account.projects.map((p) => (
                        <SelectItem key={p.id} value={p.id}>
                          {p.name}
                        </SelectItem>
                      ))}
                    </SelectContent>
                  </Select>
                )}
              </div>
            )}
          </form>
        )}

        {changed && (
          <p className="text-sm text-muted-foreground">
            Cards already on the board stay, with their work. They stop following where they came from, and finishing one changes nothing there.
            {current?.kind === "dpaperwork" && " The dpaperwork token is removed from this computer."}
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
          <Button onClick={() => void save()} disabled={busy || (needsAccount ? !account || !project : !changed)}>
            {needsAccount ? "Connect" : "Save"}
          </Button>
        </DialogFooter>
      </DialogContent>
    </Dialog>
  );
}
