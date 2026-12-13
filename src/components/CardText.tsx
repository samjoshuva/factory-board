import { useEffect, useRef, useState } from "react";
import { Button } from "@/components/ui/button";
import { Textarea } from "@/components/ui/textarea";
import { useActions } from "@/lib/actions";

/**
 * The text of a card that has no GitHub issue behind it: the letter, brief or notes the agent
 * works from. A card with an issue shows the issue's text instead.
 */
export function CardText({ cardId, body }: { cardId: number; body: string }) {
  const actions = useActions();
  const [text, setText] = useState(body);
  const [busy, setBusy] = useState(false);
  const saved = useRef(body);

  // Take in a change made elsewhere (promoting adds the criteria), unless something is unsaved.
  useEffect(() => {
    setText((t) => (t === saved.current ? body : t));
    saved.current = body;
  }, [body]);

  const id = `card-${cardId}-text`;
  return (
    <form
      className="flex flex-col gap-2"
      onSubmit={async (e) => {
        e.preventDefault();
        setBusy(true);
        await actions.setBody(cardId, text);
        setBusy(false);
      }}
    >
      <label htmlFor={id} className="font-mono text-xs uppercase tracking-widest text-muted-foreground">
        Card text
      </label>
      <Textarea id={id} rows={8} value={text} onChange={(e) => setText(e.target.value)} placeholder="Paste the letter, brief or notes the agent should work from." />
      <div className="flex items-center justify-between gap-2">
        <p className="text-xs text-muted-foreground">The agent reads this when it starts on the card.</p>
        <Button type="submit" size="sm" variant="outline" disabled={busy || text === body}>
          Save text
        </Button>
      </div>
    </form>
  );
}
