import { forwardRef, useEffect, useImperativeHandle, useRef, useState, type ReactNode } from "react";
import { ChevronDown, ChevronRight, Loader2, Square } from "lucide-react";
import { toast } from "sonner";
import {
  AlertDialog,
  AlertDialogCancel,
  AlertDialogContent,
  AlertDialogDescription,
  AlertDialogFooter,
  AlertDialogHeader,
  AlertDialogTitle,
} from "@/components/ui/alert-dialog";
import { Button } from "@/components/ui/button";
import { Card, Tray, TrayHeader } from "@/components/ui/card";
import { Composer } from "@/components/ui/composer";
import { Kbd } from "@/components/ui/kbd";
import { Label } from "@/components/ui/label";
import { SegmentedControl } from "@/components/ui/segmented";
import { Skeleton } from "@/components/ui/skeleton";
import { ErrorState } from "@/components/card-bits";
import { showGettingStarted } from "@/components/GettingStarted";
import { DiffLines } from "@/components/DiffLines";
import { BlueprintDiagram } from "@/components/BlueprintDiagram";
import { pickBlueprint, Problems, WaySummary, BlueprintPicker } from "@/components/WaySummary";
import { engine, orchestrator, type AgentChoice, type SetupFile, type SetupView, type WayOfWorking } from "@/lib/engine";
import { lineDiff } from "@/lib/lineDiff";
import { message } from "@/lib/message";
import { repoName } from "@/lib/repoFolder";
import { openSettings } from "@/lib/route";
import { focusCapture, overlayOpen, typing } from "@/lib/ui";
import type { Setup } from "@/lib/useSetup";
import { recordUpdate, wayChanges } from "@/lib/wayChanges";

/** What was typed and not sent yet, per project, so leaving the page loses nothing. */
const typed = new Map<string, string>();

function useWords(folder: string, unanswered: string | null) {
  const [words, setWords] = useState(() => typed.get(folder) ?? unanswered ?? "");
  // A run that gave nothing hands its words back, unless something newer is in the box.
  useEffect(() => setWords(typed.get(folder) || unanswered || ""), [folder, unanswered]);
  const set = (text: string) => {
    typed.set(folder, text);
    setWords(text);
  };
  return [words, set] as const;
}

const Column = ({ children }: { children: ReactNode }) => <div className="mx-auto flex w-full max-w-3xl flex-col gap-4 pb-8">{children}</div>;

/**
 * A setup that is not in use yet: the agent drafting it, or the draft to read and accept. Also
 * what the page says while there is nothing to read.
 */
export function SetupDraft({ folder, setup }: { folder: string; setup: Setup }) {
  const { view } = setup;
  if (!folder) {
    return (
      <Scroll>
        <Column>
          <Heading title="This window does not know which folder the board works in">
            Open Settings and choose the Codebase&apos;s folder. A new Factory is made from the new-factory flow.
          </Heading>
          <div>
            <Button variant="outline" onClick={() => openSettings("project")}>
              Open Settings
            </Button>
          </div>
        </Column>
      </Scroll>
    );
  }
  if (setup.error && !setup.loaded) return <Scroll><ErrorState message={setup.error} onRetry={() => void setup.reload()} /></Scroll>;
  if (view?.state === "drafting") return <Scroll><Column><Drafting folder={folder} view={view} progress={setup.progress} onStopped={setup.reload} /></Column></Scroll>;
  if (view?.way) return <ReadDraft key={view.number} folder={folder} view={view} way={view.way} setup={setup} />;
  return <Scroll><Column><Skeleton role="status" aria-label="Reading the project" className="h-72 w-full" /></Column></Scroll>;
}

export const Scroll = ({ children }: { children: ReactNode }) => <div className="min-h-0 flex-1 overflow-y-auto px-4 py-6 sm:px-6">{children}</div>;

function Heading({ title, children }: { title: string; children: ReactNode }) {
  return (
    <div className="flex flex-col gap-1.5">
      <h2 className="text-lg font-semibold">{title}</h2>
      <p className="max-w-[65ch] text-sm text-muted-foreground">{children}</p>
    </div>
  );
}

/** Claude Code writes the draft, so say early when it is missing. Null while that is not known, or fine. */
function useAgentProblem(): string | null {
  const [agent, setAgent] = useState<AgentChoice | null>(null);
  useEffect(() => {
    let live = true;
    const read = () => void orchestrator.agents().then((all) => live && setAgent(all.find((a) => a.id === "claude") ?? null), () => undefined);
    read();
    window.addEventListener("focus", read);
    return () => {
      live = false;
      window.removeEventListener("focus", read);
    };
  }, []);
  if (!agent) return null;
  if (!agent.installed) return "Claude Code is not installed on this computer. Install it, then come back to this window.";
  if (!agent.signed_in) return "Claude Code is not signed in. Run claude in a terminal, sign in, then come back to this window.";
  return null;
}

/** A draft that did not finish, said the same way wherever it happens, with the words to send again. */
export function DraftFailure({ setup }: { setup: Setup }) {
  const { view } = setup;
  const [error, setError] = useState<string | null>(null);
  if (!view?.failure) return null;
  const asked = view.asked;
  return (
    <Problems title="The last draft did not finish, so nothing changed" problems={[view.failure, ...(error ? [error] : [])]}>
      {asked && (
        <Button size="sm" variant="outline" className="mt-2" onClick={() => void setup.draft(asked).catch((e) => setError(message(e)))}>
          Try again
        </Button>
      )}
    </Problems>
  );
}

export function Drafting({ folder, view, progress, onStopped }: { folder: string; view: SetupView; progress: string[]; onStopped: () => Promise<void> }) {
  const [stopping, setStopping] = useState(false);
  return (
    <>
      <Heading title={view.words.length > 0 ? "Changing the draft" : "Drafting how you work"}>
        Claude Code is reading {repoName(folder)}. It writes nothing to the project. You can leave this page; the draft waits here.
      </Heading>
      <Tray>
        <TrayHeader>
          <span className="flex items-center gap-2">
            <Loader2 className="size-3.5 animate-spin motion-reduce:animate-none" aria-hidden /> Working
          </span>
          <Button
            size="sm"
            variant="outline"
            className="h-7 font-sans normal-case tracking-normal"
            disabled={stopping}
            onClick={() => {
              setStopping(true);
              void engine.stopSetup().then(onStopped, onStopped);
            }}
          >
            <Square /> {stopping ? "Stopping" : "Stop"}
          </Button>
        </TrayHeader>
        <Card className="flex flex-col gap-3 px-4 py-3 text-sm">
          <div>
            <p className="font-mono text-xs uppercase tracking-widest text-muted-foreground">You asked</p>
            <p className="whitespace-pre-line">{view.asked}</p>
          </div>
          <ul aria-live="polite" aria-label="Progress" className="flex min-h-28 flex-col gap-1 border-t pt-3 text-muted-foreground">
            {progress.length === 0 && <li>Starting Claude Code</li>}
            {progress.map((line, i) => (
              <li key={`${i}-${line}`} className={i === progress.length - 1 ? "text-foreground" : undefined}>
                {line}
              </li>
            ))}
          </ul>
        </Card>
      </Tray>
    </>
  );
}

/** A draft to read: what the files in it do, the files themselves, and the box to change it in. */
function ReadDraft({ folder, view, way, setup }: { folder: string; view: SetupView; way: WayOfWorking; setup: Setup }) {
  const [tab, setTab] = useState<"summary" | "diagram" | "files">("summary");
  const [picked, setPicked] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [confirm, setConfirm] = useState(false);
  const shown = pickBlueprint(way, picked);
  const commands = way.commands.reduce((n, p) => n + p.commands.filter((c) => !c.approved).length, 0);
  const files = view.files.length;
  // Against what the project does now; a first setup has nothing to differ from.
  const changes = setup.way?.set_up ? wayChanges(setup.way, way) : null;

  const run = async (action: () => Promise<unknown>) => {
    setBusy(true);
    setError(null);
    try {
      await action();
      await setup.reload();
      return true;
    } catch (e) {
      setError(message(e));
      return false;
    } finally {
      setBusy(false);
    }
  };
  const accept = async () => {
    const accepting = async () => {
      await engine.acceptSetup(folder, view.number);
      if (changes) recordUpdate(folder, changes);
    };
    if (!(await run(accepting))) return;
    if (!setup.way?.set_up) showGettingStarted();
    toast.success(`${repoName(folder)} now works this way`, {
      description: "Write down the first piece of work and it goes through these phases.",
      action: { label: "Add work", onClick: focusCapture },
    });
  };

  return (
    <>
      <Scroll>
        <Column>
          <div className="flex flex-wrap items-start gap-3">
            <div className="min-w-0 flex-1 basis-72">
              {setup.way?.set_up ? (
                <Heading title="Review the change">Nothing is written yet. The steps that differ from now are marked. Use it when it is right, or discard it.</Heading>
              ) : (
                <Heading title="Is this how you work?">Nothing is written yet. Read it, say what is wrong, and use it when it is right.</Heading>
              )}
            </div>
            <SegmentedControl
              label="View"
              value={tab}
              onChange={setTab}
              options={[
                { value: "summary", label: "Summary" },
                { value: "diagram", label: "Diagram" },
                { value: "files", label: `Files to write (${files})` },
              ]}
            />
          </div>
          {view.failure && <Problems title="The last change did not finish, so this is the draft before it" problems={[view.failure]} />}
          <Problems title="It cannot be used yet. Say what to change, or ask to have this fixed" problems={view.problems} />
          <BlueprintPicker way={way} value={picked} onChange={setPicked} />
          {tab === "summary" && (
            <>
              {(view.summary || view.notes.length > 0) && (
                <section aria-label="Notes on the draft" className="flex flex-col gap-2 rounded-md border bg-card px-4 py-3 text-sm">
                  {view.summary && (
                    <>
                      <h3 className="font-mono text-xs uppercase tracking-widest text-muted-foreground">Claude Code says</h3>
                      <p className="max-w-[68ch] whitespace-pre-line">{view.summary}</p>
                    </>
                  )}
                  {view.notes.map((n) => (
                    <p key={n} className="max-w-[68ch] text-muted-foreground">{n}</p>
                  ))}
                </section>
              )}
              <WaySummary way={way} picked={picked} changes={changes} />
            </>
          )}
          {tab === "diagram" && shown && <BlueprintDiagram diagram={shown.diagram} label={`State diagram of the ${shown.name} blueprint`} />}
          {tab === "files" && <Files files={view.files} />}
        </Column>
      </Scroll>
      <ChangeBox
        folder={folder}
        setup={setup}
        note={
          files === 0
            ? "The project already works this way."
            : `Using it writes ${files} ${files === 1 ? "file" : "files"} to ${repoName(folder)}${commands ? ` and allows the ${commands === 1 ? "command" : `${commands} commands`} shown in the phases` : ""}.${view.way?.base_branch ? " Nothing is committed." : ""}`
        }
        error={error}
        actions={(changing) => (
          <>
            <Button variant="ghost" disabled={busy} onClick={() => setConfirm(true)}>
              Discard
            </Button>
            <Button variant={changing ? "outline" : "default"} disabled={busy || view.problems.length > 0} onClick={() => void accept()}>
              Use this
            </Button>
          </>
        )}
      />
      <AlertDialog open={confirm} onOpenChange={setConfirm}>
        <AlertDialogContent>
          <AlertDialogHeader>
            <AlertDialogTitle>Discard this draft?</AlertDialogTitle>
            <AlertDialogDescription>The project stays as it is. Another draft takes another agent run.</AlertDialogDescription>
          </AlertDialogHeader>
          <AlertDialogFooter>
            <AlertDialogCancel>Keep it</AlertDialogCancel>
            <Button
              onClick={() => {
                setConfirm(false);
                // What was written stays in the box, to start from again.
                if (!setup.way?.set_up && view.words.length > 0 && !typed.get(folder)) typed.set(folder, view.words.join("\n\n"));
                void run(() => engine.discardSetup());
              }}
            >
              Discard
            </Button>
          </AlertDialogFooter>
        </AlertDialogContent>
      </AlertDialog>
    </>
  );
}

const SUGGESTIONS = ["Let small fixes skip the plan.", "Ask me before anything touches the database.", "Add a check that must pass before I review."];

/** What the page can ask of the box: focus it, or start a change about one thing. */
export interface ChangeHandle {
  start: (opening?: string) => void;
}

/**
 * The box at the foot of the page that changes a setup in words. One line until it is used, so the
 * page above keeps its height. `about` is the Blueprint being looked at, when there is more than one.
 */
export const ChangeBox = forwardRef<
  ChangeHandle,
  {
    folder: string;
    setup: Setup;
    note: string;
    about?: string;
    /** Say the note even while the box is closed, because an action beside it depends on it. */
    error?: string | null;
    actions?: (changing: boolean) => ReactNode;
  }
>(function ChangeBox({ folder, setup, note, about, error, actions }, ref) {
  const [words, setWords] = useWords(folder, setup.view?.asked ?? null);
  const [busy, setBusy] = useState(false);
  const [focused, setFocused] = useState(false);
  const [refused, setRefused] = useState<string | null>(null);
  const agentProblem = useAgentProblem();
  const changing = words.trim() !== "";
  const open = focused || changing || !!refused;
  const box = useRef<HTMLTextAreaElement>(null);

  const start = (opening?: string) => {
    if (opening) setWords(words.trim() ? `${words.trimEnd()}\n${opening}` : opening);
    requestAnimationFrame(() => {
      const el = box.current;
      el?.focus();
      el?.setSelectionRange(el.value.length, el.value.length);
    });
  };
  useImperativeHandle(ref, () => ({ start }));

  useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      if (e.key !== "/" || e.shiftKey || e.metaKey || e.ctrlKey || e.altKey || typing(e.target) || overlayOpen()) return;
      e.preventDefault();
      box.current?.focus();
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, []);

  const change = async () => {
    if (!changing || busy || agentProblem) return;
    setBusy(true);
    setRefused(null);
    const sent = words;
    typed.delete(folder);
    try {
      // The agent is told what was on screen; it decides whether the change is only about that.
      await setup.draft(about ? `${sent}\n\n(Said while looking at the ${about} Blueprint.)` : sent);
    } catch (e) {
      setWords(sent);
      setRefused(message(e));
    } finally {
      setBusy(false);
    }
  };

  const label = about ? `Say what to change in ${about}` : "Say what to change";

  return (
    <form
      className="border-t bg-background px-4 py-3 sm:px-6"
      onSubmit={(e) => {
        e.preventDefault();
        void change();
      }}
      onBlur={(e) => !e.currentTarget.contains(e.relatedTarget) && setFocused(false)}
    >
      <div className="mx-auto flex w-full max-w-3xl flex-col gap-2">
        <Label htmlFor="setup-change" className={open ? undefined : "sr-only"}>{label}</Label>
        {open && !changing && (
          <ul aria-label="Examples" className="flex flex-wrap gap-1.5">
            {SUGGESTIONS.map((s) => (
              <li key={s}>
                {/* The press must not take focus from the box, or the examples close under the pointer. */}
                <Button type="button" size="sm" variant="outline" onMouseDown={(e) => e.preventDefault()} onClick={() => start(s)}>
                  {s}
                </Button>
              </li>
            ))}
          </ul>
        )}
        <div className="flex items-end gap-2">
          <Composer
            id="setup-change"
            ref={box}
            className="min-w-0 flex-1"
            label={label}
            collapsed={!open}
            keepFocus
            rows={3}
            placeholder={open ? "What should be different?" : label}
            value={words}
            onFocus={() => setFocused(true)}
            onChange={setWords}
            onEscape={() => box.current?.blur()}
            trailing={<Kbd>/</Kbd>}
            onSend={() => void change()}
            sendLabel="Draft the change"
            sendIcon={null}
            busy={busy}
            disabled={!!agentProblem}
            hint={note}
            actions={
              <>
                {changing && (
                  <Button type="button" size="sm" variant="ghost" onClick={() => { setWords(""); typed.delete(folder); box.current?.focus(); }}>
                    Clear
                  </Button>
                )}
                {actions?.(changing)}
              </>
            }
          />
          {!open && actions?.(changing)}
        </div>
        {agentProblem && changing && <p role="status" className="text-sm text-status-warning-fg">{agentProblem}</p>}
        {(error || refused) && <p role="alert" className="whitespace-pre-line text-sm text-status-danger-fg">{refused || error}</p>}
      </div>
    </form>
  );
});

/** Every file the setup writes, in full. What an agent drafted is only known by reading it. */
export function Files({ files }: { files: SetupFile[] }) {
  if (files.length === 0) return <p className="text-sm text-muted-foreground">No file would change.</p>;
  return (
    <Card>
      <ul className="divide-y">
        {files.map((f) => (
          <FileRow key={f.path} file={f} />
        ))}
      </ul>
    </Card>
  );
}

function FileRow({ file }: { file: SetupFile }) {
  const [open, setOpen] = useState(false);
  const diff = file.before === null ? null : lineDiff(file.before, file.text);
  return (
    <li>
      <Button
        variant="ghost"
        aria-expanded={open}
        className="h-auto w-full justify-start gap-2 rounded-none px-4 py-2.5 text-left font-normal"
        onClick={() => setOpen(!open)}
      >
        {open ? <ChevronDown aria-hidden /> : <ChevronRight aria-hidden />}
        <span className="min-w-0 flex-1 truncate font-mono text-xs">{file.path}</span>
        <span className="text-xs text-muted-foreground">{diff ? `${diff.added} added, ${diff.removed} removed` : "New file"}</span>
      </Button>
      {open && (
        <div className="px-4 pb-4">
          {diff ? (
            <DiffLines lines={diff.lines} className="max-h-96" />
          ) : (
            <pre className="max-h-96 overflow-auto whitespace-pre-wrap rounded-md border bg-muted p-3 font-mono text-xs leading-relaxed" tabIndex={0}>{file.text}</pre>
          )}
        </div>
      )}
    </li>
  );
}
