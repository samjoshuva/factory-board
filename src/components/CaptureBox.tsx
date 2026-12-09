import { useState } from "react";
import { Plus } from "lucide-react";
import { Input } from "@/components/ui/input";
import { IconButton } from "@/components/ui/icon-button";
import { useBoard } from "@/lib/board";
import { registerCapture } from "@/lib/ui";
import { cn } from "@/lib/utils";

/**
 * One-line capture. The idea appears on the board at once; if the engine refuses it, the text
 * comes back into the box and a toast says what to do.
 */
export function CaptureBox({ className }: { className?: string }) {
  const { capture } = useBoard();
  const [title, setTitle] = useState("");
  return (
    <form
      className={cn("flex items-center gap-1", className)}
      onSubmit={async (e) => {
        e.preventDefault();
        const text = title.trim();
        if (!text) return;
        setTitle("");
        const ok = await capture(text);
        if (!ok) setTitle((current) => current || text);
      }}
    >
      <Input
        ref={registerCapture}
        aria-label="Capture an idea"
        placeholder="Capture an idea in one line (c)"
        value={title}
        className="h-8 min-w-0 flex-1"
        onChange={(e) => setTitle(e.target.value)}
        onKeyDown={(e) => e.key === "Escape" && e.currentTarget.blur()}
      />
      <IconButton type="submit" label="Capture idea" variant="outline" dense disabled={!title.trim()}>
        <Plus />
      </IconButton>
    </form>
  );
}
