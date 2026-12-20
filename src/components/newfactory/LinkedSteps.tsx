import { useEffect, useState } from "react";
import { Card } from "@/components/ui/card";
import { Input } from "@/components/ui/input";
import { Label } from "@/components/ui/label";
import { Textarea } from "@/components/ui/textarea";
import { FolderField, type StepProps } from "@/components/newfactory/steps";
import type { DraftView } from "@/lib/engine";

function Heading({ title, children }: { title: string; children: React.ReactNode }) {
  return (
    <div className="flex flex-col gap-1.5">
      <h1 className="text-xl font-semibold">{title}</h1>
      <p className="max-w-[65ch] text-sm text-muted-foreground">{children}</p>
    </div>
  );
}

/**
 * The Factory step for a linked home. The name and description come from its Factory file; each
 * Codebase it lists needs a folder on this machine (found, cloned or picked), and keeps its sentence.
 */
export function LinkedCodebasesStep({ view, setPending }: StepProps & { view: DraftView }) {
  const [name, setName] = useState(view.draft.name);
  const [description, setDescription] = useState(view.draft.description);
  const [rows, setRows] = useState(view.draft.codebases);
  const set = (i: number, patch: Partial<(typeof rows)[number]>) => setRows((all) => all.map((r, j) => (j === i ? { ...r, ...patch } : r)));
  useEffect(() => {
    setPending(
      name.trim() && rows.length && rows.every((r) => r.folder.trim())
        ? [
            { type: "set_draft_factory", name, description },
            { type: "set_draft_codebases", codebases: rows },
          ]
        : [],
    );
    return () => setPending([]);
  }, [name, description, rows, setPending]);
  return (
    <>
      <Heading title="Check the Factory and give each Codebase a folder here">
        This Factory was made elsewhere, so the folders its file lists may not exist on this machine. Pick a folder for each Codebase, or clone it first and pick the copy.
      </Heading>
      <div className="flex flex-col gap-4">
        <div className="flex flex-col gap-1.5">
          <Label htmlFor="linked-name">Name</Label>
          <Input id="linked-name" value={name} onChange={(e) => setName(e.target.value)} />
        </div>
        <div className="flex flex-col gap-1.5">
          <Label htmlFor="linked-description">Description</Label>
          <Textarea id="linked-description" rows={2} value={description} onChange={(e) => setDescription(e.target.value)} />
        </div>
        {rows.map((r, i) => (
          <Card key={r.name} className="flex flex-col gap-4 p-4">
            <h2 className="font-mono text-xs uppercase tracking-widest text-muted-foreground">Codebase: {r.name}</h2>
            <FolderField id={`linked-folder-${i}`} label="Folder on this machine" value={r.folder} onChange={(folder) => set(i, { folder })} />
            {view.absent_folders.includes(r.folder) && (
              <p role="status" className="text-sm text-status-warning-fg">
                This folder is not on this machine. Choose where its copy is.
              </p>
            )}
            <div className="flex flex-col gap-1.5">
              <Label htmlFor={`linked-owns-${i}`}>What it owns</Label>
              <Input id={`linked-owns-${i}`} value={r.owns} onChange={(e) => set(i, { owns: e.target.value })} />
            </div>
          </Card>
        ))}
      </div>
    </>
  );
}

/** The Blueprint step for a linked home: its own Blueprints file is read, never replaced. */
export function LinkedBlueprintStep({ setPending }: StepProps & { view: DraftView }) {
  useEffect(() => setPending([]), [setPending]);
  return (
    <>
      <Heading title="The Blueprint comes with the home">
        This home already holds its Blueprints file, <span className="font-mono text-xs">.factory/blueprint.toml</span>. It is used as it is and not written again. The review shows
        every phase and command it will run.
      </Heading>
    </>
  );
}

/** The Source step for a linked home: the Factory file's own choice. */
export function LinkedSourceStep({ view, setPending }: StepProps & { view: DraftView }) {
  useEffect(() => setPending([]), [setPending]);
  const kind = view.draft.source?.kind ?? "none";
  const words = { none: "No Source. Work is typed in on the board.", github: "GitHub issues.", dpaperwork: "dpaperwork Tasks." }[kind];
  return (
    <Heading title="Where does work come from?">
      The Factory file says: {words} You can change it in Settings once the Factory exists.
    </Heading>
  );
}
