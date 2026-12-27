import { useCallback, useEffect, useState, type ReactNode } from "react";
import { Check, Copy, ExternalLink, Loader2 } from "lucide-react";
import { toast } from "sonner";
import { GithubSignIn } from "@/components/GithubSignIn";
import { Button } from "@/components/ui/button";
import { IconButton } from "@/components/ui/icon-button";
import { githubAuth, orchestrator, type FoundAgents } from "@/lib/engine";
import { message } from "@/lib/message";
import { isWindows } from "@/lib/platform";
import { useGithubAuth } from "@/lib/useGithubAuth";
import { cn } from "@/lib/utils";

const INSTALL = isWindows ? "irm https://claude.ai/install.ps1 | iex" : "curl -fsSL https://claude.ai/install.sh | bash";
const SIGN_IN = "claude auth login";
const GUIDE = "https://code.claude.com/docs/en/setup";
const TERMINAL = isWindows ? "PowerShell" : "Terminal";

/** What is on this computer: read at once, on every return to the window, and every few seconds until one can work. */
function useFoundAgents() {
  const [found, setFound] = useState<FoundAgents | null>(null);
  const [failed, setFailed] = useState(false);
  const read = useCallback(
    () =>
      orchestrator.findAgents().then(
        (f) => (setFound(f), setFailed(false)),
        () => setFailed(true),
      ),
    [],
  );
  useEffect(() => {
    void read();
    window.addEventListener("focus", read);
    return () => window.removeEventListener("focus", read);
  }, [read]);
  const waiting = !!found && !found.ready;
  useEffect(() => {
    if (!waiting) return;
    let timer: ReturnType<typeof setTimeout>;
    let live = true;
    // One look at a time: the next starts when the last has answered.
    const again = () => {
      timer = setTimeout(() => void read().then(() => live && again()), 3000);
    };
    again();
    return () => {
      live = false;
      clearTimeout(timer);
    };
  }, [waiting, read]);
  return { found, failed };
}

function CommandLine({ label, command }: { label: string; command: string }) {
  const [copied, setCopied] = useState(false);
  const copy = () =>
    void navigator.clipboard.writeText(command).then(
      () => {
        setCopied(true);
        setTimeout(() => setCopied(false), 2000);
      },
      () => toast.error("Could not copy. Select the command and copy it by hand."),
    );
  return (
    <div className="flex items-center gap-2 rounded-md border bg-muted py-1 pl-3 pr-1">
      <code className="min-w-0 flex-1 select-all break-all font-mono text-xs">{command}</code>
      <IconButton dense label={copied ? "Copied" : label} onClick={copy}>
        {copied ? <Check /> : <Copy />}
      </IconButton>
    </div>
  );
}

function Stage({ n, title, done, now, children }: { n: number; title: string; done: boolean; now: boolean; children: ReactNode }) {
  return (
    <li className="flex gap-3 p-4">
      <span
        className={cn(
          "flex size-5 shrink-0 items-center justify-center rounded-full border font-mono text-xs tabular-nums",
          done ? "border-status-success-border bg-status-success-muted text-status-success-fg" : now ? "border-primary bg-primary text-primary-foreground" : "text-muted-foreground",
        )}
      >
        {done ? <Check className="size-3" aria-label="Done" /> : n}
      </span>
      <div className="flex min-w-0 flex-1 flex-col gap-2">
        <h2 className={cn("text-sm font-medium", !done && !now && "text-muted-foreground")}>{title}</h2>
        {now && children}
      </div>
    </li>
  );
}

/** Found, but there is no adapter for it (ADR 0017): said plainly, so nobody waits for it to work. */
function NotYet({ names }: { names: string[] }) {
  if (names.length === 0) return null;
  return (
    <p className="text-sm text-muted-foreground">
      {names.join(" and ")} {names.length === 1 ? "is" : "are"} also on this computer. Factory cannot use {names.length === 1 ? "it" : "them"} yet.
    </p>
  );
}

function SetUpClaude({ found, onSkip }: { found: FoundAgents; onSkip: () => void }) {
  const installed = found.agents.some((a) => a.installed);
  return (
    <>
      <div className="flex flex-col gap-1.5">
        <h1 className="text-xl font-semibold">{installed ? "Sign in to Claude Code" : "Set up Claude Code"}</h1>
        <p className="max-w-[65ch] text-sm text-muted-foreground">
          Claude Code does the work, with your own account. {installed ? "It is on this computer but not signed in." : "It is not on this computer yet."}
        </p>
      </div>
      <ol className="divide-y rounded-lg border bg-card">
        <Stage n={1} title="Install Claude Code" done={installed} now={!installed}>
          <p className="text-sm text-muted-foreground">Run this in {TERMINAL}.</p>
          <CommandLine label="Copy the install command" command={INSTALL} />
          <Button variant="link" size="sm" className="h-auto w-fit p-0" onClick={() => void githubAuth.openInBrowser(GUIDE).catch((e) => toast.error(`Could not open the browser. ${message(e)}`))}>
            <ExternalLink aria-hidden /> Other ways to install
          </Button>
        </Stage>
        <Stage n={2} title="Sign in" done={false} now={installed}>
          <p className="text-sm text-muted-foreground">Run this in {TERMINAL} and follow your browser. Factory never sees your password.</p>
          <CommandLine label="Copy the sign-in command" command={SIGN_IN} />
        </Stage>
      </ol>
      <div className="flex flex-wrap items-center gap-3">
        <p role="status" className="flex min-w-0 flex-1 basis-64 items-center gap-2 text-sm text-muted-foreground">
          <Loader2 aria-hidden className="size-4 shrink-0 animate-spin motion-reduce:animate-none" />
          {installed ? "Waiting for you to sign in" : "Looking for Claude Code"}. This goes on by itself.
        </p>
        <Button variant="ghost" onClick={onSkip}>
          Do this later
        </Button>
      </div>
      <NotYet names={found.not_yet} />
    </>
  );
}

function Row({ ok, name, children }: { ok: boolean; name: string; children: ReactNode }) {
  return (
    <li className="flex min-h-9 flex-wrap items-center gap-x-3 gap-y-1 text-sm">
      <span aria-hidden className={cn("size-2 shrink-0 rounded-full", ok ? "bg-status-success" : "bg-muted-foreground")} />
      <span className="w-24 font-medium">{name}</span>
      {children}
    </li>
  );
}

/** What was found, under the folder button. GitHub is offered here because a folder's issues fill in by themselves once signed in. */
function OnThisComputer({ found }: { found: FoundAgents }) {
  const github = useGithubAuth();
  const [signingIn, setSigningIn] = useState(false);
  const signedIn = !!github.status && github.status.via !== "signed_out";
  return (
    <section aria-labelledby="found-title" className="flex flex-col gap-1">
      <h2 id="found-title" className="font-mono text-xs uppercase tracking-widest text-muted-foreground">
        On this computer
      </h2>
      <ul>
        {found.agents.map((a) => (
          <Row key={a.id} ok={a.installed && a.signed_in} name={a.id === "claude" ? "Claude Code" : a.name}>
            <span className="text-muted-foreground">{!a.installed ? "Not installed. Work cannot run until it is." : !a.signed_in ? "Not signed in. Work cannot run until it is." : "Ready. It does the work."}</span>
          </Row>
        ))}
        {!github.loading && (signedIn || !signingIn) && (
          <Row ok={signedIn} name="GitHub">
            <span className="min-w-0 flex-1 text-muted-foreground">{signedIn ? github.status?.summary : "Not signed in. Only needed for GitHub repos and issues."}</span>
            {!signedIn && (
              <Button variant="outline" size="sm" onClick={() => setSigningIn(true)}>
                Sign in
              </Button>
            )}
          </Row>
        )}
      </ul>
      {signingIn && !signedIn && (
        <div className="py-2">
          <GithubSignIn active compact />
        </div>
      )}
      <NotYet names={found.not_yet} />
    </section>
  );
}

/**
 * Before anything else, setup looks for the agent that does the work. When one is ready there is
 * nothing to press; when not, this says the one command to run and goes on by itself once it worked.
 */
export function FindAgents({ children }: { children: (found: ReactNode) => ReactNode }) {
  const { found, failed } = useFoundAgents();
  const [later, setLater] = useState(false);
  if (!found && !failed)
    return (
      <p role="status" className="flex items-center gap-2 text-sm text-muted-foreground">
        <Loader2 aria-hidden className="size-4 animate-spin motion-reduce:animate-none" /> Looking for Claude Code on this computer
      </p>
    );
  if (found && !found.ready && !later) return <SetUpClaude found={found} onSkip={() => setLater(true)} />;
  return <>{children(found && <OnThisComputer found={found} />)}</>;
}
