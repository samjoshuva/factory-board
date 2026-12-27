import { useEffect, useState } from "react";
import { CheckCircle2, CircleDashed, CircleSlash, Download, Loader2, OctagonX, Play, TicketPlus, TriangleAlert, Wrench, XCircle } from "lucide-react";
import { toast } from "sonner";
import { Button } from "@/components/ui/button";
import { Composer } from "@/components/ui/composer";
import { browser, onBrowserStatus, readiness, type BrowserInfo, type ProjectReadiness, type ReadinessItem, type ReadyState } from "@/lib/engine";
import { agoOf } from "@/lib/age";
import { message } from "@/lib/message";
import { repoForRun } from "@/lib/repoFolder";
import { useBoard } from "@/lib/board";
import { useReadiness } from "@/lib/useReadiness";
import { cn } from "@/lib/utils";

const GLYPH: Record<ReadyState, { Icon: typeof CheckCircle2; tone: string; word: string }> = {
  ready: { Icon: CheckCircle2, tone: "text-status-success-fg", word: "Ready" },
  not_ready: { Icon: XCircle, tone: "text-status-danger-fg", word: "Not ready" },
  not_set_up: { Icon: CircleSlash, tone: "text-muted-foreground", word: "Not set up" },
  not_tried: { Icon: CircleDashed, tone: "text-muted-foreground", word: "Not tried" },
};

/** A running time in seconds: "9s", "1m 04s". A try is short, so seconds are what moves. */
export function secondsOf(secs: number): string {
  const s = Math.max(0, Math.floor(secs));
  return s < 60 ? `${s}s` : `${Math.floor(s / 60)}m ${String(s % 60).padStart(2, "0")}s`;
}

/** What the page says about the last try, in one line. */
export function readinessLine(data: ProjectReadiness | null): string {
  if (!data) return "Reading.";
  if (data.trying) return "Trying the Project.";
  const view = data.view;
  if (!view) return "The Project has not been tried yet.";
  const bad = view.items.filter((i) => i.state === "not_ready").length;
  if (bad > 0) return `${bad} ${bad === 1 ? "thing is" : "things are"} not ready.`;
  return view.trusted ? "Ready. Cards can build and prove." : "Ready when last tried.";
}

/** How many Cards wait for the Project, in words. */
export function waitingWords(n: number): string {
  return n === 0 ? "No Cards wait for it." : n === 1 ? "1 Card waits for it." : `${n} Cards wait for it.`;
}

/** Whether an item is the screenshot browser's to fix. */
const needsBrowser = (item: ReadinessItem) => item.state === "not_ready" && item.name.startsWith("Screenshot") && /browser/i.test(`${item.output ?? ""} ${item.fix ?? ""}`);

function ItemRow({
  item,
  running,
  since,
  info,
  onInstall,
  onFix,
  onTicket,
  busy,
}: {
  item: ReadinessItem;
  running: boolean;
  since: number | null;
  info: BrowserInfo | null;
  onInstall: () => void;
  onFix: () => void;
  onTicket: () => void;
  busy: boolean;
}) {
  const { Icon, tone, word } = GLYPH[item.state];
  const bad = item.state === "not_ready";
  const detail = item.note ?? (item.waits_for ? `Waits for ${item.waits_for}.` : null);
  return (
    <li className={cn("flex flex-col gap-2 px-4", bad || running ? "py-3" : "py-2", running && "bg-status-info-muted")} aria-current={running ? "step" : undefined}>
      <div className="flex min-w-0 items-start gap-3">
        {running ? (
          <Loader2 className="mt-0.5 size-4 shrink-0 animate-spin text-status-info-fg motion-reduce:animate-none" aria-hidden />
        ) : (
          <Icon className={cn("mt-0.5 size-4 shrink-0", tone)} aria-hidden />
        )}
        <div className="flex min-w-0 flex-1 flex-col gap-1">
          <p className="flex flex-wrap items-baseline gap-x-2 text-sm">
            <span className="font-medium">{item.name}</span>
            <span className={cn("font-mono text-xs uppercase tracking-widest", bad ? "text-status-danger-fg" : "text-muted-foreground")}>
              {running ? `Trying${since !== null ? `, ${secondsOf(since)}` : ""}` : word}
            </span>
          </p>
          {detail && <p className="max-w-[65ch] text-sm text-muted-foreground">{detail}</p>}
        </div>
      </div>
      {bad && (
        <div className="flex flex-col gap-2 pl-7">
          {item.ran && (
            <p className="text-sm">
              <span className="text-muted-foreground">Ran </span>
              <code className="break-all font-mono text-xs">{item.ran}</code>
            </p>
          )}
          {item.output && (
            <pre tabIndex={0} aria-label={`Output of ${item.name}`} className="max-h-40 overflow-auto whitespace-pre-wrap break-words rounded-md border bg-muted px-3 py-2 font-mono text-xs">
              {item.output}
            </pre>
          )}
          {item.fix && (
            <p className="max-w-[65ch] text-sm">
              <span className="font-medium">Fix: </span>
              {item.fix}
            </p>
          )}
          {!running && (
            <div className="flex flex-wrap gap-2">
              <Button size="sm" variant="outline" disabled={busy} onClick={onFix}>
                <Wrench aria-hidden /> Ask for a fix
              </Button>
              {item.name.startsWith("Check ") && (
                <Button size="sm" variant="outline" disabled={busy} onClick={onTicket}>
                  <TicketPlus aria-hidden /> Make a Ticket
                </Button>
              )}
            </div>
          )}
          {needsBrowser(item) && info && !info.installed && (
            <div>
              <Button size="sm" variant="outline" disabled={info.installing} onClick={onInstall}>
                {info.installing ? <Loader2 className="animate-spin motion-reduce:animate-none" aria-hidden /> : <Download aria-hidden />}
                {info.installing ? "Installing browser" : "Install browser"}
              </Button>
            </div>
          )}
        </div>
      )}
    </li>
  );
}

/** The Project's list: every item with its state, output and fix, when it was tried, and the one button to try again. */
export function ReadinessPanel() {
  const folder = repoForRun();
  const { data, error, tryNow, stop } = useReadiness(folder);
  const [info, setInfo] = useState<BrowserInfo | null>(null);
  const [busy, setBusy] = useState(false);
  const [shown, setShown] = useState(false);

  useEffect(() => {
    let live = true;
    browser.status().then((s) => live && setInfo(s), () => {});
    const off = onBrowserStatus((s) => {
      if (!live) return;
      setInfo((was) => {
        // A browser that just arrived is what was missing: try again at once.
        if (was && !was.installed && s.installed) void tryNow().catch(() => {});
        return s;
      });
    });
    return () => {
      live = false;
      off();
    };
  }, [tryNow]);

  const install = async () => {
    try {
      setInfo(await browser.install());
    } catch (e) {
      toast.error("Could not start the download", { description: message(e) });
    }
  };
  const act = async (fn: () => Promise<void>, failed: string) => {
    setBusy(true);
    try {
      await fn();
    } catch (e) {
      toast.error(failed, { description: message(e) });
    } finally {
      setBusy(false);
    }
  };

  const view = data?.view ?? null;
  const trying = data?.trying ?? null;
  const bad = view?.items.some((i) => i.state === "not_ready") ?? false;
  // With nothing to fix the list stays shut, so how the Project works is the first thing seen.
  const open = shown || bad || !!trying;
  const since = trying?.item_since != null && data ? Math.max(0, data.now - trying.item_since) : null;
  const total = trying && data ? Math.max(0, data.now - trying.started_at) : null;
  const StatusIcon = bad ? TriangleAlert : view ? CheckCircle2 : CircleDashed;
  const statusTone = bad ? "text-status-warning-fg" : view ? "text-status-success-fg" : "text-muted-foreground";

  return (
    <section aria-label="The Project" className="flex flex-col overflow-hidden rounded-xl border bg-card shadow-card">
      <div className="flex flex-wrap items-center gap-x-4 gap-y-2 px-4 py-3">
        <div className="flex min-w-0 flex-1 basis-64 items-start gap-3">
          {trying ? <Loader2 className="mt-0.5 size-4 shrink-0 animate-spin text-status-info-fg motion-reduce:animate-none" aria-hidden /> : <StatusIcon className={cn("mt-0.5 size-4 shrink-0", statusTone)} aria-hidden />}
          <div className="flex min-w-0 flex-col gap-0.5">
            <h2 className="text-sm font-medium">The Project</h2>
            <p aria-live="polite" className="text-sm text-muted-foreground">
              {trying
                ? `Trying${trying.item ? ` ${trying.item}` : ""}${since !== null ? `, ${secondsOf(since)}` : ""}. ${total !== null ? `${secondsOf(total)} in all. ` : ""}You can keep working.`
                : `${readinessLine(data)}${data && bad ? ` ${waitingWords(data.waiting.length)}` : ""}`}
            </p>
            {!trying && view && (
              <p className="text-xs text-muted-foreground">
                Tried {agoOf(view.made_at)}
                {view.base_commit ? ` on ${view.base_commit.slice(0, 7)}` : ""}.{" "}
                {view.trusted ? "The result still holds." : "The project file or a Check changed since. Try the Project again."}
              </p>
            )}
          </div>
        </div>
        <div className="flex items-center gap-2">
          {view && !bad && !trying && (
            <Button size="sm" variant="ghost" aria-expanded={shown} onClick={() => setShown(!shown)}>
              {shown ? "Hide details" : "Details"}
            </Button>
          )}
          {trying ? (
            <Button size="sm" variant="outline" disabled={busy} onClick={() => void act(stop, "Could not stop the try")}>
              <OctagonX aria-hidden /> Stop work
            </Button>
          ) : (
            <Button size="sm" variant={view ? "outline" : "default"} disabled={busy || !data} onClick={() => void act(tryNow, "Could not try the Project")}>
              <Play aria-hidden /> {view ? "Try again" : "Try the Project"}
            </Button>
          )}
        </div>
      </div>
      {error && !data && <p className="border-t px-4 py-3 text-sm text-status-danger-fg">{error}</p>}
      {view && open && (
        <ul className={cn("divide-y border-t", trying && "opacity-80")} aria-label="What the Project needs">
          {view.items.map((item) => (
            <ItemRow key={item.name} item={item} running={trying?.item === item.name} since={trying?.item === item.name ? since : null} info={info} onInstall={() => void install()}
              busy={busy}
              onFix={() => void act(() => readiness.askForFix(folder, [item.name]).then(() => void toast.success("Drafting a fix", { description: "Read it on this page before anything is written." })), "Could not ask for a fix")}
              onTicket={() => void act(() => readiness.makeTicket(folder, item.name).then(() => void toast.success("Made a Ticket", { description: `It repairs ${item.name}. It is Ready, and ${item.name} does not hold it.` })), "Could not make a Ticket")}
            />
          ))}
        </ul>
      )}
    </section>
  );
}

/** One row on the board when the Project is not ready, with how many Cards wait. Nothing when it is. */
export function ProjectNotReadyRow({ onOpen }: { onOpen: () => void }) {
  const { data, reload } = useReadiness();
  const { version } = useBoard();
  // The board moved (a Card started, a try ended): who waits may have changed.
  useEffect(() => void reload(), [version, reload]);
  const items = data?.view?.items.filter((i) => i.state === "not_ready") ?? [];
  if (!data || items.length === 0) return null;
  const waiting = data.waiting.length;
  return (
    <div role="status" className="flex flex-wrap items-center gap-x-4 gap-y-2 rounded-xl border border-status-warning-border bg-status-warning-muted px-4 py-3">
      <TriangleAlert className="size-4 shrink-0 text-status-warning-fg" aria-hidden />
      <p className="min-w-0 flex-1 basis-64 text-sm">
        <span className="font-medium">The Project is not ready: {items.map((i) => i.name).join(", ")}.</span> {waiting === 0 ? "No Card is waiting yet." : `${waiting} ${waiting === 1 ? "Card waits" : "Cards wait"} for it and start by themselves once it works.`}
      </p>
      <Button size="sm" variant="outline" onClick={onOpen}>
        See what to fix
      </Button>
    </div>
  );
}

/** On a held Card: what it waits for, that it starts by itself, and the way to start it anyway with a note. */
export function HeldForProject({ card }: { card: number }) {
  const { data, reload } = useReadiness();
  const [asking, setAsking] = useState(false);
  const [note, setNote] = useState("");
  const [busy, setBusy] = useState(false);
  const held = data?.waiting.find((w) => w.card === card);
  if (!held) return null;
  const go = async () => {
    setBusy(true);
    try {
      await readiness.startAnyway(card, note);
      setAsking(false);
      setNote("");
      await reload();
    } catch (e) {
      toast.error("Could not start it anyway", { description: message(e) });
    } finally {
      setBusy(false);
    }
  };
  return (
    <section aria-label="Waiting for the Project" className="flex flex-col gap-3 rounded-lg border border-status-warning-border bg-status-warning-muted px-4 py-3">
      <div className="flex min-w-0 flex-col gap-1">
        <h3 className="text-sm font-medium">Waiting for the Project</h3>
        <p className="text-sm">
          It waits for: {held.waits.join(", ")}. It starts by itself once that works, and no retry was spent.
        </p>
      </div>
      {asking ? (
        <Composer
          id={`anyway-${card}`}
          showLabel
          label="Why start it now"
          placeholder="For example: I checked the lint failure by hand, it is a known flake."
          value={note}
          onChange={setNote}
          busy={busy}
          sendLabel="Start anyway"
          sendIcon={null}
          hint="The note is kept on the Card's timeline."
          onCancel={() => setAsking(false)}
          onSend={() => void go()}
        />
      ) : (
        <div>
          <Button size="sm" variant="outline" onClick={() => setAsking(true)}>
            Start anyway
          </Button>
        </div>
      )}
    </section>
  );
}
