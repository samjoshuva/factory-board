import { useState } from "react";
import { Check, ChevronsUpDown, Plus, Trash2 } from "lucide-react";
import { toast } from "sonner";
import { AlertDialog, AlertDialogCancel, AlertDialogContent, AlertDialogDescription, AlertDialogFooter, AlertDialogHeader, AlertDialogTitle } from "@/components/ui/alert-dialog";
import { Button } from "@/components/ui/button";
import { DropdownMenu, DropdownMenuContent, DropdownMenuItem, DropdownMenuLabel, DropdownMenuSeparator, DropdownMenuTrigger } from "@/components/ui/dropdown-menu";
import { message } from "@/lib/message";
import { navigate, openSettings } from "@/lib/route";
import { useFactories } from "@/lib/useFactories";

/**
 * The Factory this board belongs to, in the board's frame: opens a list of the Factories to switch
 * between, and "New factory". With no Factory listed it falls back to the connected folder.
 */
export function FactorySwitcher({ fallback, folder }: { fallback: string; folder: string }) {
  const { list, openId, open, remove } = useFactories();
  const [busy, setBusy] = useState(false);
  const [removing, setRemoving] = useState(false);
  const current = list.find((f) => f.id === openId);

  if (!current) {
    return (
      <Button variant="ghost" size="sm" className="h-7 min-w-0 px-1.5 text-sm font-medium text-muted-foreground" title={folder || undefined} onClick={() => openSettings("project")}>
        <span className="truncate">{fallback || "Connect a project"}</span>
      </Button>
    );
  }

  const choose = async (id: string) => {
    setBusy(true);
    try {
      await open(id);
    } catch (e) {
      toast.error("Could not open that Factory", { description: message(e) });
    } finally {
      setBusy(false);
    }
  };

  const confirmRemove = async () => {
    setBusy(true);
    try {
      await remove(current.id);
      setRemoving(false);
      toast.success(`${current.name} was removed`, { description: "Its folders, repos and the work it read are untouched." });
    } catch (e) {
      setRemoving(false);
      toast.error("Could not remove that Factory", { description: message(e) });
    } finally {
      setBusy(false);
    }
  };

  return (
    <>
    <DropdownMenu>
      <DropdownMenuTrigger asChild>
        <Button variant="ghost" size="sm" disabled={busy} aria-label={`Factory: ${current.name}. Switch Factory`} className="h-7 min-w-0 gap-1 px-1.5 text-sm font-medium text-foreground">
          <span className="truncate">{current.name}</span>
          <ChevronsUpDown className="!size-3.5 shrink-0 text-muted-foreground" aria-hidden />
        </Button>
      </DropdownMenuTrigger>
      <DropdownMenuContent align="start" className="w-72">
        <DropdownMenuLabel className="font-mono text-xs font-normal uppercase tracking-widest text-muted-foreground">Factories</DropdownMenuLabel>
        {list.map((f) => (
          <DropdownMenuItem key={f.id} onSelect={() => void choose(f.id)} className="items-start gap-2">
            <Check className={f.id === openId ? "mt-0.5 shrink-0" : "mt-0.5 shrink-0 opacity-0"} aria-hidden />
            <span className="min-w-0 flex-1">
              <span className="block truncate font-medium">{f.name}</span>
              <span className="block truncate text-xs text-muted-foreground">
                {f.codebases.length === 1 ? "1 Codebase" : `${f.codebases.length} Codebases`}
                {f.description ? `. ${f.description}` : ""}
              </span>
            </span>
          </DropdownMenuItem>
        ))}
        <DropdownMenuSeparator />
        <DropdownMenuItem onSelect={() => navigate("new-factory")}>
          <Plus aria-hidden /> New factory
        </DropdownMenuItem>
        {list.length > 1 && (
          <DropdownMenuItem onSelect={() => setRemoving(true)} className="text-status-danger-fg focus:text-status-danger-fg">
            <Trash2 aria-hidden /> Remove this Factory
          </DropdownMenuItem>
        )}
      </DropdownMenuContent>
    </DropdownMenu>
    <AlertDialog open={removing} onOpenChange={setRemoving}>
      <AlertDialogContent>
        <AlertDialogHeader>
          <AlertDialogTitle>Remove {current.name}?</AlertDialogTitle>
          <AlertDialogDescription>
            Its board goes from this app: the cards, their runs and their proof. Your folders, repos, branches and pull requests stay, and so does the work it read from GitHub or dpaperwork. This cannot be undone.
          </AlertDialogDescription>
        </AlertDialogHeader>
        <AlertDialogFooter>
          <AlertDialogCancel disabled={busy}>Keep it</AlertDialogCancel>
          <Button variant="destructive" disabled={busy} onClick={() => void confirmRemove()}>
            Remove {current.name}
          </Button>
        </AlertDialogFooter>
      </AlertDialogContent>
    </AlertDialog>
    </>
  );
}
