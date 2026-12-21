import { useEffect, useRef, useState, type ReactNode } from "react";
import { ExternalLink, Loader2 } from "lucide-react";
import { DpaperworkMark } from "@/components/BrandMarks";
import { Button } from "@/components/ui/button";
import { Input } from "@/components/ui/input";
import { Label } from "@/components/ui/label";
import { DEFAULT_DPAPERWORK_HOST, source, type SignInStart, type SourceAccount } from "@/lib/engine";
import { message } from "@/lib/message";

/** A Source's mark in a quiet tile, so every one sits at the same size. */
export function SourceTile({ children }: { children: ReactNode }) {
  return <span className="flex size-9 shrink-0 items-center justify-center rounded-lg border bg-background text-foreground [&_svg]:size-5">{children}</span>;
}

type Phase = { name: "idle" } | { name: "asking" } | { name: "waiting"; start: SignInStart } | { name: "listing" };

/**
 * Sign in with dpaperwork, the way Sign in with GitHub works: Factory shows a code, dpaperwork's own
 * page asks "let Factory in?", and the token arrives without anyone copying it. When it is approved
 * the Projects the account opens come back through `onSignedIn`.
 */
export function DpaperworkSignIn({ onSignedIn, label = "Sign in with dpaperwork" }: { onSignedIn: (address: string, account: SourceAccount) => void; label?: string }) {
  const [host, setHost] = useState(DEFAULT_DPAPERWORK_HOST);
  const [ownHost, setOwnHost] = useState(false);
  const [phase, setPhase] = useState<Phase>({ name: "idle" });
  const [error, setError] = useState<string | null>(null);
  // Bumped to stop a poll loop that is no longer wanted (cancelled, restarted, or the form closed).
  const run = useRef(0);
  const finish = useRef(onSignedIn);
  finish.current = onSignedIn;

  useEffect(
    () => () => {
      run.current += 1;
      void source.signIn.cancel();
    },
    []
  );

  const loop = async (mine: number, start: SignInStart) => {
    let interval = start.interval;
    for (;;) {
      await new Promise((r) => setTimeout(r, Math.max(1, interval) * 1000));
      if (run.current !== mine) return;
      try {
        const state = await source.signIn.poll();
        if (run.current !== mine) return;
        if (state.status === "pending" || state.status === "slow_down") {
          interval = state.interval;
        } else if (state.status === "signed_in") {
          setPhase({ name: "listing" });
          const account = await source.projects(state.address);
          if (run.current === mine) {
            setPhase({ name: "idle" });
            finish.current(state.address, account);
          }
          return;
        } else {
          setPhase({ name: "idle" });
          setError(state.message);
          return;
        }
      } catch (e) {
        if (run.current !== mine) return;
        setPhase({ name: "idle" });
        setError(message(e));
        return;
      }
    }
  };

  const begin = async () => {
    const mine = ++run.current;
    setError(null);
    setPhase({ name: "asking" });
    try {
      const start = await source.signIn.start(host);
      if (run.current !== mine) return;
      setPhase({ name: "waiting", start });
      void loop(mine, start);
    } catch (e) {
      if (run.current !== mine) return;
      setPhase({ name: "idle" });
      setError(message(e));
    }
  };

  const cancel = () => {
    run.current += 1;
    void source.signIn.cancel();
    setPhase({ name: "idle" });
  };

  return (
    <div className="flex flex-col gap-3">
      {phase.name === "waiting" ? (
        <div className="flex flex-col gap-3" role="status" aria-live="polite">
          <p className="text-sm text-muted-foreground">
            dpaperwork opened in your browser. Check it shows this code, pick a workspace and press <span className="font-medium text-foreground">Let Factory in</span>.
          </p>
          <p className="rounded-md border bg-background px-3 py-2 text-center font-mono text-2xl tracking-widest" aria-label={`Code ${phase.start.user_code}`}>
            {phase.start.user_code}
          </p>
          <div className="flex flex-wrap items-center gap-3">
            <span className="flex items-center gap-2 text-xs text-muted-foreground">
              <Loader2 className="size-3.5 animate-spin motion-reduce:animate-none" aria-hidden />
              Waiting for you to decide
            </span>
            <a href={phase.start.url} target="_blank" rel="noreferrer" className="inline-flex items-center gap-1 text-xs underline underline-offset-4">
              Open the page again <ExternalLink className="size-3" aria-hidden />
            </a>
            <Button type="button" variant="ghost" size="sm" className="ml-auto" onClick={cancel}>
              Cancel
            </Button>
          </div>
        </div>
      ) : phase.name === "listing" ? (
        <p className="flex items-center gap-2 text-sm text-muted-foreground" role="status">
          <Loader2 className="size-4 animate-spin motion-reduce:animate-none" aria-hidden />
          Signed in. Looking up your Projects.
        </p>
      ) : (
        <>
          <p className="text-sm text-muted-foreground">
            Press the button. dpaperwork opens in your browser and asks whether to let Factory in. Nothing is copied or pasted; you can cut Factory off any time in dpaperwork, under Settings, MCP.
          </p>
          <div className="flex flex-wrap items-center gap-3">
            <Button type="button" onClick={() => void begin()} disabled={phase.name === "asking" || !host.trim()}>
              {phase.name === "asking" ? <Loader2 className="animate-spin motion-reduce:animate-none" aria-hidden /> : <DpaperworkMark aria-hidden />}
              {label}
            </Button>
            {!ownHost && (
              <button type="button" className="text-xs text-muted-foreground underline underline-offset-4" onClick={() => setOwnHost(true)}>
                Your own dpaperwork address
              </button>
            )}
            <a href="https://dpaperwork.in" target="_blank" rel="noreferrer" className="inline-flex items-center gap-1 text-xs text-muted-foreground underline underline-offset-4">
              New to dpaperwork? <ExternalLink className="size-3" aria-hidden />
            </a>
          </div>
          {ownHost && (
            <div className="flex flex-col gap-1">
              <Label htmlFor="dpaperwork-host">dpaperwork address</Label>
              <Input id="dpaperwork-host" value={host} onChange={(e) => setHost(e.target.value)} placeholder={DEFAULT_DPAPERWORK_HOST} autoComplete="off" />
            </div>
          )}
        </>
      )}
      {error && (
        <div role="alert" className="rounded-md border border-status-danger-border bg-status-danger-muted px-2.5 py-2 text-xs text-status-danger-fg">
          {error}
        </div>
      )}
    </div>
  );
}
