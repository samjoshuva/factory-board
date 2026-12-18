import { useSyncSnapshot } from "@/lib/syncStatus";
import { useCallback, useEffect, useRef, useState } from "react";
import { Check, Copy, ExternalLink, LogOut } from "lucide-react";
import { toast } from "sonner";
import { Button } from "@/components/ui/button";
import { IconButton } from "@/components/ui/icon-button";
import { Input } from "@/components/ui/input";
import { Skeleton } from "@/components/ui/skeleton";
import { githubAuth, OAUTH_SETUP_URL, type GithubAuthStatus, type LoginStart } from "@/lib/engine";
import { setGithubAuth, useGithubAuth } from "@/lib/useGithubAuth";

const message = (e: unknown) => (e instanceof Error ? e.message : String(e));

type Phase =
  | { kind: "idle" }
  | { kind: "starting" }
  | { kind: "waiting"; start: LoginStart; expiresAt: number }
  | { kind: "failed"; text: string };

function clock(secs: number) {
  const s = Math.max(0, Math.ceil(secs));
  return `${Math.floor(s / 60)}:${String(s % 60).padStart(2, "0")}`;
}

function StatusLine({ status }: { status: GithubAuthStatus }) {
  const on = status.via !== "signed_out";
  return (
    <p className="flex items-center gap-2 text-sm">
      <span className={`size-2 shrink-0 rounded-full ${on ? "bg-status-success" : "bg-muted-foreground"}`} aria-hidden />
      <span className={on ? "font-medium" : "text-muted-foreground"}>{status.summary}</span>
    </p>
  );
}

/** Sign in to GitHub with OAuth (Device Flow), or keep the gh login. */
export function GithubSignIn({ active, compact }: { active: boolean; compact?: boolean }) {
  const { status, loading, refresh } = useGithubAuth();
  const [phase, setPhase] = useState<Phase>({ kind: "idle" });
  const [now, setNow] = useState(Date.now());
  const [copied, setCopied] = useState(false);
  const [clientId, setClientId] = useState("");
  const [savingId, setSavingId] = useState(false);
  const [signingOut, setSigningOut] = useState(false);
  // Bumped to stop a poll loop that belongs to a sign-in that is over or cancelled.
  const run = useRef(0);

  const stop = useCallback(() => {
    run.current += 1;
  }, []);

  useEffect(() => {
    if (!active) {
      stop();
      void githubAuth.cancel().catch(() => undefined);
      setPhase({ kind: "idle" });
    } else {
      void refresh();
    }
    return stop;
  }, [active, refresh, stop]);

  // The countdown ticks once a second while waiting.
  useEffect(() => {
    if (phase.kind !== "waiting") return;
    const t = setInterval(() => setNow(Date.now()), 1000);
    return () => clearInterval(t);
  }, [phase.kind]);

  const poll = useCallback(
    async (id: number, seconds: number) => {
      await new Promise((r) => setTimeout(r, seconds * 1000));
      if (run.current !== id) return;
      try {
        const answer = await githubAuth.poll();
        if (run.current !== id) return;
        switch (answer.status) {
          case "pending":
          case "slow_down":
            return void poll(id, answer.interval);
          case "signed_in":
            setPhase({ kind: "idle" });
            await refresh();
            toast.success(`Signed in to GitHub as @${answer.login}.`);
            return;
          case "denied":
          case "expired":
            setPhase({ kind: "failed", text: answer.message });
            return;
        }
      } catch (e) {
        if (run.current === id) setPhase({ kind: "failed", text: `Sign-in stopped. ${message(e)}` });
      }
    },
    [refresh],
  );

  const begin = async () => {
    stop();
    const id = run.current;
    setPhase({ kind: "starting" });
    setCopied(false);
    try {
      const start = await githubAuth.start();
      if (run.current !== id) return;
      setNow(Date.now());
      setPhase({ kind: "waiting", start, expiresAt: Date.now() + start.expires_in * 1000 });
      void poll(id, start.interval);
    } catch (e) {
      setPhase({ kind: "failed", text: message(e) });
    }
  };

  const cancel = () => {
    stop();
    void githubAuth.cancel().catch(() => undefined);
    setPhase({ kind: "idle" });
  };

  const copy = async (code: string) => {
    try {
      await navigator.clipboard.writeText(code);
      setCopied(true);
      setTimeout(() => setCopied(false), 2000);
    } catch {
      toast.error("Could not copy. Select the code and copy it by hand.");
    }
  };

  const open = (url: string) =>
    void githubAuth.openInBrowser(url).catch((e) => toast.error(`Could not open the browser. ${message(e)}`));

  const saveClientId = async () => {
    setSavingId(true);
    try {
      await githubAuth.setClientId(clientId);
      setClientId("");
      await refresh();
      toast.success("Client id saved.");
    } catch (e) {
      toast.error(`Could not save the client id. ${message(e)}`);
    } finally {
      setSavingId(false);
    }
  };

  const signOut = async () => {
    setSigningOut(true);
    try {
      setGithubAuth(await githubAuth.signOut());
      toast.success("Signed out. The board no longer holds a GitHub token.");
    } catch (e) {
      toast.error(`Could not sign out. ${message(e)}`);
    } finally {
      setSigningOut(false);
    }
  };

  const needsClientId = status !== null && !status.client_id_set;
  const refused = useSyncSnapshot()?.status.needs_sign_in === true;

  // Compact: once signed in there is nothing to do here, so it is one quiet line.
  if (compact && status && status.via !== "signed_out" && phase.kind === "idle") return <StatusLine status={status} />;

  return (
    <section aria-labelledby="gh-step" className="flex flex-col gap-3">
      <h3 id="gh-step" className="font-mono text-xs uppercase tracking-widest text-muted-foreground">
        GitHub
      </h3>

      {loading ? (
        <Skeleton className="h-9 w-64" />
      ) : status ? (
        <div className="flex flex-wrap items-center justify-between gap-2">
          <StatusLine status={status} />
          {status.via === "oauth" && phase.kind === "idle" && (
            <Button variant="outline" size="sm" onClick={() => void signOut()} disabled={signingOut}>
              <LogOut aria-hidden />
              Sign out
            </Button>
          )}
        </div>
      ) : (
        <p className="text-sm text-muted-foreground">Could not read the GitHub sign-in status. You can still connect with your gh login.</p>
      )}

      {phase.kind === "waiting" && (
        <div className="flex flex-col gap-3 rounded-md border bg-muted p-4" aria-live="polite">
          <ol className="flex flex-col gap-1 text-sm text-muted-foreground">
            <li>1. Open GitHub's device page.</li>
            <li>2. Type this code and approve.</li>
          </ol>
          <div className="flex items-center gap-2">
            <code className="select-all rounded-md border bg-card px-4 py-2 font-mono text-2xl font-semibold tracking-widest tabular-nums shadow-card">
              {phase.start.user_code}
            </code>
            <IconButton label={copied ? "Copied" : "Copy code"} variant="outline" onClick={() => void copy(phase.start.user_code)}>
              {copied ? <Check /> : <Copy />}
            </IconButton>
          </div>
          <div className="flex flex-wrap items-center gap-2">
            <Button onClick={() => open(phase.start.verification_uri)}>
              <ExternalLink aria-hidden />
              Open GitHub
            </Button>
            <Button variant="ghost" onClick={cancel}>
              Cancel
            </Button>
          </div>
          <p className="flex items-center gap-2 text-sm text-muted-foreground">
            <span className="size-2 animate-pulse rounded-full bg-status-info" aria-hidden />
            Waiting for you to approve in the browser...
            <span className="ml-auto font-mono text-xs uppercase tracking-widest tabular-nums">
              Expires in {clock((phase.expiresAt - now) / 1000)}
            </span>
          </p>
        </div>
      )}

      {phase.kind === "failed" && (
        <div role="alert" className="flex flex-col gap-2 rounded-md border border-status-danger-border bg-status-danger-muted px-3 py-2 text-sm text-status-danger-fg">
          <p>{phase.text}</p>
          {!needsClientId && (
            <div>
              <Button variant="outline" size="sm" onClick={() => void begin()}>
                Try again
              </Button>
            </div>
          )}
        </div>
      )}

      {needsClientId && phase.kind !== "waiting" && (
        <div className="flex flex-col gap-3 rounded-md border bg-muted p-4 text-sm">
          <p className="font-medium">Sign in with GitHub is not set up yet</p>
          <p className="text-muted-foreground">
            It needs the Client ID of your own GitHub OAuth App. Your gh login still works for connecting, so you can skip this.
          </p>
          <ol className="list-decimal pl-5 text-muted-foreground">
            <li>On GitHub, open Settings, Developer settings, OAuth Apps, then New OAuth App.</li>
            <li>Give it any name and your site as the homepage, then tick Enable Device Flow and register it.</li>
            <li>Copy the Client ID (it is public; no secret is used). Paste it below, or put it in the .env file.</li>
          </ol>
          <div className="flex flex-wrap gap-2">
            <Input
              aria-label="OAuth App Client ID"
              placeholder="Client ID"
              className="min-w-0 flex-1 font-mono"
              value={clientId}
              onChange={(e) => setClientId(e.target.value)}
            />
            <Button variant="outline" disabled={!clientId.trim() || savingId} onClick={() => void saveClientId()}>
              Save
            </Button>
          </div>
          <div className="flex flex-wrap gap-2">
            <Button variant="ghost" size="sm" onClick={() => open("https://github.com/settings/developers")}>
              <ExternalLink aria-hidden />
              Open GitHub OAuth Apps
            </Button>
            <Button variant="ghost" size="sm" onClick={() => open(OAUTH_SETUP_URL)}>
              <ExternalLink aria-hidden />
              Read the setup steps
            </Button>
          </div>
        </div>
      )}

      {/* Signed in with the board's own token: nothing to offer until GitHub refuses it. */}
      {!needsClientId && (phase.kind === "idle" || phase.kind === "starting") && status && (status.via !== "oauth" || refused) && (
        <div>
          <Button
            variant={status.via === "signed_out" ? "default" : "link"}
            className={status.via === "gh_cli" ? "h-auto p-0" : undefined}
            onClick={() => void begin()}
            disabled={phase.kind === "starting"}
          >
            {phase.kind === "starting" ? "Getting a code..." : status.via === "oauth" ? "Sign in again" : status.via === "gh_cli" ? "Use Sign in with GitHub instead" : "Sign in with GitHub"}
          </Button>
        </div>
      )}
    </section>
  );
}
