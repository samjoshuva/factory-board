import { useRef, useState } from "react";
import { Copy, Download, FileUp, Share2 } from "lucide-react";
import { toast } from "sonner";
import { Button } from "@/components/ui/button";
import { Badge } from "@/components/ui/badge";
import { Checkbox } from "@/components/ui/checkbox";
import { Input } from "@/components/ui/input";
import { Textarea } from "@/components/ui/textarea";
import { Dialog, DialogContent, DialogDescription, DialogFooter, DialogHeader, DialogTitle } from "@/components/ui/dialog";
import { engine, type ImportSkill, type WorkflowImportPreview } from "@/lib/engine";
import { message } from "@/lib/message";
import { WorkflowDiagram } from "@/components/WorkflowDiagram";
import { STEP_LABEL } from "@/lib/steps";


/** Save one Workflow out as a file to give to another team. */
export function ShareWorkflowButton({ folder, workflow, disabled }: { folder: string; workflow: string; disabled?: boolean }) {
  const [text, setText] = useState<string | null>(null);
  const [error, setError] = useState<string | null>(null);
  const open = () => {
    setError(null);
    engine.exportWorkflow(folder, workflow).then(setText, (e) => setError(message(e)));
  };
  const files = [...(text ?? "").matchAll(/^=== file: (.+) ===$/gm)].map((m) => m[1]);
  const download = () => {
    const url = URL.createObjectURL(new Blob([text ?? ""], { type: "text/plain" }));
    const a = document.createElement("a");
    a.href = url;
    a.download = `${workflow.replace(/[^\w.-]+/g, "-")}.bundle.txt`;
    a.click();
    URL.revokeObjectURL(url);
  };
  return (
    <>
      <Button size="sm" variant="outline" disabled={disabled} onClick={open}>
        <Share2 /> Share
      </Button>
      {error && <p role="alert" className="text-sm text-status-danger-fg">{error}</p>}
      <Dialog open={text !== null} onOpenChange={(o) => !o && setText(null)}>
        <DialogContent className="max-w-2xl">
          <DialogHeader>
            <DialogTitle>Share {workflow}</DialogTitle>
            <DialogDescription>
              One text file holding this Workflow, the skills its phases name and its Orchestrator instructions. Read it before you send
              it. Whoever imports it reads every phase, command, skill and instruction first, nothing is added until they accept, and no
              command runs until they approve it.
            </DialogDescription>
          </DialogHeader>
          <ul className="flex flex-wrap gap-1.5" aria-label="Files in this bundle">
            {files.map((f) => (
              <li key={f}>
                <Badge variant="outline" className="font-mono">{f}</Badge>
              </li>
            ))}
          </ul>
          <Textarea readOnly value={text ?? ""} className="h-64 font-mono text-xs" aria-label="Workflow bundle" />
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
export function ImportWorkflowButton({ folder, onImported, disabled }: { folder: string; onImported: () => void; disabled?: boolean }) {
  const [open, setOpen] = useState(false);
  const [text, setText] = useState("");
  const [preview, setPreview] = useState<WorkflowImportPreview | null>(null);
  const [name, setName] = useState("");
  const [withoutLabels, setWithoutLabels] = useState(false);
  const [accepted, setAccepted] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const file = useRef<HTMLInputElement>(null);

  const reset = () => {
    setText("");
    setPreview(null);
    setName("");
    setWithoutLabels(false);
    setAccepted(false);
    setError(null);
  };
  const read = (t: string) => {
    setText(t);
    setError(null);
    setName("");
    setWithoutLabels(false);
    setAccepted(false);
    engine.previewWorkflowImport(folder, t).then(setPreview, (e) => setError(message(e)));
  };
  const finalName = name.trim() || preview?.workflow || "";
  const taken = !!preview && (name.trim() ? false : preview.name_taken);
  const labelsClash = !!preview && !withoutLabels && preview.label_conflicts.length > 0;
  const skillClash = !!preview && preview.skills.some((k) => k.taken);
  const instructionsClash = !!preview?.instructions?.taken && !name.trim();
  const needsReading = !!preview && (preview.skills.length > 0 || !!preview.instructions);
  const ready = !!preview && preview.problems.length === 0 && !taken && !labelsClash && !skillClash && !instructionsClash && (!needsReading || accepted);

  const add = () =>
    engine.importWorkflow(folder, text, name.trim() || null, withoutLabels).then(
      () => {
        toast.success(`Imported ${finalName}`, { description: "Its commands are not approved yet. Approve them on this page, where each phase shows its own." });
        setOpen(false);
        reset();
        onImported();
      },
      (e) => setError(message(e)),
    );

  return (
    <>
      <Button size="sm" variant="outline" disabled={disabled} onClick={() => setOpen(true)}>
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
              Choose a bundle or Workflow file someone shared, or paste its text. You see every phase, command, skill and instruction
              before anything is added, nothing you already have is replaced, and no command runs until you approve it.
            </DialogDescription>
          </DialogHeader>
          <div className="flex items-center gap-2">
            <Input
              ref={file}
              type="file"
              accept=".toml,.txt,text/plain"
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
            placeholder="Or paste the text here"
            className="h-28 font-mono text-xs"
            aria-label="Bundle text"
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
              <WorkflowDiagram diagram={preview.diagram} label={`State diagram of ${finalName}`} />
              <ol className="flex flex-col gap-2">
                {preview.phases.map((p, i) => (
                  <li key={`${i}-${p.phase}`} className="rounded-md border bg-card px-3 py-2">
                    <p className="text-sm font-medium">
                      <span className="mr-2 font-mono text-xs text-muted-foreground">{i + 1}</span>
                      {p.phase}
                    </p>
                    <p className="font-mono text-xs uppercase tracking-wide text-muted-foreground">{STEP_LABEL[p.step]}</p>
                    {p.goal && <p className="mt-1 text-sm"><span className="text-muted-foreground">Goal: </span>{p.goal}</p>}
                    {p.done_when && <p className="text-sm"><span className="text-muted-foreground">Done when: </span>{p.done_when}</p>}
                    {p.question && (
                      <p className="text-sm">
                        <span className="text-muted-foreground">Asks you: </span>
                        {p.question.ask}
                        {p.question.when && <span className="text-muted-foreground"> (when {p.question.when})</span>}
                      </p>
                    )}
                    {p.skills.length > 0 && (
                      <p className="mt-1 flex flex-wrap items-center gap-1.5 text-sm">
                        <span className="text-muted-foreground">Skills:</span>
                        {p.skills.map((k) => (
                          <Badge key={k} variant="outline" className="font-mono">{k}</Badge>
                        ))}
                      </p>
                    )}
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
              {(preview.name_taken || preview.instructions?.taken) && (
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
              {preview.skills.length > 0 && (
                <section className="flex flex-col gap-2" aria-label="Skills in this bundle">
                  <h3 className="font-mono text-xs uppercase tracking-wide text-muted-foreground">Skills ({preview.skills.length})</h3>
                  {preview.skills.map((k) => (
                    <SkillBlock key={k.name} skill={k} />
                  ))}
                </section>
              )}
              {preview.instructions && (
                <section className="flex flex-col gap-2" aria-label="Orchestrator instructions in this bundle">
                  <h3 className="font-mono text-xs uppercase tracking-wide text-muted-foreground">Orchestrator instructions</h3>
                  <div className="rounded-md border bg-card px-3 py-2">
                    <p className="mb-1.5 flex items-center gap-2 text-sm">
                      {preview.instructions.same && <Badge variant="outline">Already here</Badge>}
                      {preview.instructions.taken && (
                        <span role="alert" className="text-status-danger-fg">
                          {name.trim()
                            ? `Saved as ${finalName}.`
                            : `${finalName} already has instructions here with other text. They are not replaced: import under another name.`}
                        </span>
                      )}
                    </p>
                    <pre className="max-h-48 overflow-auto whitespace-pre-wrap rounded-md bg-muted px-2 py-1.5 font-mono text-xs">{preview.instructions.content}</pre>
                  </div>
                </section>
              )}
              {needsReading && (
                <label className="flex items-start gap-2 rounded-md border bg-muted px-3 py-2 text-sm">
                  <Checkbox className="mt-1" checked={accepted} onCheckedChange={(v) => setAccepted(v === true)} aria-label="I have read the skills and instructions" />
                  <span>I have read every skill and instruction above. They tell an agent how to work, so I accept them before they can run.</span>
                </label>
              )}
            </div>
          )}
          <DialogFooter>
            <Button variant="outline" onClick={() => setOpen(false)}>Cancel</Button>
            <Button disabled={!ready} onClick={() => void add()}>{needsReading ? "Accept and add" : "Add this Workflow"}</Button>
          </DialogFooter>
        </DialogContent>
      </Dialog>
    </>
  );
}

/** One skill of a bundle in full: its text and each supporting file, with any clash or problem beside it. */
function SkillBlock({ skill }: { skill: ImportSkill }) {
  return (
    <div className="rounded-md border bg-card px-3 py-2">
      <p className="flex flex-wrap items-center gap-2 text-sm">
        <span className="font-mono font-medium">{skill.name}</span>
        {skill.description && <span className="text-muted-foreground">{skill.description}</span>}
        {skill.same && <Badge variant="outline">Already here</Badge>}
      </p>
      {skill.taken && (
        <p role="alert" className="mt-1 text-sm text-status-danger-fg">
          A skill named {skill.name} is already here with other text. It is not replaced: rename or remove yours first.
        </p>
      )}
      {skill.problems.map((p) => (
        <p key={p} role="note" className="mt-1 text-sm text-status-warning-fg">{p}</p>
      ))}
      <pre className="mt-1.5 max-h-48 overflow-auto whitespace-pre-wrap rounded-md bg-muted px-2 py-1.5 font-mono text-xs">{skill.content}</pre>
      {skill.files.map((f) => (
        <div key={f.name} className="mt-1.5">
          <p className="font-mono text-xs text-muted-foreground">{f.name}</p>
          <pre className="max-h-32 overflow-auto whitespace-pre-wrap rounded-md bg-muted px-2 py-1.5 font-mono text-xs">{f.content}</pre>
        </div>
      ))}
    </div>
  );
}
