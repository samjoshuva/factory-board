import { AlertTriangle } from "lucide-react";
import { Button } from "@/components/ui/button";
import { describeSync, syncNow, useNow, useSyncSnapshot } from "@/lib/syncStatus";
import { useUi } from "@/lib/ui";

/** A failed sync means the board may be out of date: say so above the page, with the way out. */
export function SyncBanner() {
  const snap = useSyncSnapshot();
  const view = describeSync(snap, useNow());
  const { setConnectOpen } = useUi();
  if (view.tone !== "failed") return null;
  return (
    <div role="status" className="flex flex-wrap items-center gap-3 border-b border-status-danger-border bg-status-danger-muted px-4 py-2 text-sm text-status-danger-fg sm:px-6">
      <AlertTriangle className="size-4 shrink-0" aria-hidden />
      <p className="min-w-0 flex-1">
        {view.error} {view.detail}
      </p>
      {snap?.status.needs_sign_in && (
        <Button size="sm" variant="outline" onClick={() => setConnectOpen(true)}>
          Sign in again
        </Button>
      )}
      <Button size="sm" variant="outline" onClick={() => void syncNow()}>
        Retry sync
      </Button>
    </div>
  );
}
