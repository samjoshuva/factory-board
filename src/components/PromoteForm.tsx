import { useEffect, useRef, useState } from "react";
import { Button } from "@/components/ui/button";
import { Textarea } from "@/components/ui/textarea";
import { useActions } from "@/lib/actions";
import { LOCAL_ID_BASE, type CardPage } from "@/lib/engine";
import { useCardPage } from "@/lib/useCardPage";

/**
 * Promote an Idea to a Ticket. Criteria already written in the issue's "Acceptance criteria" list
 * are put in the box for you to keep or edit; nothing needs typing when the issue has them.
 */
export function PromoteForm({
  cardId,
  page,
  idPrefix,
  labelClassName,
  onDone,
  onCancel,
  className,
}: {
  cardId: number;
  /** The card's page when the caller already has it; otherwise the form loads it. */
  page?: CardPage | null;
  idPrefix: string;
  labelClassName?: string;
  onDone?: () => void;
  onCancel?: () => void;
  className?: string;
}) {
  const actions = useActions();
  const loaded = useCardPage(page ? null : cardId);
  const known = page ?? loaded.page;
  const fromIssue = (known?.criteria ?? []).map((c) => c.text);
  const [text, setText] = useState("");
  const [busy, setBusy] = useState(false);
  const touched = useRef(false);

  // Fill the box once the issue's criteria are known, unless the founder already started typing.
  useEffect(() => {
    if (!touched.current && fromIssue.length > 0) setText(fromIssue.join("\n"));
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [known?.card.id, fromIssue.join("\n")]);

  const lines = text.split("\n").map((l) => l.trim()).filter(Boolean);
  const loading = !known && !loaded.error;

  return (
    <form
      aria-label="Promote to ticket"
      className={className}
      onSubmit={async (e) => {
        e.preventDefault();
        setBusy(true);
        const ok = await actions.promote(cardId, lines);
        setBusy(false);
        if (ok) {
          setText("");
          touched.current = false;
          onDone?.();
        }
      }}
    >
      <label htmlFor={`${idPrefix}-criteria`} className={labelClassName}>
        Acceptance criteria, one per line
      </label>
      <Textarea
        id={`${idPrefix}-criteria`}
        rows={Math.min(Math.max(lines.length + 1, 3), 8)}
        placeholder={loading ? "Looking for criteria in the issue..." : "For example: the toggle switches the theme\nFor example: the choice survives a restart"}
        value={text}
        onChange={(e) => {
          touched.current = true;
          setText(e.target.value);
        }}
      />
      <p className="text-xs text-muted-foreground" aria-live="polite">
        {fromIssue.length > 0
          ? `Taken from the issue's Acceptance criteria list (${fromIssue.length}). Edit them if you like; the issue is updated to match.`
          : loading
            ? "Checking the issue for an Acceptance criteria list."
            : cardId >= LOCAL_ID_BASE
              ? "What must be true when it is done."
              : "The issue has no Acceptance criteria list yet, so write them here."}
      </p>
      <div className="flex gap-2">
        <Button type="submit" size="sm" disabled={lines.length === 0 || busy}>
          Promote to ticket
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
