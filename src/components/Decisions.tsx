import { useState } from "react";
import { GitMerge, ShieldAlert } from "lucide-react";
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
import { Textarea } from "@/components/ui/textarea";
import { useActions } from "@/lib/actions";
import type { CardPage, Criterion } from "@/lib/engine";

/** Merge, behind an AlertDialog that names the pull request and what the merge does. */
export function MergeConfirm({
  open,
  onOpenChange,
  page,
}: {
  open: boolean;
  onOpenChange: (open: boolean) => void;
  page: CardPage;
}) {
  const actions = useActions();
  const [busy, setBusy] = useState(false);
  const pr = page.pull_request;
  if (!pr) return null;
  const tickets = pr.tickets.length;
  return (
    <AlertDialog open={open} onOpenChange={onOpenChange}>
      <AlertDialogContent>
        <AlertDialogHeader>
          <AlertDialogTitle>Merge pull request #{pr.number}?</AlertDialogTitle>
          <AlertDialogDescription>
            This merges {pr.branch} into {pr.base} using the merge method in the project file, and moves #
            {page.card.id} and {tickets === 1 ? "its ticket" : `its ${tickets} tickets`} to Shipped. The board cannot
            undo a merge. GitHub branch protection still applies and may refuse it.
          </AlertDialogDescription>
        </AlertDialogHeader>
        <AlertDialogFooter>
          <AlertDialogCancel autoFocus>Cancel</AlertDialogCancel>
          <Button
            disabled={busy}
            onClick={async () => {
              setBusy(true);
              const ok = await actions.merge(page.card.id, pr.number);
              setBusy(false);
              if (ok) onOpenChange(false);
            }}
          >
            <GitMerge aria-hidden />
            Merge #{pr.number}
          </Button>
        </AlertDialogFooter>
      </AlertDialogContent>
    </AlertDialog>
  );
}

/** Sending to Review with criteria that are not proved: names them and asks once. */
export function SendAnywayConfirm({
  open,
  onOpenChange,
  cardId,
  unproved,
}: {
  open: boolean;
  onOpenChange: (open: boolean) => void;
  cardId: number;
  unproved: Criterion[];
}) {
  const actions = useActions();
  const [busy, setBusy] = useState(false);
  const list = unproved.map((c) => c.number).join(", ");
  return (
    <AlertDialog open={open} onOpenChange={onOpenChange}>
      <AlertDialogContent>
        <AlertDialogHeader>
          <AlertDialogTitle>Send #{cardId} to Review without proof?</AlertDialogTitle>
          <AlertDialogDescription>
            {unproved.length === 1 ? `Criterion ${list} is` : `Criteria ${list} are`} not proved. Sending the card
            on records your approval of that on its timeline. You can still move it back from Review.
          </AlertDialogDescription>
        </AlertDialogHeader>
        <AlertDialogFooter>
          <AlertDialogCancel autoFocus>Cancel</AlertDialogCancel>
          <Button
            disabled={busy}
            onClick={async () => {
              setBusy(true);
              const ok = await actions.sendToReview(cardId, true);
              setBusy(false);
              if (ok) onOpenChange(false);
            }}
          >
            Send #{cardId} to Review
          </Button>
        </AlertDialogFooter>
      </AlertDialogContent>
    </AlertDialog>
  );
}

/** A note box with one confirm button. The typed note survives a failed attempt. */
export function NoteDecision({
  id,
  label,
  placeholder,
  confirm,
  onSubmit,
  onCancel,
}: {
  id: string;
  label: string;
  placeholder: string;
  confirm: string;
  onSubmit: (note: string) => Promise<boolean>;
  onCancel?: () => void;
}) {
  const [note, setNote] = useState("");
  const [busy, setBusy] = useState(false);
  return (
    <form
      className="flex flex-col gap-2"
      onSubmit={async (e) => {
        e.preventDefault();
        setBusy(true);
        const ok = await onSubmit(note);
        setBusy(false);
        if (ok) setNote("");
      }}
    >
      <label htmlFor={id} className="text-sm font-medium">
        {label}
      </label>
      <Textarea id={id} rows={2} placeholder={placeholder} value={note} onChange={(e) => setNote(e.target.value)} />
      <div className="flex gap-2">
        <Button type="submit" size="sm" variant="destructive" disabled={busy}>
          {confirm}
        </Button>
        {onCancel && (
          <Button type="button" size="sm" variant="ghost" onClick={onCancel}>
            Cancel
          </Button>
        )}
      </div>
    </form>
  );
}

export function GateNotice({ page }: { page: CardPage }) {
  if (page.gated_paths.length === 0) return null;
  return (
    <span className="inline-flex items-center gap-1 rounded-full border border-status-warning-border bg-status-warning-muted px-2 py-0.5 text-xs text-status-warning-fg">
      <ShieldAlert className="size-3" aria-hidden />
      Gated path
    </span>
  );
}
