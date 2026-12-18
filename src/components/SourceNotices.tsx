import { useState } from "react";
import { toast } from "sonner";
import { AlertDialog, AlertDialogCancel, AlertDialogContent, AlertDialogDescription, AlertDialogFooter, AlertDialogHeader, AlertDialogTitle, AlertDialogTrigger } from "@/components/ui/alert-dialog";
import { Button } from "@/components/ui/button";
import { source, type CardPage, type LapseChoice } from "@/lib/engine";
import { refreshSync, sourceNames, useSyncSnapshot } from "@/lib/syncStatus";

/** A card whose Task left the selection, or that could not be made: the founder says what happens. */
export function LapseNotice({ page, onAnswered }: { page: CardPage; onAnswered: (choice: LapseChoice) => void }) {
  const names = sourceNames(useSyncSnapshot());
  const [busy, setBusy] = useState(false);
  const lapse = page.lapse;
  if (!lapse) return null;

  const answer = async (choice: LapseChoice) => {
    setBusy(true);
    try {
      await source.answerLapse(page.card.id, choice);
      await refreshSync();
      onAnswered(choice);
    } catch (e) {
      toast.error("That did not work", { description: e instanceof Error ? e.message : String(e) });
    } finally {
      setBusy(false);
    }
  };

  const [title, text] =
    lapse.kind === "gone"
      ? [`Its ${names.one} is gone`, "It was deleted or moved where this token cannot see it. The card and its work stay until you decide."]
      : lapse.kind === "unmatched"
        ? [`Its ${names.one} no longer matches what the board takes`, "The card and its work stay until you decide."]
        : [`${lapse.label} already has this name`, `No ${names.one} was made for this card.`];

  return (
    <section aria-label={title} className="flex flex-col gap-2 rounded-md border border-status-warning-border bg-status-warning-muted p-3">
      <p className="text-sm font-medium text-status-warning-fg">{title}</p>
      <p className="text-sm text-muted-foreground">{text}</p>
      <div className="flex flex-wrap gap-2">
        {lapse.kind === "same_name" ? (
          <>
            <Button size="sm" disabled={busy} onClick={() => void answer("use_existing")}>Use {lapse.label}</Button>
            <Button size="sm" variant="outline" disabled={busy} onClick={() => void answer("make_anyway")}>Make a second {names.one}</Button>
          </>
        ) : null}
        <Button size="sm" variant={lapse.kind === "same_name" ? "ghost" : "outline"} disabled={busy} onClick={() => void answer("keep")}>
          Keep the card on the board only
        </Button>
        {lapse.kind !== "same_name" && (
          <AlertDialog>
            <AlertDialogTrigger asChild>
              <Button size="sm" variant="ghost" disabled={busy}>Delete card</Button>
            </AlertDialogTrigger>
            <AlertDialogContent>
              <AlertDialogHeader>
                <AlertDialogTitle>Delete this card?</AlertDialogTitle>
                <AlertDialogDescription>
                  It leaves the board, along with any of its subtickets whose {names.one} is gone too. This cannot be undone. Code, branches and pull requests already made are not removed.
                </AlertDialogDescription>
              </AlertDialogHeader>
              <AlertDialogFooter>
                <AlertDialogCancel>Keep it</AlertDialogCancel>
                <Button variant="destructive" disabled={busy} onClick={() => void answer("delete")}>Delete card</Button>
              </AlertDialogFooter>
            </AlertDialogContent>
          </AlertDialog>
        )}
      </div>
    </section>
  );
}

/** What was posted on the card's Task, or is waiting to be. */
export function ResultSent({ page, heading }: { page: CardPage; heading: string }) {
  if (!page.result) return null;
  return (
    <section aria-label="Result on the Task" className="flex flex-col gap-2">
      <h3 className={heading}>Result on the Task</h3>
      <div className="rounded-md border bg-muted p-3">
        <p className="whitespace-pre-wrap break-words text-sm">{page.result.text}</p>
        {page.result.link && (
          <a href={page.result.link} target="_blank" rel="noreferrer" className="mt-2 inline-block break-all text-xs underline underline-offset-4">
            {page.result.link}
          </a>
        )}
      </div>
    </section>
  );
}
