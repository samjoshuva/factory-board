import { useRef, useState } from "react";
import { Copy, Download, FileUp, Share2 } from "lucide-react";
import { toast } from "sonner";
import { Button } from "@/components/ui/button";
import { Badge } from "@/components/ui/badge";
import { Checkbox } from "@/components/ui/checkbox";
import { Input } from "@/components/ui/input";
import { Textarea } from "@/components/ui/textarea";
import { Dialog, DialogContent, DialogDescription, DialogFooter, DialogHeader, DialogTitle } from "@/components/ui/dialog";
import { engine, type WorkflowImportPreview } from "@/lib/engine";
import { STEP_LABEL } from "@/components/WorkflowPhases";

const message = (e: unknown) => (e instanceof Error ? e.message : String(e));

/** Save one Workflow out as a file to give to another team. */
export function ShareWorkflowButton({ folder, workflow }: { folder: string; workflow: string }) {
  const [text, setText] = useState<string | null>(null);
  const [error, setError] = useState<string | null>(null);
  const open = () => {
    setError(null);
    engine.exportWorkflow(folder, workflow).then(setText, (e) => setError(message(e)));
  };
  const download = () => {
    const url = URL.createObjectURL(new Blob([text ?? ""], { type: "text/plain" }));
    const a = document.createElement("a");
    a.href = url;
    a.download = `${workflow.replace(/[^\w.-]+/g, "-")}.workflow.toml`;
    a.click();
    URL.revokeObjectURL(url);
  };
  return (
    <>
      <Button size="sm" variant="outline" onClick={open}>
        <Share2 /> Share
      </Button>
      {error && <p role="alert" className="text-sm text-status-danger-fg">{error}</p>}
      <Dialog open={text !== null} onOpenChange={(o) => !o && setText(null)}>
        <DialogContent className="max-w-2xl">
          <DialogHeader>
            <DialogTitle>Share {workflow}</DialogTitle>
            <DialogDescription>
              This file holds the phases and commands of this Workflow. Whoever imports it reads every command first, and none of them
              runs until they approve it.
            </DialogDescription>
          </DialogHeader>
          <Textarea readOnly value={text ?? ""} className="h-64 font-mono text-xs" aria-label="Workflow file" />
          <DialogFooter>
            <Button variant="outline" onClick={() => navigator.clipboard.writeText(text ?? "").then(() => toast.success("Copied"))}>
              <Copy /> Copy
            </Button>
            <Button onClick={download}>
              <Download /> Save as file
            </Button>
          </DialogFooter>
        </DialogContent>
      </Dialog>
    </>
  );
}

/** Bring a shared Workflow file into this Project: read it, show every phase and command, then add it. */
export function ImportWorkflowButton({ folder, onImported }: { folder: string; onImported: () => void }) {
  const [open, setOpen] = useState(false);
  const [text, setText] = useState("");
  const [preview, setPreview] = useState<WorkflowImportPreview | null>(null);
  const [name, setName] = useState("");
  const [withoutLabels, setWithoutLabels] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const file = useRef<HTMLInputElement>(null);

  const reset = () => {
    setText("");
    setPreview(null);
    setName("");
    setWithoutLabels(false);
    setError(null);
  };
  const read = (t: string) => {
    setText(t);
    setError(null);
    setName("");
    setWithoutLabels(false);
    engine.previewWorkflowImport(folder, t).then(setPreview, (e) => setError(message(e)));
  };
  const finalName = name.trim() || preview?.workflow || "";
  const taken = !!preview && (name.trim() ? false : preview.name_taken);
  const labelsClash = !!preview && !withoutLabels && preview.label_conflicts.length > 0;
  const ready = !!preview && preview.problems.length === 0 && !taken && !labelsClash;

  const add = () =>
    engine.importWorkflow(folder, text, name.trim() || null, withoutLabels).then(
      () => {
        toast.success(`Imported ${finalName}`, { description: "Its commands are not approved yet. Approve them in the Workflow view." });
        setOpen(false);
        reset();
        onImported();
      },
      (e) => setError(message(e)),
    );

  return (
    <>
      <Button size="sm" variant="outline" onClick={() => setOpen(true)}>
        <FileUp /> Import
      </Button>
      <Dialog
        open={open}
        onOpenChange={(o) => {
          setOpen(o);
          if (!o) reset();
        }}
      >
        <DialogContent className="max-h-[85vh] max-w-2xl overflow-y-auto">
          <DialogHeader>
            <DialogTitle>Import a Workflow</DialogTitle>
            <DialogDescription>
              Choose a file someone shared, or paste its text. You see every phase and command before anything is added, and no command
              runs until you approve it.
            </DialogDescription>
          </DialogHeader>
          <div className="flex items-center gap-2">
            <Input
              ref={file}
              type="file"
              accept=".toml,text/plain"
              className="hidden"
              aria-label="Workflow file"
              onChange={(e) => e.target.files?.[0]?.text().then(read)}
            />
            <Button size="sm" variant="outline" onClick={() => file.current?.click()}>
              <FileUp /> Choose a file
            </Button>
          </div>
          <Textarea
            value={text}
            onChange={(e) => read(e.target.value)}
            placeholder="Or paste the file's text here"
            className="h-28 font-mono text-xs"
            aria-label="Workflow text"
          />
          {error && <p role="alert" className="whitespace-pre-line text-sm text-status-danger-fg">{error}</p>}
          {preview && preview.problems.length > 0 && (
            <div role="alert" className="rounded-md border border-status-danger-border bg-status-danger-muted px-3 py-2 text-sm">
              <p className="font-medium">This file cannot be imported</p>
              {preview.problems.map((p) => (
                <p key={p} className="whitespace-pre-line text-muted-foreground">{p}</p>
              ))}
            </div>
          )}
          {preview && preview.workflow && (
            <div className="flex flex-col gap-2">
              <p className="text-sm font-medium">{finalName}</p>
              <ol className="flex flex-col gap-2">
                {preview.phases.map((p, i) => (
                  <li key={`${i}-${p.phase}`} className="rounded-md border bg-card px-3 py-2">
                    <p className="text-sm font-medium">
                      <span className="mr-2 font-mono text-xs text-muted-foreground">{i + 1}</span>
                      {p.phase}
                    </p>
                    <p className="font-mono text-xs uppercase tracking-wide text-muted-foreground">{STEP_LABEL[p.step]}</p>
                    {p.commands.map((c) => (
                      <div key={c} className="mt-1.5 flex items-center gap-2">
                        <code className="min-w-0 flex-1 break-all rounded-md bg-muted px-2 py-1 font-mono text-xs">{c}</code>
                        <Badge variant="outline">Not approved</Badge>
                      </div>
                    ))}
                  </li>
                ))}
              </ol>
              {preview.labels.length > 0 && (
                <p className="text-sm text-muted-foreground">Cards labelled {preview.labels.join(", ")} would take this Workflow.</p>
              )}
              {taken && (
                <p role="alert" className="text-sm text-status-danger-fg">
                  A Workflow named {preview.workflow} already exists here and is not replaced. Give this one another name.
                </p>
              )}
              {preview.name_taken && (
                <Input value={name} onChange={(e) => setName(e.target.value)} placeholder="Another name" aria-label="Name for the imported Workflow" />
              )}
              {preview.label_conflicts.length > 0 && (
                <label className="flex items-start gap-2 text-sm">
                  <Checkbox className="mt-1" checked={withoutLabels} onCheckedChange={(v) => setWithoutLabels(v === true)} aria-label="Import without its labels" />
                  <span className={labelsClash ? "text-status-danger-fg" : ""}>
                    {preview.label_conflicts.map((c) => `Label ${c.label} is already used by ${c.workflow}`).join(". ")}. Import without its labels.
                  </span>
                </label>
              )}
            </div>
          )}
          <DialogFooter>
            <Button variant="outline" onClick={() => setOpen(false)}>Cancel</Button>
            <Button disabled={!ready} onClick={() => void add()}>Add this Workflow</Button>
          </DialogFooter>
        </DialogContent>
      </Dialog>
    </>
  );
}
