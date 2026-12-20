import { useState } from "react";
import { FolderOpen } from "lucide-react";
import { Button } from "@/components/ui/button";
import { FolderField } from "@/components/newfactory/steps";
import type { FactoryCommand } from "@/lib/engine";

/**
 * Start from a home that already holds a Factory (a `.factory` folder, in a repo checkout or a
 * plain folder). The engine reads its Factory file into the draft; a home without one says so
 * in plain words and the draft is not started.
 */
export function LinkHomeCard({ busy, act }: { busy: boolean; act: (...commands: FactoryCommand[]) => Promise<boolean> }) {
  const [folder, setFolder] = useState("");
  const [open, setOpen] = useState(false);
  return (
    <div className="flex flex-col gap-3 p-4">
      <div
        className={open ? "flex flex-wrap items-start gap-3" : "flex cursor-pointer flex-wrap items-start gap-3"}
        onClick={() => !open && !busy && setOpen(true)}
      >
        <FolderOpen aria-hidden className="mt-0.5 size-4 text-muted-foreground" />
        <div className="min-w-[14rem] flex-1">
          <p className="text-sm font-medium">Link a home that already holds a Factory</p>
          <p className="text-sm text-muted-foreground">
            Pick a repo checkout or a folder with a <span className="font-mono text-xs">.factory</span> folder in it. Its name, Codebases, Blueprint and Source fill in, and you
            confirm each step. Nothing already there is written again.
          </p>
        </div>
        {!open && (
          <Button variant="outline" disabled={busy} onClick={(e) => (e.stopPropagation(), setOpen(true))}>
            Choose a folder
          </Button>
        )}
      </div>
      {open && (
        <>
          <FolderField id="link-folder" label="Folder that holds the Factory" value={folder} onChange={setFolder} />
          <div>
            <Button disabled={busy || !folder.trim()} onClick={() => void act({ type: "start_draft", start: { type: "link", folder } })}>
              Link it
            </Button>
          </div>
        </>
      )}
    </div>
  );
}
