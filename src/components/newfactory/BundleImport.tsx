import { useRef, useState } from "react";
import { FileUp, Inbox } from "lucide-react";
import { Badge } from "@/components/ui/badge";
import { Button } from "@/components/ui/button";
import { Checkbox } from "@/components/ui/checkbox";
import { Input } from "@/components/ui/input";
import { Textarea } from "@/components/ui/textarea";
import { BlueprintDiagram } from "@/components/BlueprintDiagram";
import { factories, type BundleImportView, type FactoryCommand, type ImportSkill } from "@/lib/engine";
import { message } from "@/lib/message";
import { STEP_LABEL } from "@/lib/steps";

/** One skill of a Bundle in full. A skill already in a Codebase is kept: the Bundle's is not written. */
function SkillBlock({ skill }: { skill: ImportSkill }) {
  return (
    <div className="rounded-md border bg-card px-3 py-2">
      <p className="flex flex-wrap items-center gap-2 text-sm">
        <span className="font-mono font-medium">{skill.name}</span>
        {skill.description && <span className="text-muted-foreground">{skill.description}</span>}
        {skill.same && <Badge variant="outline">Already here</Badge>}
      </p>
      {skill.taken && (
        <p role="note" className="mt-1 text-sm text-status-warning-fg">
          A skill named {skill.name} is already in a Codebase with other text. Yours is kept and this one is not written.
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

/** Everything a Bundle holds, in full: the Factory it carries, then every phase, command, skill and instruction. */
export function BundleContents({ view }: { view: BundleImportView }) {
  const { factory, blueprint } = view;
  return (
    <div className="flex flex-col gap-3">
      {factory && (
        <section className="flex flex-col gap-2" aria-label="The Factory in this Bundle">
          <h3 className="font-mono text-xs uppercase tracking-wide text-muted-foreground">Factory</h3>
          <div className="rounded-md border bg-card px-3 py-2">
            <p className="text-sm font-medium">{factory.name}</p>
            {factory.description && <p className="text-sm text-muted-foreground">{factory.description}</p>}
            <ul className="mt-2 flex flex-col gap-1.5" aria-label="Codebases in this Bundle">
              {factory.codebase.map((c) => (
                <li key={c.name} className="text-sm">
                  <span className="font-medium">{c.name}</span>
                  {c.repo && <span className="ml-2 font-mono text-xs text-muted-foreground">{c.repo}</span>}
                  <span className="block text-muted-foreground">{c.owns || "Says nothing about what it owns."}</span>
                </li>
              ))}
            </ul>
            <p className="mt-2 text-sm text-muted-foreground">Source: {factory.source?.kind === "github" ? "GitHub issues" : factory.source?.kind === "dpaperwork" ? "dpaperwork" : "None"}. Folders are chosen on this computer.</p>
          </div>
        </section>
      )}
      {blueprint.blueprint && (
        <section className="flex flex-col gap-2" aria-label="The Blueprint in this Bundle">
          <h3 className="font-mono text-xs uppercase tracking-wide text-muted-foreground">Blueprint: {blueprint.blueprint}</h3>
          <BlueprintDiagram diagram={blueprint.diagram} label={`State diagram of ${blueprint.blueprint}`} />
          <ol className="flex flex-col gap-2">
            {blueprint.phases.map((p, i) => (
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
        </section>
      )}
      {blueprint.skills.length > 0 && (
        <section className="flex flex-col gap-2" aria-label="Skills in this Bundle">
          <h3 className="font-mono text-xs uppercase tracking-wide text-muted-foreground">Skills ({blueprint.skills.length})</h3>
          {blueprint.skills.map((k) => (
            <SkillBlock key={k.name} skill={k} />
          ))}
        </section>
      )}
      {blueprint.instructions && (
        <section className="flex flex-col gap-2" aria-label="Orchestrator instructions in this Bundle">
          <h3 className="font-mono text-xs uppercase tracking-wide text-muted-foreground">Orchestrator instructions</h3>
          <div className="rounded-md border bg-card px-3 py-2">
            {blueprint.instructions.taken && (
              <p role="note" className="mb-1.5 text-sm text-status-warning-fg">Instructions for this Blueprint are already here with other text. Yours are kept and these are not written.</p>
            )}
            <pre className="max-h-48 overflow-auto whitespace-pre-wrap rounded-md bg-muted px-2 py-1.5 font-mono text-xs">{blueprint.instructions.content}</pre>
          </div>
        </section>
      )}
    </div>
  );
}

/** Start from a Bundle file: choose it or paste it, read everything in it, then begin a draft. Nothing is added by reading. */
export function BundleStart({ busy, act, started }: { busy: boolean; act: (...commands: FactoryCommand[]) => Promise<boolean>; started: boolean }) {
  const [open, setOpen] = useState(false);
  const [text, setText] = useState("");
  const [view, setView] = useState<BundleImportView | null>(null);
  const [accepted, setAccepted] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const file = useRef<HTMLInputElement>(null);

  const read = (t: string) => {
    setText(t);
    setError(null);
    setAccepted(false);
    if (!t.trim()) return setView(null);
    factories.previewBundle(t).then(setView, (e) => setError(message(e)));
  };
  const needsReading = !!view && (view.blueprint.skills.length > 0 || !!view.blueprint.instructions);
  const ready = !!view && view.blueprint.problems.length === 0 && (!needsReading || accepted);

  return (
    <div className="flex flex-col gap-3 p-4">
      <div
        className={open || started ? "flex flex-wrap items-start gap-3" : "flex cursor-pointer flex-wrap items-start gap-3"}
        onClick={() => !open && !started && !busy && setOpen(true)}
      >
        <Inbox aria-hidden className="mt-0.5 size-4 text-muted-foreground" />
        <div className="min-w-[14rem] flex-1">
          <p className="text-sm font-medium">Import a Bundle file</p>
          <p className="text-sm text-muted-foreground">
            One file that carries a whole Factory, or only a Blueprint. You read every phase, command, skill and instruction before anything is added, and nothing you already have is replaced.
          </p>
        </div>
        {!open && !started && (
          <Button variant="outline" disabled={busy} onClick={(e) => (e.stopPropagation(), setOpen(true))}>
            Choose a Bundle
          </Button>
        )}
      </div>
      {open && !started && (
        <>
          <div className="flex items-center gap-2">
            <Input ref={file} type="file" accept=".toml,.txt,text/plain" className="hidden" aria-label="Bundle file" onChange={(e) => e.target.files?.[0]?.text().then(read)} />
            <Button size="sm" variant="outline" onClick={() => file.current?.click()}>
              <FileUp aria-hidden /> Choose a file
            </Button>
          </div>
          <Textarea value={text} onChange={(e) => read(e.target.value)} placeholder="Or paste the text here" className="h-28 font-mono text-xs" aria-label="Bundle text" />
          {error && <p role="alert" className="whitespace-pre-line text-sm text-status-danger-fg">{error}</p>}
          {view && view.blueprint.problems.length > 0 && (
            <div role="alert" className="rounded-md border border-status-danger-border bg-status-danger-muted px-3 py-2 text-sm">
              <p className="font-medium">This file cannot be imported</p>
              {view.blueprint.problems.map((p) => (
                <p key={p} className="whitespace-pre-line text-muted-foreground">{p}</p>
              ))}
            </div>
          )}
          {view && view.blueprint.problems.length === 0 && <BundleContents view={view} />}
          {needsReading && (
            <label className="flex items-start gap-2 rounded-md border bg-muted px-3 py-2 text-sm">
              <Checkbox className="mt-1" checked={accepted} onCheckedChange={(v) => setAccepted(v === true)} aria-label="I have read the skills and instructions" />
              <span>I have read every skill and instruction above. They tell an agent how to work, so I accept them before they can run.</span>
            </label>
          )}
          <div className="flex justify-end">
            <Button disabled={busy || !ready} onClick={() => void act({ type: "start_draft", start: { type: "bundle", text } })}>
              {view?.factory ? "Start from this Factory" : "Start from this Blueprint"}
            </Button>
          </div>
        </>
      )}
      {started && <p className="text-sm text-muted-foreground">Discard the draft to start from a Bundle instead.</p>}
    </div>
  );
}
