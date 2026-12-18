import { useEffect, useState } from "react";
import { Check, ChevronsUpDown, Lock } from "lucide-react";
import { Button } from "@/components/ui/button";
import { Command, CommandEmpty, CommandInput, CommandItem, CommandList } from "@/components/ui/command";
import { Input } from "@/components/ui/input";
import { Popover, PopoverContent, PopoverTrigger } from "@/components/ui/popover";
import { repos as reposApi, type RepoChoice } from "@/lib/engine";
import { useGithubAuth } from "@/lib/useGithubAuth";
import { cn } from "@/lib/utils";

/** Plain substring match, so a short search does not match by scattered letters. */
const matches = (value: string, search: string) => (!search.trim() || value.toLowerCase().includes(search.trim().toLowerCase()) ? 1 : 0);

/**
 * One GitHub repo, chosen from the signed-in account's own list with a search box. `value` is
 * `owner/name` or empty. When the list cannot be had (signed out, offline) it falls back to a
 * box to type `owner/name` in, so nothing is blocked.
 */
export function RepoSelect({ id, value, onChange, placeholder = "Choose a repo", optional }: { id: string; value: string; onChange: (repo: string) => void; placeholder?: string; optional?: boolean }) {
  const auth = useGithubAuth();
  const signedIn = !!auth.status && auth.status.via !== "signed_out";
  const [rows, setRows] = useState<RepoChoice[] | null>(null);
  const [failed, setFailed] = useState(false);
  const [open, setOpen] = useState(false);

  useEffect(() => {
    if (!signedIn) return;
    let live = true;
    setFailed(false);
    reposApi.list().then(
      (found) => live && setRows(found),
      () => live && setFailed(true),
    );
    return () => {
      live = false;
    };
  }, [signedIn, auth.status?.login]);

  if (!signedIn || failed) {
    return <Input id={id} value={value} placeholder="owner/name" onChange={(e) => onChange(e.target.value)} autoComplete="off" />;
  }

  return (
    <Popover open={open} onOpenChange={setOpen}>
      <PopoverTrigger asChild>
        <Button id={id} variant="outline" role="combobox" aria-expanded={open} className="w-full justify-between font-normal">
          <span className={cn("truncate", !value && "text-muted-foreground")}>{value || placeholder}</span>
          <ChevronsUpDown aria-hidden className="text-muted-foreground" />
        </Button>
      </PopoverTrigger>
      <PopoverContent className="w-[var(--radix-popover-trigger-width)] p-0" align="start">
        <Command filter={matches}>
          <CommandInput placeholder="Search your repos" aria-label="Search your repos" />
          <CommandList className="max-h-64">
            <CommandEmpty>{rows === null ? "Loading your repos..." : "No repo matches that search."}</CommandEmpty>
            {optional && value && (
              <CommandItem
                value="  none"
                onSelect={() => {
                  onChange("");
                  setOpen(false);
                }}
              >
                <span className="text-muted-foreground">No repo</span>
              </CommandItem>
            )}
            {(rows ?? []).map((r) => (
              <CommandItem
                key={r.full_name}
                value={r.full_name}
                onSelect={() => {
                  onChange(r.full_name);
                  setOpen(false);
                }}
              >
                <Check aria-hidden className={cn("size-4", r.full_name === value ? "opacity-100" : "opacity-0")} />
                <span className="min-w-0 flex-1 truncate">{r.full_name}</span>
                {r.private && (
                  <>
                    <Lock className="size-3.5 text-muted-foreground" aria-hidden />
                    <span className="sr-only">Private</span>
                  </>
                )}
              </CommandItem>
            ))}
          </CommandList>
        </Command>
      </PopoverContent>
    </Popover>
  );
}
