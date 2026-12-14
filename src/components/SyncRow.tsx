import { useEffect, useState } from "react";
import { AlertTriangle, Loader2, RefreshCw } from "lucide-react";
import { ImportFilterPanel } from "@/components/ImportFilterPanel";
import { SourcePanel } from "@/components/SourcePanel";
import { Button } from "@/components/ui/button";
import { IconButton } from "@/components/ui/icon-button";
import { Popover, PopoverContent, PopoverTrigger } from "@/components/ui/popover";
import { useBoard } from "@/lib/board";
import { agoOf } from "@/lib/age";
import { useUi } from "@/lib/ui";
import {
  canSync,
  describeSync,
  onSyncSettled,
  setImportPanelOpen,
  setSourcePanelOpen,
  sourceNames,
  syncNow,
  useNow,
  useSyncSnapshot,
  type SyncTone,
} from "@/lib/syncStatus";
import { cn } from "@/lib/utils";

const DOT: Record<SyncTone, string> = {
  ok: "bg-status-success",
  busy: "bg-status-info",
  failed: "bg-status-danger",
  off: "bg-muted-foreground",
};

/** The status mark. Failure and busy have their own shapes, so colour is never the only cue. */
function Mark({ tone, className }: { tone: SyncTone; className?: string }) {
  if (tone === "failed") return <AlertTriangle className={cn("size-3.5 shrink-0 text-status-danger-fg", className)} aria-hidden />;
  if (tone === "busy") return <Loader2 className={cn("size-3.5 shrink-0 animate-spin text-status-info-fg motion-reduce:animate-none", className)} aria-hidden />;
  return <span className={cn("size-2 shrink-0 rounded-full", DOT[tone], className)} aria-hidden />;
}

function Fact({ label, value }: { label: string; value: string }) {
  return (
    <div className="flex items-baseline justify-between gap-3">
      <dt className="font-mono text-xs uppercase tracking-widest text-muted-foreground">{label}</dt>
      <dd className="text-right tabular-nums">{value}</dd>
    </div>
  );
}

/** Empty-board hint: connected but nothing imported. One line and one action; nothing when not connected. */
export function ImportHint() {
  const snap = useSyncSnapshot();
  if (!snap || !canSync(snap)) return null;
  const seen = snap.status.issues_seen;
  const tasks = snap.source.kind === "dpaperwork";
  if (snap.source.kind === "none") return null;
  return (
    <div className="flex flex-col items-center gap-2 text-center">
      <p className="text-sm text-muted-foreground">
        {tasks
          ? seen > 0
            ? `The Project has ${seen} Tasks, but none match what it takes.`
            : "dpaperwork is connected, but the Project has no Tasks yet."
          : seen > 0
            ? `${snap.repo} has ${seen} issues, but none carry the inbox label.`
            : `${snap.repo} is connected, but no issues have been imported yet.`}
      </p>
      <Button variant="outline" size="sm" onClick={() => setImportPanelOpen(true)}>
        Choose which {tasks ? "Tasks" : "issues"} to take
      </Button>
    </div>
  );
}

/** The sync half of the repo card: status as text, details in a popover, Sync now. */
export function SyncRow({ collapsed }: { collapsed: boolean }) {
  const snap = useSyncSnapshot();
  const now = useNow();
  const { refresh } = useBoard();
  const { setConnectOpen } = useUi();
  const [open, setOpen] = useState(false);
  useEffect(() => onSyncSettled(() => void refresh()), [refresh]);

  const view = describeSync(snap, now);
  const connected = canSync(snap);
  const names = sourceNames(snap);
  const tasks = snap?.source.kind === "dpaperwork" ? snap.source : null;
  const busy = view.tone === "busy";
  const s = snap?.status;

  const details = (
    <PopoverContent side={collapsed ? "right" : "top"} align={collapsed ? "end" : "start"} aria-label={`${names.name} sync details`}>
      <div className="flex flex-col gap-3">
        <div className="flex items-center gap-2">
          <Mark tone={view.tone} />
          <span className="flex-1 font-medium">{view.label}</span>
          <span className="font-mono text-xs uppercase tracking-widest text-muted-foreground">{names.name}</span>
        </div>
        {(tasks || snap?.repo) && <p className="truncate font-mono text-xs text-muted-foreground">{tasks ? tasks.project_name : snap?.repo}</p>}
        {view.error && (
          <div role="alert" className="rounded-md border border-status-danger-border bg-status-danger-muted px-2.5 py-2 text-xs text-status-danger-fg">
            {view.error}
          </div>
        )}
        {connected && s && (
          <dl className="flex flex-col gap-1.5 text-xs">
            <Fact label="Last worked" value={s.last_success_at ? agoOf(s.last_success_at, now) : "never"} />
            <Fact label="Last tried" value={s.last_attempt_at ? agoOf(s.last_attempt_at, now) : "never"} />
            <Fact label={tasks ? "Tasks seen" : "Issues seen"} value={String(s.issues_seen)} />
            <Fact label="Imported" value={String(s.imported_total)} />
            <Fact label="Waiting to send" value={String(s.pending_writes)} />
            {!!s.skipped_automated && <Fact label="Skipped, on Automation" value={String(s.skipped_automated)} />}
          </dl>
        )}
        {!connected && <p className="text-xs text-muted-foreground">{view.detail}</p>}
        {connected && (
          <div className="flex flex-col gap-2">
            {s?.needs_sign_in && (
              <Button
                size="sm"
                onClick={() => {
                  setOpen(false);
                  setConnectOpen(true);
                }}
              >
                Sign in again
              </Button>
            )}
            <Button size="sm" variant={view.tone === "failed" && !s?.needs_sign_in ? "default" : "outline"} disabled={busy} onClick={() => void syncNow()}>
              {busy ? <Loader2 className="animate-spin motion-reduce:animate-none" /> : <RefreshCw />}
              {view.tone === "failed" ? "Retry sync" : "Sync now"}
            </Button>
            <Button
              size="sm"
              variant="ghost"
              className="justify-start px-2"
              onClick={() => {
                setOpen(false);
                setImportPanelOpen(true);
              }}
            >
              Choose which {tasks ? "Tasks" : "issues"} to take
            </Button>
          </div>
        )}
        <Button
          size="sm"
          variant="ghost"
          className="justify-start px-2"
          onClick={() => {
            setOpen(false);
            setSourcePanelOpen(true);
          }}
        >
          Where work comes from
        </Button>
      </div>
    </PopoverContent>
  );

  return (
    <>
      <Popover open={open} onOpenChange={setOpen}>
        {collapsed ? (
          <PopoverTrigger asChild>
            <IconButton label={`${view.label}. ${view.detail}`} tooltipSide="right" className="relative">
              {busy ? <Loader2 className="animate-spin motion-reduce:animate-none" /> : <RefreshCw />}
              <span className="absolute -right-0.5 -top-0.5 flex size-3 items-center justify-center rounded-full bg-canvas" aria-hidden>
                {view.tone === "failed" ? <AlertTriangle className="size-3 text-status-danger-fg" /> : <span className={cn("size-2 rounded-full", DOT[view.tone])} />}
              </span>
            </IconButton>
          </PopoverTrigger>
        ) : (
          <div className="flex items-center gap-1 p-1">
            <PopoverTrigger asChild>
              <Button
                variant="ghost"
                className={cn(
                  "h-7 min-w-0 flex-1 justify-start gap-2 px-1.5 text-xs",
                  view.tone === "failed" ? "text-status-danger-fg hover:text-status-danger-fg" : "font-normal text-muted-foreground",
                )}
              >
                <span className="flex w-4 shrink-0 justify-center">
                  <Mark tone={view.tone} />
                </span>
                <span className="truncate tabular-nums">{view.label}</span>
              </Button>
            </PopoverTrigger>
            <IconButton dense label={busy ? "Syncing" : "Sync now"} disabled={busy || !connected} onClick={() => void syncNow()} tooltipSide="right">
              {busy ? <Loader2 className="animate-spin motion-reduce:animate-none" /> : <RefreshCw />}
            </IconButton>
          </div>
        )}
        {details}
      </Popover>
      <ImportFilterPanel />
      <SourcePanel />
    </>
  );
}
