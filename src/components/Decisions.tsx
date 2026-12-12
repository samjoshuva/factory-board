import { useState } from "react";
import { FolderDown, FolderOpen, GitMerge, ShieldAlert } from "lucide-react";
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
import { Input } from "@/components/ui/input";
import { Textarea } from "@/components/ui/textarea";
import { NoteList, useProof } from "@/components/ProofReview";
import { verdictOf } from "@/lib/proof";
import { useActions } from "@/lib/actions";
import { cardRef, isDemo, repos as reposApi, type CardPage, type Criterion } from "@/lib/engine";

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
  // Read only while the question is open; rows keep this mounted.
  const { verdict, loading } = useProof(page, open);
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
            {page.card.id} and {tickets === 1 ? "its ticket" : `its ${tickets} tickets`} to Done.{pr.draft ? " The pull request is a draft and is marked ready first." : ""} The board cannot
            undo a merge. GitHub branch protection still applies and may refuse it.
          </AlertDialogDescription>
        </AlertDialogHeader>
        {loading ? (
          <p role="status" className="text-sm text-muted-foreground">Reading the proof.</p>
        ) : page.carries.length === 0 ? (
          <p className="text-sm text-status-warning-fg">No tickets are listed on this card, so there is no proof to show.</p>
        ) : verdict.gaps.length > 0 ? (
          <div className="max-h-48 overflow-auto rounded-md border border-status-warning-border bg-status-warning-muted p-3">
            <p className="mb-1 text-sm font-medium text-status-warning-fg">You would merge with these gaps:</p>
            <NoteList notes={verdict.gaps} />
          </div>
        ) : (
          <p className="text-sm text-muted-foreground">The proof has no gaps.</p>
        )}
        <AlertDialogFooter>
          <AlertDialogCancel autoFocus>Cancel</AlertDialogCancel>
          <Button
            disabled={busy || loading}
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

/** With no GitHub repo: merge the card's branch into the local base branch. */
export function LocalMergeConfirm({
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
  const { gaps } = verdictOf([page], []);
  return (
    <AlertDialog open={open} onOpenChange={onOpenChange}>
      <AlertDialogContent>
        <AlertDialogHeader>
          <AlertDialogTitle>Merge {cardRef(page.card.id)} into the base branch?</AlertDialogTitle>
          <AlertDialogDescription>
            This merges the card's branch into the base branch in your project folder, using the merge method in the
            project file, and moves the card and any grouped with it to Done. Nothing is pushed. The board cannot undo a
            merge.
          </AlertDialogDescription>
        </AlertDialogHeader>
        {gaps.length > 0 ? (
          <div className="max-h-48 overflow-auto rounded-md border border-status-warning-border bg-status-warning-muted p-3">
            <p className="mb-1 text-sm font-medium text-status-warning-fg">You would merge with these gaps:</p>
            <NoteList notes={gaps} />
          </div>
        ) : (
          <p className="text-sm text-muted-foreground">The proof has no gaps.</p>
        )}
        <AlertDialogFooter>
          <AlertDialogCancel autoFocus>Cancel</AlertDialogCancel>
          <Button
            disabled={busy}
            onClick={async () => {
              setBusy(true);
              const ok = await actions.mergeLocally(page.card.id);
              setBusy(false);
              if (ok) onOpenChange(false);
            }}
          >
            <GitMerge aria-hidden />
            Merge
          </Button>
        </AlertDialogFooter>
      </AlertDialogContent>
    </AlertDialog>
  );
}

/**
 * Deliver by saving to a folder. The person chooses the folder; the board copies the card's files
 * there. A file already in the folder is replaced only after a second, explicit yes.
 */
export function SaveToFolderConfirm({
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
  const [folder, setFolder] = useState(page.save_delivery?.folder ?? "");
  const [existing, setExisting] = useState<string[]>([]);
  const [error, setError] = useState<string | null>(null);
  if (!page.save_delivery) return null;

  const choose = async () => {
    try {
      const picked = await reposApi.chooseFolder(folder || undefined);
      if (picked) {
        setFolder(picked);
        setExisting([]);
      }
    } catch (e) {
      setError(`Could not open the folder picker. ${e instanceof Error ? e.message : String(e)}`);
    }
  };
  const save = async (overwrite: boolean) => {
    setBusy(true);
    const result = await actions.saveToFolder(page.card.id, folder.trim() || null, overwrite);
    setBusy(false);
    if (result && "existing" in result) setExisting(result.existing);
    else if (result) onOpenChange(false);
  };

  return (
    <AlertDialog open={open} onOpenChange={onOpenChange}>
      <AlertDialogContent>
        <AlertDialogHeader>
          <AlertDialogTitle>Save #{page.card.id} to a folder?</AlertDialogTitle>
          <AlertDialogDescription>
            The board copies this card&apos;s files into the folder you choose and moves the card to Done. Nothing is sent
            anywhere else, and the agent never does this.
          </AlertDialogDescription>
        </AlertDialogHeader>
        <div className="flex gap-2">
          <Input
            aria-label="Folder to save to"
            placeholder="/Users/you/Documents/posts"
            value={folder}
            onChange={(e) => {
              setFolder(e.target.value);
              setExisting([]);
            }}
            className="font-mono"
          />
          {!isDemo && (
            <Button variant="outline" onClick={() => void choose()} disabled={busy}>
              <FolderOpen aria-hidden />
              Choose
            </Button>
          )}
        </div>
        {error && <p className="text-sm text-destructive">{error}</p>}
        {existing.length > 0 && (
          <div role="alert" className="rounded-md border border-status-warning-border bg-status-warning-muted p-3 text-sm text-status-warning-fg">
            <p className="font-medium">These files are already in that folder:</p>
            <ul className="mt-1 list-disc pl-5 font-mono text-xs">
              {existing.map((f) => (
                <li key={f}>{f}</li>
              ))}
            </ul>
            <p className="mt-2">Nothing was saved. Replacing them cannot be undone.</p>
          </div>
        )}
        <AlertDialogFooter>
          <AlertDialogCancel autoFocus>Cancel</AlertDialogCancel>
          {existing.length > 0 ? (
            <Button variant="destructive" disabled={busy} onClick={() => void save(true)}>
              Replace and save
            </Button>
          ) : (
            <Button disabled={busy || !folder.trim()} onClick={() => void save(false)}>
              <FolderDown aria-hidden />
              Save to folder
            </Button>
          )}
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
          <AlertDialogTitle>Send {cardRef(cardId)} to Review without proof?</AlertDialogTitle>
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
            Send {cardRef(cardId)} to Review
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
