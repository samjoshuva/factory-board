import { useCallback, useState, type ReactNode } from "react";
import { Button } from "@/components/ui/button";
import { Dialog, DialogContent, DialogDescription, DialogFooter, DialogHeader, DialogTitle } from "@/components/ui/dialog";
import { isDemo, repos as reposApi } from "@/lib/engine";

/** The demo has no native picker: this small dialog lists pretend folders instead. */
function DemoFolderDialog({ onDone }: { onDone: (path: string | null) => void }) {
  const folders = reposApi.demoFolders();
  return (
    <Dialog open onOpenChange={(open) => !open && onDone(null)}>
      <DialogContent className="max-w-md">
        <DialogHeader>
          <DialogTitle>Choose a folder</DialogTitle>
          <DialogDescription>The demo has no file system, so these pretend folders stand in for your system's picker.</DialogDescription>
        </DialogHeader>
        <ul className="flex flex-col gap-1">
          {folders.map((f) => (
            <li key={f.path}>
              <Button variant="ghost" className="h-auto w-full flex-col items-start gap-0.5 px-2.5 py-2 text-left" onClick={() => onDone(f.path)}>
                <span className="w-full truncate font-medium">{f.path}</span>
                <span className="text-xs font-normal text-muted-foreground">{f.github ? `Origin: ${f.github}` : "Not a git repo"}</span>
              </Button>
            </li>
          ))}
        </ul>
        <DialogFooter>
          <Button variant="outline" onClick={() => onDone(null)}>
            Cancel
          </Button>
        </DialogFooter>
      </DialogContent>
    </Dialog>
  );
}

/** Ask for a folder: the system's picker, or the demo's list. Render `dialog` where it is used. */
export function usePickFolder(): { pick: (start?: string) => Promise<string | null>; dialog: ReactNode } {
  const [done, setDone] = useState<((path: string | null) => void) | null>(null);
  const pick = useCallback(
    (start?: string): Promise<string | null> =>
      isDemo ? new Promise((resolve) => setDone(() => (path: string | null) => (setDone(null), resolve(path)))) : reposApi.chooseFolder(start),
    [],
  );
  return { pick, dialog: done && <DemoFolderDialog onDone={done} /> };
}
