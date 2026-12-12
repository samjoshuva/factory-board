import { useEffect, useState } from "react";
import { LayoutTemplate } from "lucide-react";
import { toast } from "sonner";
import { Button } from "@/components/ui/button";
import { Dialog, DialogContent, DialogDescription, DialogFooter, DialogHeader, DialogTitle } from "@/components/ui/dialog";
import { STEP_LABEL } from "@/components/WorkflowPhases";
import { engine, type TemplateAdded, type WorkflowTemplate } from "@/lib/engine";

/**
 * Start a Workflow from a Template. The Template's phases are shown before anything is written;
 * adding appends it to the text as a new Workflow and leaves the rest of the file as it is.
 */
export function TemplatePicker({ text, folder, onAdded }: { text: string; folder?: string | null; onAdded: (added: TemplateAdded) => void }) {
  const [open, setOpen] = useState(false);
  const [templates, setTemplates] = useState<WorkflowTemplate[] | null>(null);
  const [picked, setPicked] = useState<string | null>(null);
  const [error, setError] = useState<string | null>(null);

  useEffect(() => {
    if (!open || templates) return;
    engine.workflowTemplates().then(setTemplates, (e) => setError(e instanceof Error ? e.message : String(e)));
  }, [open, templates]);

  const shown = templates?.find((t) => t.id === picked) ?? templates?.[0];

  const add = async () => {
    if (!shown) return;
    setError(null);
    try {
      const skills = folder ? await engine.addTemplateSkills(folder, shown.id) : null;
      const added = await engine.addWorkflowFromTemplate(text, shown.id);
      onAdded(added);
      setOpen(false);
      if (skills && skills.added.length > 0) {
        toast.message(`Added ${skills.added.length === 1 ? "the skill" : "the skills"} ${skills.added.join(", ")}`, {
          description: "Find them on the Skills page; change them to suit the Project.",
        });
      }
      if (skills && skills.clashes.length > 0) {
        toast.message(`Kept your ${skills.clashes.length === 1 ? "skill" : "skills"} ${skills.clashes.join(", ")}`, {
          description: "The Project already had a skill with that name, so the template's was not written.",
        });
      }
      if (added.dropped_labels.length > 0) {
        toast.message(`Added ${added.workflow} without the label ${added.dropped_labels.join(", ")}`, {
          description: "Another workflow already has it.",
        });
      }
    } catch (e) {
      setError(e instanceof Error ? e.message : String(e));
    }
  };

  return (
    <>
      <Button variant="outline" size="sm" className="w-fit" onClick={() => setOpen(true)}>
        <LayoutTemplate className="size-4" aria-hidden />
        New workflow from a template
      </Button>
      <Dialog open={open} onOpenChange={setOpen}>
        <DialogContent className="max-w-lg">
          <DialogHeader>
            <DialogTitle>New workflow from a template</DialogTitle>
            <DialogDescription>Pick one to see its phases. Adding it keeps your existing workflows as they are.</DialogDescription>
          </DialogHeader>
          {templates && templates.length > 1 && (
            <div role="radiogroup" aria-label="Template" className="flex flex-wrap gap-2">
              {templates.map((t) => (
                <Button
                  key={t.id}
                  role="radio"
                  aria-checked={t.id === shown?.id}
                  variant={t.id === shown?.id ? "default" : "outline"}
                  size="sm"
                  onClick={() => setPicked(t.id)}
                >
                  {t.name}
                </Button>
              ))}
            </div>
          )}
          {shown && (
            <div className="flex flex-col gap-2">
              <p className="text-sm text-muted-foreground">{shown.summary}</p>
              {folder && shown.skills.length > 0 && (
                <p className="text-sm text-muted-foreground">
                  Also adds {shown.skills.length === 1 ? "this skill" : "these skills"} to the Project: <span className="font-mono text-xs">{shown.skills.join(", ")}</span>. A skill the Project already has is kept.
                </p>
              )}
              <ol className="flex flex-col gap-1">
                {shown.phases.map((p, i) => (
                  <li key={i} className="flex items-center justify-between rounded-md border px-3 py-1.5 text-sm">
                    <span>{p.name}</span>
                    <span className="font-mono text-xs uppercase tracking-wide text-muted-foreground">{STEP_LABEL[p.step]}</span>
                  </li>
                ))}
              </ol>
            </div>
          )}
          {error && <p role="alert" className="text-sm text-status-danger-fg">{error}</p>}
          <DialogFooter>
            <Button variant="ghost" onClick={() => setOpen(false)}>Cancel</Button>
            <Button disabled={!shown} onClick={() => void add()}>Add this workflow</Button>
          </DialogFooter>
        </DialogContent>
      </Dialog>
    </>
  );
}
