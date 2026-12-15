import { useCallback, useEffect, useState } from "react";
import { AlertTriangle, BookOpenText, Download, FolderOpen, Pencil, Plus, Trash2 } from "lucide-react";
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
import { Dialog, DialogContent, DialogDescription, DialogFooter, DialogHeader, DialogTitle } from "@/components/ui/dialog";
import { Input } from "@/components/ui/input";
import { Label } from "@/components/ui/label";
import { Skeleton } from "@/components/ui/skeleton";
import { Textarea } from "@/components/ui/textarea";
import { Tray, TrayHeader } from "@/components/ui/card";
import { ErrorState } from "@/components/card-bits";
import { Markdown } from "@/components/Markdown";
import { engine, type InstalledSkill, type Skill } from "@/lib/engine";
import { message } from "@/lib/message";
import { repoForRun } from "@/lib/repoFolder";
import { cn } from "@/lib/utils";


const STARTER = (name: string) =>
  `---\nname: ${name || "my-skill"}\ndescription: Say when an agent should use this skill\n---\n\n# ${name || "My skill"}\n\nWrite the instructions here.\n`;

/** Everything after the front matter, for the formatted view. */

/** The Project's skills: a list, each shown formatted, with create, edit, delete and open in my editor. */
export function SkillsView() {
  const folder = repoForRun();
  const [skills, setSkills] = useState<Skill[] | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [picked, setPicked] = useState<string | null>(null);
  const [creating, setCreating] = useState(false);
  const [copying, setCopying] = useState(false);

  const load = useCallback(async () => {
    if (!folder) {
      setSkills([]);
      return;
    }
    try {
      setSkills(await engine.skills(folder));
      setError(null);
    } catch (e) {
      setError(message(e));
    }
  }, [folder]);
  useEffect(() => {
    void load();
  }, [load]);

  const selected = skills?.find((s) => s.name === picked) ?? skills?.[0] ?? null;

  return (
    <div className="flex min-h-0 flex-1 flex-col">
      <header className="flex flex-wrap items-center gap-x-3 gap-y-2 border-b px-4 py-3 sm:px-6">
        <h2 className="text-xl font-semibold">Skills</h2>
        <span className="font-mono text-xs tabular-nums text-muted-foreground">
          {skills ? `${skills.length} ${skills.length === 1 ? "skill" : "skills"}` : ""}
        </span>
        <span className="flex-1" />
        <Button variant="outline" onClick={() => setCopying(true)} disabled={!folder}>
          <Download /> Copy in an installed skill
        </Button>
        <Button variant="outline" onClick={() => setCreating(true)} disabled={!folder}>
          <Plus /> New skill
        </Button>
      </header>
      <div className="min-h-0 flex-1 overflow-y-auto p-4 sm:p-6">
        {error && !skills ? (
          <ErrorState message={error} onRetry={() => void load()} />
        ) : !skills ? (
          <div className="flex flex-col gap-4" role="status" aria-label="Loading the skills">
            <Skeleton className="h-6 w-1/3" />
            <Skeleton className="h-40 w-full" />
            <span className="sr-only">Loading the skills. They appear in a moment.</span>
          </div>
        ) : skills.length === 0 ? (
          <div className="mx-auto flex max-w-md flex-col items-center gap-3 py-20 text-center">
            <BookOpenText className="size-6 text-muted-foreground" aria-hidden />
            <p className="text-base font-medium">{folder ? "No skills in this Project yet." : "Connect a Project to keep skills in it."}</p>
            <p className="text-sm text-muted-foreground">
              A skill is a folder with a SKILL.md that tells an agent how to do one kind of work. It is kept in the Project, in the same format Claude Code reads.
            </p>
            {folder && (
              <div className="flex flex-wrap justify-center gap-2">
                <Button onClick={() => setCreating(true)}>
                  <Plus /> Write the first skill
                </Button>
                <Button variant="outline" onClick={() => setCopying(true)}>
                  <Download /> Copy in an installed skill
                </Button>
              </div>
            )}
          </div>
        ) : (
          <div className="mx-auto flex max-w-[1200px] flex-col gap-6 lg:flex-row">
            <Tray className="shrink-0 lg:w-72 lg:self-start">
              <TrayHeader>
                <h2>In this Project</h2>
                <span>{skills.length}</span>
              </TrayHeader>
              <ul className="flex flex-col gap-1 rounded-lg border bg-card p-1" aria-label="Skills">
                {skills.map((s) => (
                  <li key={s.name}>
                    <button
                      type="button"
                      aria-current={selected?.name === s.name ? "true" : undefined}
                      onClick={() => setPicked(s.name)}
                      className={cn(
                        "flex w-full flex-col gap-0.5 rounded-md px-3 py-2 text-left text-sm hover:bg-muted focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring",
                        selected?.name === s.name && "bg-muted",
                      )}
                    >
                      <span className="flex items-center gap-2 font-medium">
                        <span className="min-w-0 truncate font-mono">{s.name}</span>
                        {s.problems.length > 0 && (
                          <span className="inline-flex shrink-0 items-center gap-1 text-xs text-status-warning-fg">
                            <AlertTriangle className="size-3.5" aria-hidden />
                            <span className="sr-only">Has problems</span>
                            {s.problems.length}
                          </span>
                        )}
                      </span>
                      <span className="line-clamp-2 text-xs text-muted-foreground">{s.description || "No description"}</span>
                    </button>
                  </li>
                ))}
              </ul>
            </Tray>
            <div className="min-w-0 flex-1">
              {selected && <SkillDetail key={selected.name} skill={selected} folder={folder} onChanged={load} onGone={() => setPicked(null)} />}
            </div>
          </div>
        )}
      </div>
      <CopyInSkill
        open={copying}
        folder={folder}
        onClose={() => setCopying(false)}
        onCopied={(name) => {
          setPicked(name);
          void load();
        }}
      />
      <NewSkill
        open={creating}
        folder={folder}
        onClose={() => setCreating(false)}
        onSaved={(name) => {
          setCreating(false);
          setPicked(name);
          void load();
        }}
      />
    </div>
  );
}

function SkillDetail({ skill, folder, onChanged, onGone }: { skill: Skill; folder: string; onChanged: () => Promise<void>; onGone: () => void }) {
  const [editing, setEditing] = useState(false);
  const [text, setText] = useState(skill.content);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [confirmDelete, setConfirmDelete] = useState(false);

  const save = async () => {
    setBusy(true);
    setError(null);
    try {
      await engine.saveSkill(folder, skill.name, text, skill.content);
      toast.success(`Saved ${skill.name}`);
      setEditing(false);
      await onChanged();
    } catch (e) {
      setError(message(e));
    } finally {
      setBusy(false);
    }
  };
  const remove = async () => {
    setBusy(true);
    try {
      await engine.deleteSkill(folder, skill.name, skill.used_by.length > 0);
      toast.success(`Deleted ${skill.name}`);
      setConfirmDelete(false);
      onGone();
      await onChanged();
    } catch (e) {
      setConfirmDelete(false);
      setError(message(e));
    } finally {
      setBusy(false);
    }
  };
  const open = () => engine.openSkillFolder(folder, skill.name).catch((e) => toast.error("Could not open the folder", { description: message(e) }));

  return (
    <article className="flex flex-col gap-4" aria-label={`Skill ${skill.name}`}>
      <div className="flex flex-wrap items-center gap-2">
        <h2 className="min-w-0 flex-1 truncate font-mono text-lg font-semibold">{skill.name}</h2>
        <Button size="sm" variant="outline" onClick={open}>
          <FolderOpen /> Open folder
        </Button>
        {!editing && (
          <Button size="sm" variant="outline" onClick={() => setEditing(true)}>
            <Pencil /> Edit
          </Button>
        )}
        <Button size="sm" variant="outline" onClick={() => setConfirmDelete(true)}>
          <Trash2 /> Delete
        </Button>
      </div>
      {skill.problems.length > 0 && (
        <ul role="alert" className="flex flex-col gap-1 rounded-lg border border-status-warning-border bg-status-warning-muted px-4 py-3 text-sm text-status-warning-fg">
          {skill.problems.map((p) => (
            <li key={p} className="flex gap-2">
              <AlertTriangle className="mt-0.5 size-4 shrink-0" aria-hidden />
              <span>{p.charAt(0).toUpperCase() + p.slice(1)}</span>
            </li>
          ))}
        </ul>
      )}
      {error && <ErrorState message={error} />}
      <dl className="flex flex-wrap gap-x-8 gap-y-2 text-sm">
        <div>
          <dt className="font-mono text-xs uppercase tracking-widest text-muted-foreground">Used by</dt>
          <dd>{skill.used_by.length ? skill.used_by.join(", ") : "No phase yet"}</dd>
        </div>
        <div>
          <dt className="font-mono text-xs uppercase tracking-widest text-muted-foreground">Supporting files</dt>
          <dd className="font-mono text-xs">{skill.files.length ? skill.files.join(", ") : "None"}</dd>
        </div>
      </dl>
      {editing ? (
        <div className="flex flex-col gap-3">
          <Label htmlFor="skill-text" className="sr-only">
            SKILL.md
          </Label>
          <Textarea id="skill-text" value={text} onChange={(e) => setText(e.target.value)} className="h-96 font-mono text-xs" spellCheck={false} />
          <div className="flex gap-2">
            <Button onClick={() => void save()} disabled={busy || text === skill.content}>
              Save
            </Button>
            <Button
              variant="outline"
              onClick={() => {
                setEditing(false);
                setText(skill.content);
                setError(null);
              }}
            >
              Cancel
            </Button>
          </div>
        </div>
      ) : (
        <div className="rounded-lg border bg-card p-4">
          {skill.description && <p className="mb-3 text-sm text-muted-foreground">{skill.description}</p>}
          <Markdown text={skill.body} breaks={false} />
        </div>
      )}
      <AlertDialog open={confirmDelete} onOpenChange={setConfirmDelete}>
        <AlertDialogContent>
          <AlertDialogHeader>
            <AlertDialogTitle>Delete {skill.name}?</AlertDialogTitle>
            <AlertDialogDescription>
              {skill.used_by.length > 0
                ? `It is used by ${skill.used_by.join(", ")}. Those phases will report a missing skill until you change them. `
                : ""}
              The skill's folder and its supporting files are removed from the Project.
            </AlertDialogDescription>
          </AlertDialogHeader>
          <AlertDialogFooter>
            <AlertDialogCancel>Keep it</AlertDialogCancel>
            <Button variant="destructive" onClick={() => void remove()} disabled={busy}>
              Delete skill
            </Button>
          </AlertDialogFooter>
        </AlertDialogContent>
      </AlertDialog>
    </article>
  );
}

const PLACEHOLDERS = ["Say when an agent should use this skill", "Write the instructions here."];
const NAME = /^[a-z0-9][a-z0-9_-]{0,63}$/;

function NewSkill({ open, folder, onClose, onSaved }: { open: boolean; folder: string; onClose: () => void; onSaved: (name: string) => void }) {
  const [name, setName] = useState("");
  const [text, setText] = useState(STARTER(""));
  const [touched, setTouched] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);
  useEffect(() => {
    if (open) {
      setName("");
      setText(STARTER(""));
      setTouched(false);
      setError(null);
    }
  }, [open]);

  const dirty = name.trim() !== "" || touched;
  const nameProblem = name.trim() && !NAME.test(name.trim()) ? "Use lowercase letters, digits, - and _ (up to 64), for example write-article." : null;
  const unfinished = PLACEHOLDERS.some((p) => text.includes(p));

  const create = async () => {
    setBusy(true);
    setError(null);
    try {
      await engine.saveSkill(folder, name.trim(), text, null);
      toast.success(`Created ${name.trim()}`);
      onSaved(name.trim());
    } catch (e) {
      setError(message(e));
    } finally {
      setBusy(false);
    }
  };

  return (
    <Dialog open={open} onOpenChange={(o) => !o && !dirty && onClose()}>
      {/* What was typed is kept until Cancel: Escape and a click outside do not throw it away. */}
      <DialogContent className="max-w-2xl" onEscapeKeyDown={(e) => dirty && e.preventDefault()} onInteractOutside={(e) => dirty && e.preventDefault()}>
        <DialogHeader>
          <DialogTitle>New skill</DialogTitle>
          <DialogDescription>It is saved as a folder in the Project, with this text as its SKILL.md.</DialogDescription>
        </DialogHeader>
        <div className="flex flex-col gap-1.5">
          <Label htmlFor="skill-name">Name</Label>
          <Input
            id="skill-name"
            value={name}
            placeholder="write-article"
            className="font-mono"
            aria-invalid={!!(nameProblem || error)}
            aria-describedby="skill-name-note"
            onChange={(e) => {
              setName(e.target.value);
              setError(null);
              if (!touched) setText(STARTER(e.target.value.trim()));
            }}
          />
          <p id="skill-name-note" role={error ? "alert" : undefined} className={cn("whitespace-pre-line text-sm", nameProblem || error ? "text-status-danger-fg" : "text-muted-foreground")}>
            {error ?? nameProblem ?? "Lowercase letters, digits, - and _."}
          </p>
        </div>
        <div className="flex flex-col gap-1.5">
          <Label htmlFor="skill-new-text">SKILL.md</Label>
          <Textarea
            id="skill-new-text"
            value={text}
            onChange={(e) => {
              setText(e.target.value);
              setTouched(true);
            }}
            className="h-64 font-mono text-xs"
            spellCheck={false}
          />
          {unfinished && <p className="text-sm text-muted-foreground">Replace the placeholder lines: say when an agent should use it, and write the instructions.</p>}
        </div>
        <DialogFooter>
          <Button variant="outline" onClick={onClose}>
            Cancel
          </Button>
          <Button onClick={() => void create()} disabled={busy || !name.trim() || !!nameProblem || unfinished}>
            Create skill
          </Button>
        </DialogFooter>
      </DialogContent>
    </Dialog>
  );
}

/** Skills installed on this machine, each with a button to copy it (and its supporting files) into the Project. A name the Project already has is never overwritten. */
function CopyInSkill({ open, folder, onClose, onCopied }: { open: boolean; folder: string; onClose: () => void; onCopied: (name: string) => void }) {
  const [list, setList] = useState<InstalledSkill[] | null>(null);
  const [query, setQuery] = useState("");
  const [error, setError] = useState<string | null>(null);
  const [busy, setBusy] = useState<string | null>(null);

  const load = useCallback(async () => {
    try {
      setList(await engine.installedSkills(folder));
      setError(null);
    } catch (e) {
      setError(message(e));
    }
  }, [folder]);
  useEffect(() => {
    if (!open) return;
    setQuery("");
    setError(null);
    void load();
  }, [open, load]);

  const copy = async (s: InstalledSkill) => {
    setBusy(`${s.source}/${s.name}`);
    setError(null);
    try {
      await engine.copySkill(folder, s.name, s.source);
      toast.success(`Copied ${s.name} into the Project`);
      onCopied(s.name);
      await load();
    } catch (e) {
      setError(message(e));
    } finally {
      setBusy(null);
    }
  };
  const shown = (list ?? []).filter((s) => `${s.name} ${s.description} ${s.source}`.toLowerCase().includes(query.trim().toLowerCase()));

  return (
    <Dialog open={open} onOpenChange={(o) => !o && onClose()}>
      <DialogContent className="max-w-2xl">
        <DialogHeader>
          <DialogTitle>Copy in an installed skill</DialogTitle>
          <DialogDescription>
            These are installed on this machine. A copy goes into the Project with its supporting files and is not kept in step with the original. It never replaces a skill of the same name.
          </DialogDescription>
        </DialogHeader>
        <Input aria-label="Filter installed skills" placeholder="Filter by name or place" value={query} onChange={(e) => setQuery(e.target.value)} />
        {error && <ErrorState message={error} />}
        <div className="max-h-80 overflow-y-auto">
          {!list ? (
            <Skeleton className="h-24 w-full" />
          ) : shown.length === 0 ? (
            <p className="py-6 text-center text-sm text-muted-foreground">{list.length === 0 ? "No skills are installed on this machine." : "No installed skill matches."}</p>
          ) : (
            <ul className="flex flex-col gap-1" aria-label="Installed skills">
              {shown.map((s) => (
                <li key={`${s.source}/${s.name}`} className="flex items-start gap-3 rounded-md border bg-card px-3 py-2">
                  <div className="flex min-w-0 flex-1 flex-col gap-0.5">
                    <span className="flex flex-wrap items-baseline gap-x-2">
                      <span className="font-mono text-sm font-medium">{s.name}</span>
                      <span className="font-mono text-xs text-muted-foreground">{s.source}</span>
                    </span>
                    <span className="line-clamp-2 text-xs text-muted-foreground">{s.description || "No description"}</span>
                    {s.files.length > 0 && <span className="font-mono text-xs text-muted-foreground">With {s.files.join(", ")}</span>}
                  </div>
                  {s.in_project ? (
                    <span className="shrink-0 pt-1.5 text-xs text-muted-foreground">Already in this Project</span>
                  ) : (
                    <Button size="sm" variant="outline" disabled={busy !== null} onClick={() => void copy(s)} aria-label={`Copy ${s.name} into the Project`}>
                      Copy in
                    </Button>
                  )}
                </li>
              ))}
            </ul>
          )}
        </div>
        <DialogFooter>
          <Button variant="outline" onClick={onClose}>
            Done
          </Button>
        </DialogFooter>
      </DialogContent>
    </Dialog>
  );
}
