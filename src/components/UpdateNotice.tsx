import { useState } from "react";
import { Download, Hourglass, Loader2, RotateCw } from "lucide-react";
import { toast } from "sonner";
import { Button } from "@/components/ui/button";
import { Markdown } from "@/components/Markdown";
import { updates, type UpdateView } from "@/lib/engine";
import { message } from "@/lib/message";
import { useUpdates } from "@/lib/useUpdates";

/** The words for the button: an install never restarts into work in progress, and says so before it is pressed. */
export function installLabel(view: Pick<UpdateView, "working">): string {
  return view.working ? "Install after the current work finishes" : "Install and restart";
}

/** Run an update action and show a failure in words; the shell's own messages already say what to do. */
export async function runUpdate(action: () => Promise<unknown>, what: string) {
  try {
    await action();
  } catch (e) {
    toast.error(what, { description: message(e) });
  }
}

/** A newer version is out: which, what changed, and the choice. Told once; "Not now" is remembered for that version. */
export function UpdateNotice() {
  const view = useUpdates();
  const [notes, setNotes] = useState(false);
  if (!view) return null;
  const { available, phase } = view;
  const busy = phase === "downloading" || phase === "waiting" || phase === "restarting";
  if (!available || (available.declined && !busy)) return null;

  const status =
    phase === "downloading"
      ? { icon: <Loader2 className="size-4 shrink-0 animate-spin motion-reduce:animate-none" aria-hidden />, text: `Downloading Factory ${available.version}.` }
      : phase === "waiting"
        ? { icon: <Hourglass className="size-4 shrink-0" aria-hidden />, text: `Factory ${available.version} is ready. It restarts by itself after the current work finishes.` }
        : phase === "restarting"
          ? { icon: <RotateCw className="size-4 shrink-0" aria-hidden />, text: `Restarting into Factory ${available.version}.` }
          : { icon: <Download className="size-4 shrink-0" aria-hidden />, text: `Factory ${available.version} is out. You have ${view.current}.` };

  return (
    <div role="status" className="flex flex-col gap-2 border-b border-status-info-border bg-status-info-muted px-4 py-2 text-sm text-status-info-fg sm:px-6">
      <div className="flex flex-wrap items-center gap-3">
        {status.icon}
        <p className="min-w-0 flex-1">{status.text}</p>
        {available.notes && !busy && (
          <Button size="sm" variant="ghost" aria-expanded={notes} onClick={() => setNotes((n) => !n)}>
            {notes ? "Hide what changed" : "What changed"}
          </Button>
        )}
        {!busy && (
          <>
            <Button size="sm" variant="ghost" onClick={() => void runUpdate(() => updates.decline(available.version), "Could not save that")}>
              Not now
            </Button>
            <Button size="sm" onClick={() => void runUpdate(() => updates.install(), "Could not start the update")}>
              {installLabel(view)}
            </Button>
          </>
        )}
      </div>
      {notes && available.notes && !busy && <Markdown className="max-w-[65ch] text-sm" text={available.notes} />}
      {view.error && !busy && <p className="text-status-danger-fg">{view.error}</p>}
    </div>
  );
}
