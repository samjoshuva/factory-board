import { AlertTriangle, X } from "lucide-react";
import { IconButton } from "@/components/ui/icon-button";
import { setActionFailure, useActionFailure } from "@/lib/actionErrors";
import { cn } from "@/lib/utils";

/** What failed on this card, where you acted. A toast goes away; this stays. */
export function ActionError({ cardId, className }: { cardId: number; className?: string }) {
  const failure = useActionFailure(cardId);
  if (!failure) return null;
  return (
    <div role="alert" className={cn("flex items-start gap-2 rounded-md border border-status-danger-border bg-status-danger-muted px-3 py-2 text-sm text-status-danger-fg", className)}>
      <AlertTriangle className="mt-0.5 size-4 shrink-0" aria-hidden />
      <p className="min-w-0 flex-1 break-words">
        <span className="font-medium">{failure.title}.</span> {failure.description}
      </p>
      <IconButton dense label="Dismiss this error" onClick={() => setActionFailure(cardId, null)}>
        <X />
      </IconButton>
    </div>
  );
}
