import { useState } from "react";
import { Hourglass } from "lucide-react";
import { toast } from "sonner";
import { Button } from "@/components/ui/button";
import { clockOf } from "@/lib/age";
import { useBoard } from "@/lib/board";
import { engine } from "@/lib/engine";

/** Claude's usage limit stopped the agents: when they carry on, and that nothing is asked of anyone. */
export function UsageBanner() {
  const { kanban, refresh } = useBoard();
  const [busy, setBusy] = useState(false);
  const pause = kanban?.usage.pause;
  if (!pause) return null;
  const held = kanban.usage.held.length;
  const at = clockOf(pause.until);
  return (
    <div role="status" className="flex flex-wrap items-center gap-3 border-b border-status-info-border bg-status-info-muted px-4 py-2 text-sm text-status-info-fg sm:px-6">
      <Hourglass className="size-4 shrink-0" aria-hidden />
      <p className="min-w-0 flex-1">
        Claude's usage limit is reached, so agents are paused.{" "}
        {pause.exact ? `Work carries on by itself at ${at}.` : `Claude did not say when it resets; the board tries again at ${at}.`}
        {held > 0 && ` ${held} ${held === 1 ? "card is" : "cards are"} kept where ${held === 1 ? "it was" : "they were"}.`}
      </p>
      <Button
        size="sm"
        variant="outline"
        disabled={busy}
        title="For when you have added usage or changed account"
        onClick={async () => {
          setBusy(true);
          try {
            await engine.endUsagePause();
            toast("Trying again", { description: "Paused work carries on within half a minute." });
          } catch (e) {
            toast.error("Could not end the pause", { description: e instanceof Error ? e.message : String(e) });
          } finally {
            await refresh(true);
            setBusy(false);
          }
        }}
      >
        Try now
      </Button>
    </div>
  );
}
