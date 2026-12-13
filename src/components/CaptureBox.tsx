import { useState } from "react";
import { ArrowUp, Clock } from "lucide-react";
import { Textarea } from "@/components/ui/textarea";
import { IconButton } from "@/components/ui/icon-button";
import { useActions } from "@/lib/actions";
import { useBoard } from "@/lib/board";
import { registerCapture } from "@/lib/ui";
import { cn } from "@/lib/utils";

const TITLE_LENGTH = 80;

/**
 * Say what needs doing and press Enter: the card is made and work on it starts. A longer or
 * pasted text becomes the card's text, with its first line as the title. "Save for later" keeps
 * it in the Inbox. If the engine refuses it, the text comes back into the box.
 */
export function CaptureBox({ className }: { className?: string }) {
  const { capture } = useBoard();
  const actions = useActions();
  const [text, setText] = useState("");

  const add = async (start: boolean) => {
    const whole = text.trim();
    if (!whole) return;
    setText("");
    const first = whole.split("\n")[0].trim();
    const title = first.length > TITLE_LENGTH ? `${first.slice(0, TITLE_LENGTH).trimEnd()}...` : first;
    const card = await capture(title);
    if (card === null) {
      setText((current) => current || whole);
      return;
    }
    // The text goes on the card before the agent reads it.
    if (title !== whole && !(await actions.setBody(card, whole))) return;
    if (start) await actions.start(card);
  };

  return (
    <form
      className={cn("flex items-start gap-1", className)}
      onSubmit={(e) => {
        e.preventDefault();
        void add(true);
      }}
    >
      <Textarea
        ref={registerCapture}
        aria-label="What needs doing"
        placeholder="What needs doing? (c)"
        rows={Math.min(text.split("\n").length, 8)}
        value={text}
        className="min-h-8 min-w-0 flex-1 resize-none py-1.5"
        onChange={(e) => setText(e.target.value)}
        onKeyDown={(e) => {
          if (e.key === "Escape") e.currentTarget.blur();
          if (e.key === "Enter" && !e.shiftKey && !e.nativeEvent.isComposing) {
            e.preventDefault();
            void add(true);
          }
        }}
      />
      <IconButton type="button" label="Save for later" variant="ghost" dense disabled={!text.trim()} onClick={() => void add(false)}>
        <Clock />
      </IconButton>
      <IconButton type="submit" label="Start on it" variant="outline" dense disabled={!text.trim()}>
        <ArrowUp />
      </IconButton>
    </form>
  );
}
